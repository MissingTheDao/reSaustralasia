//! Rooms in the home network find themselves. Whoever looks for one asks everybody near by, and only a PC with an open room answers: it says what the room is
//! called, which program it runs, which level is chosen and how many places are free. Nothing else is told, and while no room is open nothing listens.
//!
//! Anything may come in here, from anybody. So every packet has one size at the most and only values that exist, an answer is never longer than the question
//! (or somebody could let us shout at others), and there are only so many of them in a second.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use hogs_sim::several::{Group, PLACES};

/// Where an open room listens, for questions and for those who come in.
pub const PORT: u16 = 47_801;
/// Goes up when a packet changes.
const FORMAT: u8 = 1;
const QUESTION: [u8; 4] = *b"HOG?";
const ANSWER: [u8; 4] = *b"HOG!";
/// Of both kinds. Room for everything that an answer can hold.
const BYTES: usize = 48;
/// A team has no longer name, and a program no longer number.
const LONGEST_NAME: usize = 13;
const LONGEST_VERSION: usize = 12;
/// In a second. A house with a hundred PCs that look for rooms is well served with that.
const MOST_ANSWERS: usize = 50;
/// At a time. What is left over waits for the next picture.
const MOST_READ: usize = 200;
/// More rooms than these are not kept.
const MOST_ROOMS: usize = 32;
const ASK_EVERY: Duration = Duration::from_secs(1);
/// Three answers that did not come: the room is gone.
const FORGET: Duration = Duration::from_millis(3500);

/// What a room tells everybody near by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// The team of its host, in the letters of the fonts.
    pub name: Vec<u8>,
    pub version: String,
    /// The level by its place in the menu. Nothing: one made by lot.
    pub level: Option<(Group, usize)>,
    pub free: usize,
}

/// The letters a name may have: all that the fonts can write on a line. They have letters with marks in places where others have signs, also at 0x7f.
pub fn is_writable(letter: u8) -> bool {
    letter >= b' '
}

impl Notice {
    fn bytes(&self, number: u32) -> [u8; BYTES] {
        let mut out = [0; BYTES];
        let level = self.level.map_or([u8::MAX; 2], |(group, level)| [group as u8, level as u8]);
        let name = &self.name[..self.name.len().min(LONGEST_NAME)];
        let version = &self.version.as_bytes()[..self.version.len().min(LONGEST_VERSION)];
        let parts: [&[u8]; 8] = [&ANSWER, &[FORMAT], &number.to_le_bytes(), &level, &[self.free as u8, name.len() as u8, version.len() as u8], name, version, &[]];
        let all = parts.concat();
        out[..all.len()].copy_from_slice(&all);
        out
    }

    /// Nothing: that is no answer to the question with this number.
    fn read(bytes: &[u8], number: u32) -> Option<Notice> {
        let bytes: &[u8; BYTES] = bytes.try_into().ok()?;
        let (head, rest) = bytes.split_at(14);
        if head[..4] != ANSWER || head[4] != FORMAT || head[5..9] != number.to_le_bytes() {
            return None;
        }
        let &[group, level, free, name, version] = &head[9..] else { return None };
        let level = match [group, level] {
            [u8::MAX, u8::MAX] => None,
            _ => {
                let group = *Group::ALL.get(usize::from(group))?;
                Some((group, usize::from(level))).filter(|&(group, level)| level < group.levels().len())
                    .map(Some)?
            }
        };
        let (free, name, version) = (usize::from(free), usize::from(name), usize::from(version));
        if free >= PLACES || name == 0 || name > LONGEST_NAME || version == 0 || version > LONGEST_VERSION {
            return None;
        }
        let (name, rest) = rest.split_at(name);
        let (version, rest) = rest.split_at(version);
        let is_plain = name.iter().all(|&letter| is_writable(letter)) && version.iter().all(|letter| letter.is_ascii_alphanumeric() || b".-".contains(letter));
        (is_plain && rest.iter().all(|&byte| byte == 0)).then(|| Notice { name: name.to_vec(), version: String::from_utf8_lossy(version).into_owned(), level, free })
    }
}

fn question(number: u32) -> [u8; BYTES] {
    let mut out = [0; BYTES];
    out[..9].copy_from_slice(&[&QUESTION[..], &[FORMAT], &number.to_le_bytes()].concat());
    out
}

/// The number of a question. Nothing: it is none.
fn asked(bytes: &[u8]) -> Option<u32> {
    let bytes: &[u8; BYTES] = bytes.try_into().ok()?;
    let number = bytes[5..9].try_into().ok()?;
    (bytes[..4] == QUESTION && bytes[4] == FORMAT && bytes[9..].iter().all(|&byte| byte == 0)).then(|| u32::from_le_bytes(number))
}

/// This PC or one of the same home. Nothing goes farther.
pub fn is_at_home(address: &SocketAddr) -> bool {
    match address.ip() {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// Reads what has come, until nothing more is there, and not without end.
fn each(socket: &UdpSocket, mut take: impl FnMut(&[u8], SocketAddr)) {
    // One more than any packet of ours, so that a longer one is seen to be longer.
    let mut bytes = [0; BYTES + 1];
    for _ in 0..MOST_READ {
        match socket.recv_from(&mut bytes) {
            Ok((count, from)) if is_at_home(&from) => take(&bytes[..count], from),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => return,
            // Windows says here that an answer has not arrived, or that a packet was too long.
            Err(_) => {}
        }
    }
}

/// An open room, for those who look for one. Dropped, it is silent.
pub struct Sign {
    socket: UdpSocket,
    /// Since when answers are counted, and how many there were.
    second: Instant,
    answers: usize,
}

impl Sign {
    /// `port`: [`PORT`], and another one in tests.
    pub fn put_up(at: Ipv4Addr, port: u16) -> std::io::Result<Sign> {
        let socket = UdpSocket::bind((at, port))?;
        socket.set_nonblocking(true)?;
        Ok(Sign { socket, second: Instant::now(), answers: 0 })
    }

    /// Answers whoever has asked since the last time.
    pub fn answer(&mut self, notice: &Notice) {
        if self.second.elapsed() >= Duration::from_secs(1) {
            (self.second, self.answers) = (Instant::now(), 0);
        }
        let Sign { socket, answers, .. } = self;
        each(socket, |bytes, from| {
            if let Some(number) = asked(bytes).filter(|_| *answers < MOST_ANSWERS) {
                *answers += 1;
                let _ = socket.send_to(&notice.bytes(number), from);
            }
        });
    }
}

/// A room that somebody near by has open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Where one comes in.
    pub at: SocketAddr,
    pub notice: Notice,
}

/// Looks for rooms as long as it is there.
pub struct Search {
    socket: UdpSocket,
    /// Whom it asks.
    everybody: SocketAddr,
    number: u32,
    asked: Option<Instant>,
    rooms: BTreeMap<SocketAddr, (Notice, Instant)>,
}

impl Search {
    /// `number`: anything that others can not guess. Answers have to name it.
    pub fn begin(number: u32) -> std::io::Result<Search> {
        Search::ask(SocketAddr::from((Ipv4Addr::BROADCAST, PORT)), Ipv4Addr::UNSPECIFIED, number)
    }

    fn ask(everybody: SocketAddr, from: Ipv4Addr, number: u32) -> std::io::Result<Search> {
        let socket = UdpSocket::bind((from, 0))?;
        socket.set_broadcast(true)?;
        socket.set_nonblocking(true)?;
        Ok(Search { socket, everybody, number, asked: None, rooms: BTreeMap::new() })
    }

    /// Asks again when it is time, and hears who answers. The rooms in the order of their addresses, so that none jumps about.
    pub fn look(&mut self) -> Vec<Found> {
        if self.asked.is_none_or(|asked| asked.elapsed() >= ASK_EVERY) {
            self.asked = Some(Instant::now());
            // Without a network there is nobody to ask, and the next time there may be one.
            let _ = self.socket.send_to(&question(self.number), self.everybody);
            // And this PC itself: what goes to all comes back through its firewall, or does not.
            let _ = self.socket.send_to(&question(self.number), (Ipv4Addr::LOCALHOST, self.everybody.port()));
        }
        let Search { socket, number, rooms, everybody, .. } = self;
        each(socket, |bytes, from| {
            // A room answers from where it listens.
            let Some(notice) = Notice::read(bytes, *number).filter(|_| from.port() == everybody.port()) else { return };
            if rooms.len() < MOST_ROOMS || rooms.contains_key(&from) {
                rooms.insert(from, (notice, Instant::now()));
            }
        });
        rooms.retain(|_, (_, heard)| heard.elapsed() < FORGET);
        // A room on this PC that is heard by both ways is one room.
        let is_twice = |at: &SocketAddr, notice: &Notice| at.ip().is_loopback() && rooms.iter().any(|(other, (its, _))| other != at && its == notice);
        rooms.iter().filter(|(at, (notice, _))| !is_twice(at, notice)).map(|(&at, (notice, _))| Found { at, notice: notice.clone() }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::random::Random;

    fn notice() -> Notice {
        Notice { name: b"BEEFY BOYS".to_vec(), version: "0.4.0".into(), level: Some((Group::Experts, 3)), free: 2 }
    }

    const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;

    fn until<T>(mut done: impl FnMut() -> Option<T>) -> T {
        let began = Instant::now();
        loop {
            if let Some(done) = done() { return done }
            assert!(began.elapsed() < Duration::from_secs(8), "for ever");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_room_is_found_and_forgotten() {
        let mut sign = Sign::put_up(HERE, 0).unwrap();
        let at = sign.socket.local_addr().unwrap();
        let mut search = Search::ask(at, HERE, 77).unwrap();
        assert_eq!(search.look(), []);
        let mut full = notice();
        let found = until(|| { sign.answer(&full); search.look().pop() });
        assert_eq!(found, Found { at, notice: full.clone() });
        full.free = 0;
        until(|| { sign.answer(&full); search.look().pop().filter(|found| found.notice.free == 0) });
        drop(sign);
        until(|| search.look().is_empty().then_some(()));
    }

    #[test]
    fn a_notice_comes_back_as_it_was() {
        for level in Group::ALL.into_iter().flat_map(|group| (0..group.levels().len()).map(move |level| Some((group, level)))).chain([None]) {
            let notice = Notice { level, name: vec![b'W'; LONGEST_NAME], version: "0.10.12-beta".into(), free: 3 };
            assert_eq!(Notice::read(&notice.bytes(5), 5), Some(notice.clone()));
            assert_eq!(Notice::read(&notice.bytes(5), 6), None, "an answer to somebody else");
        }
    }

    /// Whatever comes, nothing falls over, and only what could be a room counts as one.
    #[test]
    fn broken_and_random_packets_are_nothing() {
        let good = notice().bytes(9);
        assert!((0..BYTES).all(|length| Notice::read(&good[..length], 9).is_none() && asked(&question(9)[..length]).is_none()));
        assert!(Notice::read(&[&good[..], &[0]].concat(), 9).is_none());
        let mut random = Random(1);
        let mut passed = 0;
        for round in 0..400_000 {
            let mut bytes = if round % 2 == 0 { good } else { question(9) };
            for _ in 0..=random.below(3) {
                bytes[random.below(BYTES as i32) as usize] = random.below(256) as u8;
            }
            if let Some(notice) = Notice::read(&bytes, 9) {
                passed += 1;
                assert!(notice.free < PLACES && (1..=LONGEST_NAME).contains(&notice.name.len()) && notice.name.iter().all(|&letter| is_writable(letter)));
                assert!(notice.level.is_none_or(|(group, level)| level < group.levels().len()));
            }
            let noise: Vec<u8> = (0..random.below(BYTES as i32 * 2)).map(|_| random.below(256) as u8).collect();
            assert!(Notice::read(&noise, 9).is_none() && asked(&noise).is_none());
        }
        assert!(passed > 100, "the changes hit nothing that matters: {passed}");
    }

    #[test]
    fn a_flood_gets_few_answers_and_none_longer_than_the_question() {
        let mut sign = Sign::put_up(HERE, 0).unwrap();
        let asks = UdpSocket::bind((HERE, 0)).unwrap();
        asks.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        for _ in 0..150 {
            asks.send_to(&question(1), sign.socket.local_addr().unwrap()).unwrap();
        }
        asks.send_to(b"GET / HTTP/1.1", sign.socket.local_addr().unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        sign.answer(&notice());
        let mut bytes = [0; 2048];
        let mut answers = 0;
        while let Ok((length, _)) = asks.recv_from(&mut bytes) {
            assert!(length <= BYTES);
            answers += 1;
        }
        assert_eq!(answers, MOST_ANSWERS);
    }

    #[test]
    fn nobody_from_outside_is_heard() {
        for (address, is_home) in [("192.168.1.20:1", true), ("10.0.0.2:1", true), ("169.254.3.4:1", true), ("8.8.8.8:1", false), ("172.32.0.1:1", false)] {
            assert_eq!(is_at_home(&address.parse().unwrap()), is_home, "{address}");
        }
    }
}
