//! A room with several PCs in it, all in this program but with real lines between them. `HOGS_DATA` names the folder of an installed game.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use hogs_formats::Files;
use hogs_host::line::Line;
use hogs_host::online::Message;
use hogs_host::play::open;
use hogs_host::recording::note;
use hogs_host::room::{sum_of_files, Hurdle, Mine, News, Pick, Refusal, Room, Seat, Standing, Visit};
use hogs_render::hud::text::Texts;
use hogs_render::pages::menu::players::Holder;
use hogs_sim::random::Random;
use hogs_sim::several::{Group, PartyRules, Place, Roll, Several, PLACES};

struct Installed(PathBuf);

impl Files for Installed {
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let mut path = self.0.clone();
        for part in name.split('/') {
            let entries = std::fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            path = entries.flatten().map(|entry| entry.path()).find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(part))).ok_or_else(|| format!("{name} is missing"))?;
        }
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;

fn installed() -> Installed {
    Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into())
}

/// Squads as they come from the menus, with a few names of their own.
fn rolls() -> Vec<Roll> {
    let mut random = Random(9);
    let mut several = Several::seat(&[Place::Person; PLACES], PartyRules::default(), &mut random).unwrap();
    (0..PLACES).for_each(|player| several.prepare(player, &mut random));
    several.squads[1].rename_pig(2, b"OTTO".to_vec());
    several.squads[2].change_rank(0, 1);
    several.squads.iter().map(|squad| squad.roll()).collect()
}

fn mine(squad: Roll) -> Mine {
    Mine { squad, holder: Some(Holder::Pad(1)), is_ready: false, files: 5 }
}

fn room() -> Room {
    let seats = [Seat::Person { pc: 0, mine: mine(rolls().remove(0)) }, Seat::Free, Seat::Free, Seat::Free];
    let standing = Standing { seats, pick: Pick::Level(Group::Rookies, 0), rules: PartyRules::default(), computers_walk: true, repairs: Default::default() };
    Room::open(HERE, 0, b"BEEFY BOYS".to_vec(), standing).unwrap()
}

fn address(room: &Room) -> SocketAddr {
    (HERE, room.port()).into()
}

fn until<T>(mut done: impl FnMut() -> Option<T>) -> T {
    let began = Instant::now();
    loop {
        if let Some(done) = done() { return done }
        assert!(began.elapsed() < Duration::from_secs(8), "for ever");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Until all of them see the room as the host does.
fn settle(room: &mut Room, visits: &mut [Visit]) {
    until(|| {
        room.look();
        for visit in visits.iter_mut() {
            let news = visit.look();
            assert!(matches!(news, News::Nothing | News::Changed), "{news:?}");
        }
        (room.standing.free() + visits.len() < PLACES && visits.iter().all(|visit| visit.standing.as_ref() == Some(&room.standing))).then_some(())
    });
}

#[test]
fn four_settle_a_battle_and_all_make_the_same_of_it() {
    let (files, mut room) = (installed(), room());
    let texts = Texts::load(&files).unwrap();
    let mut visits: Vec<Visit> = (0..3).map(|_| Visit::begin(address(&room)).unwrap()).collect();
    settle(&mut room, &mut visits);
    assert_eq!(room.hurdle(), Some(Hurdle::NotReady));
    let rolls = rolls();
    for (visit, squad) in visits.iter_mut().zip(&rolls[1..]) {
        visit.say(Mine { is_ready: true, ..mine(squad.clone()) });
    }
    until(|| { room.look(); room.hurdle().is_none().then_some(()) });
    // Another level: everybody has to say again that they are ready.
    room.change(|standing| standing.pick = Pick::Word { is_slaughter: false, word: b"TROTTER".to_vec(), crates: 1 });
    assert_eq!(room.hurdle(), Some(Hurdle::NotReady));
    settle(&mut room, &mut visits);
    for (visit, squad) in visits.iter_mut().zip(&rolls[1..]) {
        visit.say(Mine { is_ready: true, ..mine(squad.clone()) });
    }
    until(|| { room.look(); room.hurdle().is_none().then_some(()) });
    settle(&mut room, &mut visits);

    let mut passes = 100..;
    let (beginning, peers, places) = room.begin(77, || passes.next().unwrap(), |number| texts.of_menus(number)).unwrap();
    assert_eq!((peers.len(), places.len()), (3, 4));
    let here = note(&open(&files, &beginning).unwrap());
    for mut visit in visits {
        let News::Start { pass, seed, names } = until(|| Some(visit.look()).filter(|news| matches!(news, News::Start { .. }))) else { unreachable!() };
        // In another language everything is called something else.
        let (theirs, _, seats, me) = visit.start(pass, seed, names, |_| b"XXX").unwrap();
        assert_eq!(theirs.bytes(), beginning.bytes());
        assert_eq!((seats, note(&open(&files, &theirs).unwrap())), (places.clone(), here));
        assert!((1..4).contains(&me));
    }
}

#[test]
fn whoever_goes_leaves_the_place_and_a_full_room_is_closed() {
    let mut room = room();
    let mut visits: Vec<Visit> = (0..3).map(|_| Visit::begin(address(&room)).unwrap()).collect();
    settle(&mut room, &mut visits);
    let mut late = Visit::begin(address(&room)).unwrap();
    assert_eq!(until(|| { room.look(); Some(late.look()).filter(|news| *news != News::Nothing) }), News::Out(Refusal::Full));
    // They need not have come in in the order in which they set out.
    let left = visits[1].me;
    visits.remove(1).end();
    until(|| { room.look(); (room.standing.free() == 1).then_some(()) });
    settle(&mut room, &mut visits);
    let mut next = [Visit::begin(address(&room)).unwrap()];
    until(|| { room.look(); next[0].look(); next[0].standing.as_ref().map(|_| ()) });
    assert_eq!(next[0].me, left, "the number that had become free");
    // The host sends one away, and closes.
    room.send_away(left);
    assert_eq!(until(|| Some(next[0].look()).filter(|news| !matches!(news, News::Nothing | News::Changed))), News::Out(Refusal::Gone));
    drop(room);
    for visit in &mut visits {
        assert_eq!(until(|| Some(visit.look()).filter(|news| !matches!(news, News::Nothing | News::Changed))), News::Out(Refusal::Gone));
    }
}

#[test]
fn what_differs_is_told() {
    let mut room = room();
    let mut visits = vec![Visit::begin(address(&room)).unwrap()];
    settle(&mut room, &mut visits);
    visits[0].say(Mine { is_ready: true, files: 6, ..mine(rolls().remove(1)) });
    until(|| { room.look(); (room.hurdle() == Some(Hurdle::Files(1))).then_some(()) });
    room.change(|standing| standing.seats[2] = Seat::Computer(rolls().remove(2)));
    room.change(|standing| standing.pick = Pick::Level(Group::Butchers, 0));
    assert_eq!(room.hurdle(), Some(Hurdle::TooMany), "that level is for two");
    // Another version hears which one is here, and has to go.
    let mut other = Line::over(TcpStream::connect(address(&room)).unwrap()).unwrap();
    other.send(&Message::Hello { version: 1, program: "0.3.0".into() });
    let heard = until(|| { room.look(); other.heard() });
    assert_eq!(heard, hogs_host::line::Arrival::Message(hogs_host::online::hello()));
    assert_eq!(room.standing.free(), 1);
}

/// Whoever says nothing or nonsense is gone after a moment, and those who are in notice nothing.
#[test]
fn nonsense_at_the_door_and_inside() {
    let mut room = room();
    let mut visits = vec![Visit::begin(address(&room)).unwrap()];
    settle(&mut room, &mut visits);
    let mut random = Random(3);
    let mut others: Vec<TcpStream> = Vec::new();
    for round in 0..60 {
        let mut stream = TcpStream::connect(address(&room)).unwrap();
        let noise: Vec<u8> = (0..random.below(300)).map(|_| random.below(256) as u8).collect();
        // Some greet as they should, and then talk nonsense.
        if round % 3 == 0 {
            let hello = hogs_host::online::hello().bytes();
            stream.write_all(&[&(hello.len() as u32).to_le_bytes()[..], &hello].concat()).unwrap();
        }
        let _ = stream.write_all(&noise);
        others.push(stream);
        room.look();
        visits[0].look();
    }
    drop(others.split_off(30));
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(6) {
        room.look();
        assert!(!matches!(visits[0].look(), News::Out(_)));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(room.standing.free(), 2, "only the two that are in");
    for mut stream in others {
        stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut rest = Vec::new();
        assert!(stream.read_to_end(&mut rest).is_ok() || rest.len() < 2000, "they were all sent away");
    }
    settle(&mut room, &mut visits);
}

/// Changed and random messages are either none, or something that can stand in a room.
#[test]
fn broken_messages_are_none() {
    let mut standing = room().standing.clone();
    standing.seats[1] = Seat::Computer(rolls().remove(1));
    standing.seats[3] = Seat::Person { pc: 2, mine: mine(rolls().remove(3)) };
    let all = [
        Message::Room { me: 2, standing: Box::new(standing.clone()) },
        Message::Room { me: 2, standing: Box::new(Standing { pick: Pick::Word { is_slaughter: true, word: b"PIG".to_vec(), crates: 2 }, ..standing }) },
        Message::Mine(mine(rolls().remove(2))),
        Message::Start { pass: 1, seed: 2, names: vec![(1000, b"OTTO".to_vec()), (1001, vec![])] },
        Message::Full,
    ];
    let mut random = Random(11);
    for message in all {
        let good = message.bytes();
        assert_eq!(Message::read(&good), Some(message.clone()));
        assert!((0..good.len()).all(|length| Message::read(&good[..length]).is_none()), "cut short: {message:?}");
        for _ in 0..40_000 {
            let mut bytes = good.clone();
            for _ in 0..=random.below(3) {
                let at = random.below(bytes.len() as i32) as usize;
                bytes[at] = random.below(256) as u8;
            }
            if let Some(Message::Room { standing, .. }) = Message::read(&bytes) {
                // Whatever still passes makes a battle or is refused, and breaks nothing.
                let _ = standing.beginning(1, |_| b"X").map(|(beginning, _)| beginning.bytes());
            }
        }
    }
}

#[test]
fn the_files_of_a_level_have_a_sum() {
    let files = installed();
    let with = |pick: Pick| sum_of_files(&files, &Standing { pick, ..room().standing.clone() }).unwrap();
    let first = with(Pick::Level(Group::Rookies, 0));
    assert_eq!(first, with(Pick::Level(Group::Rookies, 0)));
    assert_ne!(first, with(Pick::Level(Group::Rookies, 1)));
    let began = Instant::now();
    let sums: Vec<u32> = Group::ALL.into_iter().flat_map(|group| (0..group.levels().len()).map(move |level| Pick::Level(group, level)))
        .chain([Pick::Word { is_slaughter: false, word: b"TROTTER".to_vec(), crates: 0 }]).map(with).collect();
    println!("{} levels, {:.0} ms each: {sums:08x?}", sums.len(), began.elapsed().as_secs_f64() * 1000.0 / sums.len() as f64);
}
