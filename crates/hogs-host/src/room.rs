//! A room in which up to four PCs settle a battle. The host has it open and keeps how it stands; after every change all of it is said to everybody who is in.
//! The others only say what is theirs: their squad, what they hold, whether they are ready. Nobody sends a battle: each PC makes it from the room by itself.
//!
//! What comes in is not believed. Everything is a small number that has to be one of those that exist, or a short name, and whoever says anything else has to go.
//! No names of files or places on the disk are ever taken from here.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use hogs_formats::Files;
use hogs_render::pages::menu::players::Holder;
use hogs_sim::campaign;
use hogs_sim::chance::{Code, Features, Recipe};
use hogs_sim::faults::Repairs;
use hogs_sim::random::Random;
use hogs_sim::war::Name;
use hogs_sim::several::{Group, PartyRules, PartySquad, Recruit, Roll, Several, PLACES};

use crate::line::{Arrival, Line};
use crate::meeting::Meeting;
use crate::nearby::{is_at_home, is_writable, Notice, Sign};
use crate::online::{hello, Message, Peer, HOST};
use crate::recording::{holder_of, number_of, put, take, Beginning};

/// Who has just come in has to greet at once.
const FOR_A_WORD: Duration = Duration::from_secs(3);
/// More do not stand in the door at a time.
const MOST_AT_THE_DOOR: usize = 8;
/// What one of them may say in a second. A person presses less often.
const MOST_WORDS: usize = 60;
const LONGEST_NAME: u32 = 13;

/// What the battle is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// One of the menu's levels.
    Level(Group, usize),
    /// Made by lot from this word, with so many crates; points count in a slaughter.
    Word { is_slaughter: bool, word: Vec<u8>, crates: usize },
    /// The same from wishes; what they leave open is drawn from this number.
    Wishes { is_slaughter: bool, features: Features, lot: u32 },
}

impl Pick {
    fn name(&self) -> Option<(Group, usize)> {
        match self {
            Pick::Level(group, level) => Some((*group, *level)),
            Pick::Word { .. } | Pick::Wishes { .. } => None,
        }
    }

    /// Whether so many can play there.
    pub fn is_for(&self, players: usize) -> bool {
        match self {
            Pick::Level(group, level) => group.levels().get(*level).is_some_and(|level| level.is_for(players)),
            Pick::Word { .. } | Pick::Wishes { .. } => true,
        }
    }
}

fn group_of(is_slaughter: bool) -> Group {
    if is_slaughter { Group::Slaughter } else { Group::Rookies }
}

/// What belongs to somebody who is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mine {
    pub squad: Roll,
    pub holder: Option<Holder>,
    pub is_ready: bool,
    /// Of the files the chosen level is made of, see [`sum_of_files`].
    pub files: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seat {
    Free,
    Computer(Roll),
    Person { pc: u8, mine: Mine },
}

/// How a room stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub seats: [Seat; PLACES],
    pub pick: Pick,
    pub rules: PartyRules,
    /// The host's, which count for all: whether the computer's pigs walk, and what is repaired.
    pub computers_walk: bool,
    pub repairs: Repairs,
}

fn put_name(out: &mut Vec<u8>, name: Option<&Vec<u8>>) {
    put(out, name.map_or(0, |name| name.len() as u32 + 1));
    name.into_iter().flatten().for_each(|&letter| put(out, letter.into()));
}

/// `None`: that is no name. `Some(None)`: there is none.
fn take_name(left: &mut &[u8]) -> Option<Option<Vec<u8>>> {
    let Some(count) = take(left)?.checked_sub(1) else { return Some(None) };
    if count > LONGEST_NAME {
        return None;
    }
    let name: Vec<u8> = (0..count).map(|_| take(left).and_then(|letter| letter.try_into().ok()).filter(|&letter| is_writable(letter))).collect::<Option<_>>()?;
    Some(Some(name))
}

fn put_roll(out: &mut Vec<u8>, Roll { nation, name, pigs }: &Roll) {
    put(out, *nation as u32);
    put_name(out, name.as_ref());
    put(out, pigs.len() as u32);
    for Recruit { calling, number, name } in pigs {
        put(out, *calling as u32);
        put(out, *number as u32);
        put_name(out, name.as_ref());
    }
}

/// Only a squad that there can be.
fn take_roll(left: &mut &[u8]) -> Option<Roll> {
    const MOST_PIGS: u32 = 8;
    let (nation, name) = (take(left)? as usize, take_name(left)?);
    let count = take(left).filter(|&count| count <= MOST_PIGS)?;
    let pigs = (0..count).map(|_| Some(Recruit { calling: take(left)? as usize, number: take(left)? as usize, name: take_name(left)? })).collect::<Option<_>>()?;
    Some(Roll { nation, name, pigs }).filter(|roll| PartySquad::of_roll(roll).is_some())
}

fn take_bool(left: &mut &[u8]) -> Option<bool> {
    take(left).filter(|&number| number < 2).map(|number| number == 1)
}

impl Mine {
    pub(crate) fn put(&self, out: &mut Vec<u8>) {
        put_roll(out, &self.squad);
        put(out, number_of(self.holder));
        put(out, self.is_ready.into());
        put(out, self.files);
    }

    pub(crate) fn take(left: &mut &[u8]) -> Option<Mine> {
        const MOST_HOLDERS: u32 = 32;
        Some(Mine { squad: take_roll(left)?, holder: holder_of(take(left).filter(|&number| number < MOST_HOLDERS)?), is_ready: take_bool(left)?, files: take(left)? })
    }
}

impl Standing {
    pub(crate) fn put(&self, out: &mut Vec<u8>) {
        for seat in &self.seats {
            match seat {
                Seat::Free => put(out, 0),
                Seat::Computer(squad) => {
                    put(out, 1);
                    put_roll(out, squad);
                }
                Seat::Person { pc, mine } => {
                    put(out, 2);
                    put(out, (*pc).into());
                    mine.put(out);
                }
            }
        }
        match &self.pick {
            Pick::Level(group, level) => [0, *group as u32, *level as u32].into_iter().for_each(|number| put(out, number)),
            Pick::Word { is_slaughter, word, crates } => {
                [1, (*is_slaughter).into(), *crates as u32].into_iter().for_each(|number| put(out, number));
                put_name(out, Some(word));
            }
            Pick::Wishes { is_slaughter, features, lot } => {
                [2, (*is_slaughter).into(), *lot].into_iter().for_each(|number| put(out, number));
                features.values().into_iter().for_each(|value| put(out, value as u32));
            }
        }
        self.rules.values().into_iter().for_each(|value| put(out, value as u32));
        [self.computers_walk, self.repairs.camp_ends, self.repairs.nothing_stops].into_iter().for_each(|is_on| put(out, is_on.into()));
    }

    pub(crate) fn take(left: &mut &[u8]) -> Option<Standing> {
        let mut seats = [const { Seat::Free }; PLACES];
        let mut pcs = Vec::new();
        for seat in &mut seats {
            *seat = match take(left)? {
                0 => Seat::Free,
                1 => Seat::Computer(take_roll(left)?),
                2 => {
                    let pc = take(left).filter(|&pc| (pc as usize) < PLACES && !pcs.contains(&pc))?;
                    pcs.push(pc);
                    Seat::Person { pc: pc as u8, mine: Mine::take(left)? }
                }
                _ => return None,
            };
        }
        let pick = match take(left)? {
            0 => {
                let group = *Group::ALL.get(take(left)? as usize)?;
                Pick::Level(group, take(left).map(|level| level as usize).filter(|&level| level < group.levels().len())?)
            }
            1 => {
                const MOST_CRATES: usize = 3;
                let (is_slaughter, crates) = (take_bool(left)?, take(left).map(|crates| crates as usize).filter(|&crates| crates < MOST_CRATES)?);
                let word = take_name(left)?.filter(|word| (1..=Code::LONGEST).contains(&word.len()))?;
                Pick::Word { is_slaughter, word, crates }
            }
            2 => {
                let (is_slaughter, lot) = (take_bool(left)?, take(left)?);
                let mut values = [0; 8];
                for value in &mut values {
                    *value = take(left)? as usize;
                }
                Pick::Wishes { is_slaughter, features: Features::of(values)?, lot }
            }
            _ => return None,
        };
        let mut values = [0; 6];
        for value in &mut values {
            *value = take(left)? as usize;
        }
        let rules = PartyRules::of(values)?;
        Some(Standing { seats, pick, rules, computers_walk: take_bool(left)?, repairs: Repairs { camp_ends: take_bool(left)?, nothing_stops: take_bool(left)? } })
    }

    fn players(&self) -> usize {
        self.seats.iter().filter(|seat| **seat != Seat::Free).count()
    }

    pub fn free(&self) -> usize {
        PLACES - self.players()
    }

    pub fn mine(&self, pc: u8) -> Option<&Mine> {
        self.seats.iter().find_map(|seat| if let Seat::Person { pc: its, mine } = seat { (*its == pc).then_some(mine) } else { None })
    }

    /// All that the PCs need to begin, and nothing that could still differ. `names`: of the squads and pigs, in the host's language.
    fn several(&self) -> Option<Several> {
        let squads = |seat: &Seat| match seat {
            Seat::Free => None,
            Seat::Computer(squad) | Seat::Person { mine: Mine { squad, .. }, .. } => Some(PartySquad::of_roll(squad)),
        };
        let by_computer = self.seats.iter().filter(|seat| **seat != Seat::Free).map(|seat| matches!(seat, Seat::Computer(_))).collect();
        let mut several = Several::of_room(by_computer, self.seats.iter().filter_map(squads).collect::<Option<_>>()?, self.rules)?;
        match &self.pick {
            Pick::Level(group, level) => several.choose_level(*group, *group.levels().get(*level)?),
            Pick::Word { is_slaughter, word, crates } => several.make_level(group_of(*is_slaughter), Recipe::by_code(Code::of(word)?, *crates)),
            Pick::Wishes { is_slaughter, features, lot } => several.make_level(group_of(*is_slaughter), Recipe::by_features(features, &mut Random(*lot))),
        }
        Some(several)
    }

    /// The battle that follows from this room, the same on every PC, and for each player the PC that plays them.
    /// `texts`: the game's own names, in the language of this PC.
    pub fn beginning<'t>(&self, seed: u32, texts: impl Copy + Fn(i32) -> &'t [u8]) -> Option<(Beginning, Vec<u8>)> {
        let several = self.several()?;
        let places = self.seats.iter().filter_map(|seat| match seat {
            Seat::Free => None,
            // The host decides what only the computer does.
            Seat::Computer(_) => Some(HOST),
            Seat::Person { pc, .. } => Some(*pc),
        }).collect();
        // Volumes and speech are part of the battle's state, and every PC has its own: so those of the battle are always the same.
        const VOLUMES: [i16; 2] = [80, 80];
        // Pigs with a name of the game are called by its number. With the letters beside it all PCs can show those of the host.
        let mut names = several.names(texts);
        names.extend(several.squads.iter().flat_map(|squad| &squad.members).filter_map(|soldier| if let Name::Text(number) = soldier.name { Some((number, texts(number).to_vec())) } else { None }));
        let beginning = Beginning { choice: several.choice(seed), computers_walk: self.computers_walk, repairs: self.repairs, has_speech: true, volumes: VOLUMES, names };
        Some((beginning, places))
    }
}

/// Keeps what is read.
struct Listening<'a> {
    files: &'a dyn Files,
    sum: std::cell::Cell<u32>,
}

impl Files for Listening<'_> {
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let bytes = self.files.read(name)?;
        let sum = bytes.iter().fold(self.sum.get(), |sum, &byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193));
        self.sum.set(sum);
        Ok(bytes)
    }
}

/// Of all files that the battle is made of. Two PCs with other ones would soon play two battles.
pub fn sum_of_files(files: &dyn Files, standing: &Standing) -> Result<u32, String> {
    let listening = Listening { files, sum: 0x811c_9dc5.into() };
    let mut full = standing.clone();
    // Who plays does not matter for that, but somebody has to.
    let squad = Seat::Computer(PartySquad::of_roll(&any_roll()).ok_or("no squad")?.roll());
    full.seats = [Seat::Person { pc: HOST, mine: Mine { squad: any_roll(), holder: None, is_ready: false, files: 0 } }, squad, Seat::Free, Seat::Free];
    let choice = full.several().ok_or("there is no such battle")?.choice(0);
    campaign::load(&listening, &choice)?;
    Ok(listening.sum.get())
}

fn any_roll() -> Roll {
    Roll { nation: 0, name: None, pigs: (0..8).map(|number| Recruit { calling: 0, number, name: None }).collect() }
}

/// Why one can not come in, or is no longer in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Another version, which the other one has.
    Version(String),
    Full,
    /// Nobody is there, or the line has ended.
    Gone,
    Nonsense,
}

/// Why the host can not begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hurdle {
    /// Two at least, and two of them persons at their PCs.
    TooFew,
    /// The level is not for so many.
    TooMany,
    /// Their files of the level are others, by their place.
    Files(usize),
    NotReady,
}

/// Somebody who is in.
struct Guest {
    pc: u8,
    line: Line,
    second: Instant,
    words: usize,
}

/// The room at the host.
pub struct Room {
    door: TcpListener,
    sign: Option<Sign>,
    version: String,
    /// The host's squad, by which the room is called.
    pub name: Vec<u8>,
    pub standing: Standing,
    guests: Vec<Guest>,
    /// Have come in, but not greeted yet.
    hall: VecDeque<(Line, Instant)>,
}

impl Room {
    /// From now on this PC listens, until the room is dropped. `at`: everywhere in the home network, or only here in tests.
    pub fn open(at: Ipv4Addr, port: u16, name: Vec<u8>, standing: Standing) -> std::io::Result<Room> {
        let door = TcpListener::bind((at, port))?;
        door.set_nonblocking(true)?;
        // Without the sign one still comes in by the address.
        let sign = Sign::put_up(at, door.local_addr()?.port()).ok();
        Ok(Room { door, sign, version: env!("CARGO_PKG_VERSION").into(), name, standing, guests: Vec::new(), hall: VecDeque::new() })
    }

    /// For the same room after the battle.
    pub fn door(&self) -> std::io::Result<TcpListener> {
        self.door.try_clone()
    }

    /// The room after a battle. Only the host and the computers sit there; the others come in again by themselves.
    pub fn open_again(door: TcpListener, name: Vec<u8>, mut standing: Standing) -> std::io::Result<Room> {
        for seat in &mut standing.seats {
            if matches!(seat, Seat::Person { pc, .. } if *pc != HOST) { *seat = Seat::Free }
        }
        let address = door.local_addr()?;
        let SocketAddr::V4(at) = address else { return Err(ErrorKind::AddrNotAvailable.into()) };
        let sign = Sign::put_up(*at.ip(), address.port()).ok();
        Ok(Room { door, sign, version: env!("CARGO_PKG_VERSION").into(), name, standing, guests: Vec::new(), hall: VecDeque::new() })
    }

    pub fn port(&self) -> u16 {
        self.door.local_addr().map_or(0, |address| address.port())
    }

    fn notice(&self) -> Notice {
        Notice { name: self.name.clone(), version: self.version.clone(), level: self.standing.pick.name(), free: self.standing.free() }
    }

    /// Who has come, said something, or gone since the last picture. `true`: something has changed.
    pub fn look(&mut self) -> bool {
        let notice = self.notice();
        if let Some(sign) = &mut self.sign {
            sign.answer(&notice);
        }
        self.let_in();
        let before = self.standing.clone();
        self.greet();
        self.hear();
        let has_changed = self.standing != before;
        if has_changed {
            self.tell();
        }
        has_changed
    }

    fn let_in(&mut self) {
        for _ in 0..MOST_AT_THE_DOOR {
            match self.door.accept() {
                Ok((stream, from)) if is_at_home(&from) && self.hall.len() < MOST_AT_THE_DOOR => {
                    if let Ok(mut line) = stream.set_nonblocking(false).and_then(|()| Line::over(stream)) {
                        line.send(&hello());
                        self.hall.push_back((line, Instant::now()));
                    }
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => return,
                Err(_) => {}
            }
        }
    }

    fn greet(&mut self) {
        for _ in 0..self.hall.len() {
            let Some((mut line, since)) = self.hall.pop_front() else { return };
            match line.heard() {
                None | Some(Arrival::Message(Message::StillHere)) if since.elapsed() < FOR_A_WORD => self.hall.push_back((line, since)),
                Some(Arrival::Message(said)) if said == hello() => self.seat(line),
                // It has heard our version and says that by itself.
                Some(Arrival::Message(Message::Hello { .. })) => leave(line),
                _ => line.cut(),
            }
        }
    }

    /// On the first free place, with a squad that it will change at once.
    fn seat(&mut self, mut line: Line) {
        let pc = (1..PLACES as u8).find(|&pc| self.guests.iter().all(|guest| guest.pc != pc));
        let free = self.standing.seats.iter().position(|seat| *seat == Seat::Free);
        let (Some(pc), Some(free)) = (pc, free) else {
            line.send(&Message::Full);
            return leave(line);
        };
        self.standing.seats[free] = Seat::Person { pc, mine: Mine { squad: any_roll(), holder: None, is_ready: false, files: 0 } };
        self.guests.push(Guest { pc, line, second: Instant::now(), words: 0 });
    }

    fn hear(&mut self) {
        let mut out = Vec::new();
        for guest in &mut self.guests {
            if guest.second.elapsed() >= Duration::from_secs(1) {
                (guest.second, guest.words) = (Instant::now(), 0);
            }
            while let Some(arrival) = guest.line.heard() {
                guest.words += 1;
                match arrival {
                    Arrival::Message(Message::StillHere) => {}
                    Arrival::Message(Message::Mine(mine)) if guest.words <= MOST_WORDS => {
                        let seat = self.standing.seats.iter_mut().find(|seat| matches!(seat, Seat::Person { pc, .. } if *pc == guest.pc));
                        if let Some(seat) = seat {
                            *seat = Seat::Person { pc: guest.pc, mine };
                        }
                    }
                    _ => {
                        out.push(guest.pc);
                        break;
                    }
                }
            }
        }
        out.into_iter().for_each(|pc| self.send_away(pc));
    }

    /// Or it has gone by itself. Its place is free again.
    pub fn send_away(&mut self, pc: u8) {
        if let Some(at) = self.guests.iter().position(|guest| guest.pc == pc) {
            leave(self.guests.remove(at).line);
        }
        for seat in &mut self.standing.seats {
            if matches!(seat, Seat::Person { pc: its, .. } if *its == pc) {
                *seat = Seat::Free;
            }
        }
    }

    /// The host has changed something.
    pub fn change(&mut self, change: impl FnOnce(&mut Standing)) {
        let before = self.standing.clone();
        change(&mut self.standing);
        if self.standing.pick != before.pick || self.standing.rules != before.rules {
            // It is another battle now: everybody looks at it first.
            for seat in &mut self.standing.seats {
                if let Seat::Person { mine, pc } = seat { mine.is_ready &= *pc == HOST }
            }
        }
        if self.standing != before {
            self.tell();
        }
    }

    fn tell(&mut self) {
        for guest in &mut self.guests {
            guest.line.send(&Message::Room { me: guest.pc, standing: Box::new(self.standing.clone()) });
        }
    }

    pub fn hurdle(&self) -> Option<Hurdle> {
        let persons = self.standing.seats.iter().filter(|seat| matches!(seat, Seat::Person { .. })).count();
        let files = self.standing.mine(HOST).map_or(0, |mine| mine.files);
        let other = |seat: &Seat| matches!(seat, Seat::Person { mine, .. } if mine.files != files);
        let not_ready = |seat: &Seat| matches!(seat, Seat::Person { pc, mine } if *pc != HOST && !mine.is_ready);
        match () {
            _ if persons < 2 => Some(Hurdle::TooFew),
            _ if !self.standing.pick.is_for(self.standing.players()) => Some(Hurdle::TooMany),
            _ if self.standing.seats.iter().any(not_ready) => Some(Hurdle::NotReady),
            _ => self.standing.seats.iter().position(other).map(Hurdle::Files),
        }
    }

    /// The battle begins for all who are in. Nobody else comes in any more, but whoever loses the line finds back. `passes`: numbers nobody can guess.
    pub fn begin<'t>(self, seed: u32, mut passes: impl FnMut() -> u32, texts: impl Copy + Fn(i32) -> &'t [u8]) -> Option<(Beginning, Vec<Peer>, Vec<u8>)> {
        let (beginning, places) = self.standing.beginning(seed, texts)?;
        let Room { door, guests, .. } = self;
        let peers = guests.into_iter().map(|Guest { pc, mut line, .. }| {
            let pass = passes();
            // Names are in the host's language for all, as pigs are named in the battle's state.
            line.send(&Message::Start { pass, seed, names: beginning.names.clone() });
            Peer::new(pc, line, door.try_clone().ok().map(Meeting::Host), pass)
        }).collect();
        Some((beginning, peers, places))
    }
}

/// The goodbye may take a moment, and the game does not wait for it.
fn leave(line: Line) {
    std::thread::spawn(|| line.end());
}

/// The room as one of the others sees it.
pub struct Visit {
    pub at: SocketAddr,
    line: Option<Line>,
    /// Comes in while the game goes on.
    coming: Option<std::sync::mpsc::Receiver<Result<Line, Refusal>>>,
    pub me: u8,
    /// Nothing before one is in.
    pub standing: Option<Standing>,
}

/// What has happened in a room one visits.
#[derive(Debug, PartialEq)]
pub enum News {
    Nothing,
    Changed,
    Out(Refusal),
    /// The battle begins.
    Start { pass: u32, seed: u32, names: Vec<(i32, Vec<u8>)> },
}

impl Visit {
    /// Goes to a room. Only one of the same home.
    pub fn begin(at: SocketAddr) -> Result<Visit, Refusal> {
        if !is_at_home(&at) {
            return Err(Refusal::Gone);
        }
        let (comes, coming) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = comes.send(knock(at));
        });
        Ok(Visit { at, line: None, coming: Some(coming), me: 0, standing: None })
    }

    /// In no room at all.
    pub fn nowhere() -> Visit {
        Visit { at: (Ipv4Addr::LOCALHOST, 0).into(), line: None, coming: None, me: HOST, standing: None }
    }

    pub fn look(&mut self) -> News {
        if let Some(coming) = &self.coming {
            match coming.try_recv() {
                Ok(Ok(line)) => (self.line, self.coming) = (Some(line), None),
                Ok(Err(refusal)) => return News::Out(refusal),
                Err(_) => return News::Nothing,
            }
        }
        let mut news = News::Nothing;
        while let Some(arrival) = self.line.as_mut().and_then(Line::heard) {
            news = match arrival {
                Arrival::Message(Message::StillHere) => continue,
                Arrival::Message(Message::Room { me, standing }) if standing.mine(me).is_some() && me != HOST => {
                    (self.me, self.standing) = (me, Some(*standing));
                    News::Changed
                }
                Arrival::Message(Message::Start { pass, seed, names }) if self.standing.is_some() => return News::Start { pass, seed, names },
                Arrival::Message(Message::Full) => return News::Out(Refusal::Full),
                Arrival::Gone | Arrival::Silent | Arrival::Message(Message::Leaves) => return News::Out(Refusal::Gone),
                _ => return News::Out(Refusal::Nonsense),
            };
        }
        news
    }

    pub fn say(&mut self, mine: Mine) {
        if let Some(line) = &mut self.line {
            line.send(&Message::Mine(mine));
        }
    }

    /// The battle as the host has begun it, and the way to them.
    pub fn start<'t>(mut self, pass: u32, seed: u32, names: Vec<(i32, Vec<u8>)>, texts: impl Copy + Fn(i32) -> &'t [u8]) -> Option<(Beginning, Peer, Vec<u8>, u8)> {
        let (beginning, places) = self.standing.take()?.beginning(seed, texts)?;
        // Only the letters may be others: who is named is the same everywhere.
        let is_same = names.len() == beginning.names.len() && names.iter().zip(&beginning.names).all(|(one, other)| one.0 == other.0);
        let line = self.line.take()?;
        is_same.then(|| (Beginning { names, ..beginning }, Peer::new(HOST, line, Some(Meeting::Join(self.at)), pass), places, self.me))
    }

    pub fn end(mut self) {
        if let Some(line) = self.line.take() {
            leave(line);
        }
    }
}

fn knock(at: SocketAddr) -> Result<Line, Refusal> {
    const PATIENCE: Duration = Duration::from_secs(5);
    let stream = TcpStream::connect_timeout(&at, PATIENCE).map_err(|_| Refusal::Gone)?;
    let mut line = Line::over(stream).map_err(|_| Refusal::Gone)?;
    line.send(&hello());
    loop {
        match line.wait(PATIENCE) {
            Some(Arrival::Message(Message::StillHere)) => {}
            Some(Arrival::Message(said)) if said == hello() => return Ok(line),
            Some(Arrival::Message(Message::Hello { program, .. })) => {
                line.end();
                let is_plain = program.len() <= 12 && program.bytes().all(|letter| letter.is_ascii_alphanumeric() || b".-".contains(&letter));
                return Err(if is_plain { Refusal::Version(program) } else { Refusal::Nonsense });
            }
            other => {
                line.cut();
                return Err(if matches!(other, None | Some(Arrival::Gone | Arrival::Silent)) { Refusal::Gone } else { Refusal::Nonsense });
            }
        }
    }
}
