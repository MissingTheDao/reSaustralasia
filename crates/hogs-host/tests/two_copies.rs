//! One battle on two PCs, here as two copies in one program: each is pressed by somebody of its own and hears something else in every step. Only the messages
//! go from one to the other. After every step both must stand the same, in what a check number holds and in everything else. `HOGS_DATA` names the folder of an
//! installed game. With `LINK=host:<address>` or `LINK=join:<address>` this is only one of the two, and the other one is another program.

#[allow(dead_code, reason = "shared with those that play the campaign")]
mod by_keys;

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use by_keys::{advice, Held};
use hogs_formats::Files;
use hogs_host::line::Line;
use hogs_host::meeting::{self, Meeting};
use hogs_host::online::{decides, Link, Peer, Trouble, HOST};
use hogs_host::play::{open, play_back, step};
use hogs_host::recording::{note, Beginning, Heard, Recorder, Stop};
use hogs_render::hud::text::Texts;
use hogs_sim::computer::Computer;
use hogs_sim::random::Random;
use hogs_sim::several::{Group, PartyRules, Place, Rule, Several};
use hogs_sim::stage::{keys, Outcome, State};
use hogs_sim::world::World;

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

/// One of the two.
struct Copy {
    world: World,
    recorder: Recorder<std::fs::File>,
    file: PathBuf,
    link: Link,
    /// What is pressed and heard here only.
    lot: Random,
    turn: i32,
    in_turn: u32,
    mind: Computer,
    decided: u32,
    /// Turns into which this one did something while the other one decided.
    ignored: u32,
    end: Option<State>,
    lied: bool,
}

impl Copy {
    fn new(files: &Installed, beginning: &Beginning, (line, meeting): (Line, Option<Meeting>), me: u8, places: &[u8]) -> Copy {
        Copy::with(files, beginning, vec![Peer::new(1 - me, line, meeting, PASS)], me, places)
    }

    fn with(files: &Installed, beginning: &Beginning, peers: Vec<Peer>, me: u8, places: &[u8]) -> Copy {
        let world = open(files, beginning).unwrap();
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let file = std::env::temp_dir().join(format!("hogs-two-copies-{}-{}.hogsplay", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        let recorder = Recorder::begin(std::fs::File::create(&file).unwrap(), beginning).unwrap();
        let mut link = Link::new(peers, places.to_vec(), me);
        link.open(&world);
        Copy { world, recorder, file, link, lot: Random(77 + u32::from(me)), turn: -1, in_turn: 0, mind: Computer::default(), decided: 0, ignored: 0, end: None, lied: false }
    }

    /// Whoever sits here presses something in any case, and the device says something else than that of the other PC.
    fn hands(&mut self) -> (Held, Heard) {
        let world = &self.world;
        let speaker = if self.lot.below(40) == 0 { world.pigs.iter().copied().find(|&pig| world.exists(pig)) } else { None };
        let sounds = if self.lot.below(25) == 0 { world.pigs.iter().take(2).map(|&pig| (pig, Some(self.lot.below(90)))).collect() } else { Vec::new() };
        let heard = Heard { voice: 0, speaker, sounds };
        if !self.link.is_mine(world) {
            self.ignored += 1;
            return (Held(self.lot.draw() as u32 & 0xffff, 0x0101_0000), heard);
        }
        let side = world.stage.at_play;
        if world.battle.turn != self.turn {
            (self.turn, self.mind, self.in_turn) = (world.battle.turn, Computer { is_perfect: true, ..Computer::default() }, 0);
        }
        self.in_turn += 1;
        if world.stage.players[side].by_computer {
            // A pause may have begun in the very step in which the computer took over.
            let ends = world.stage.state == State::Paused && self.link.steps().is_multiple_of(20);
            return (Held(if ends { keys::START } else { 0 }, 0), heard);
        }
        let go = |world: &mut _, mut held: Held, _: &mut u32| step(world, &mut held);
        let mut held = advice(&go, world, side, 0, &mut self.mind, self.in_turn < 1300);
        let asks = matches!(world.stage.state, State::Opening | State::GetReady | State::NextPlayer | State::Left | State::Decided);
        if asks && self.link.steps() % 12 < 6 { held.0 |= keys::ACTION }
        // A pause now and then, and out of it again.
        if self.lot.below(700) == 0 { held.0 |= keys::START }
        if world.stage.state == State::Paused { held.0 = if self.link.steps().is_multiple_of(20) { keys::START } else { 0 } }
        (held, heard)
    }

    /// As far as it gets now. `lie`: after so many steps something is changed here behind everybody's back.
    fn go_on(&mut self, lie: Option<u32>) -> bool {
        self.link.listen();
        if self.end.is_some() || !self.link.can_step(&self.world) {
            return false;
        }
        if lie.is_some_and(|at| self.link.steps() == at) && !self.lied {
            self.lied = true;
            self.world.random.0 ^= 1;
        }
        let (mut held, heard) = self.hands();
        let outcome = if self.link.is_mine(&self.world) {
            self.decided += 1;
            Some(self.link.decide(&mut self.recorder, &mut self.world, false, &heard, &mut held, step).unwrap())
        } else {
            self.link.follow(&mut self.recorder, &mut self.world, step).unwrap()
        };
        if let Some(Outcome::Ends(state)) = outcome { self.end = Some(state) }
        true
    }
}

/// Everything there is in a battle, and not only what the check number holds.
fn assert_same(one: &World, other: &World, step: u32) {
    assert_eq!(note(one), note(other), "after step {step}");
    macro_rules! same { ($($field:ident),*) => { $( assert!(one.$field == other.$field, "{} after step {step}", stringify!($field)); )* } }
    same!(order, pickups, moving, impacts, cells, pigs, starts, wind, underfoot, is_lifting, stage, computers, clouds, time, faults, camera, busy, calm, battle);
    assert_eq!(one.random.0, other.random.0);
    assert!(one.ground.heights == other.ground.heights, "ground after step {step}");
    assert_eq!(format!("{:?}{:?}", one.spots, one.wishes), format!("{:?}{:?}", other.spots, other.wishes), "after step {step}");
    for &id in &one.order {
        assert!(one.thing(id) == other.thing(id), "{id:?} after step {step}");
    }
}

fn beginning(files: &Installed, seats: &[Place; 4], level: usize, seed: u32) -> Beginning {
    let (texts, mut random) = (Texts::load(files).unwrap(), Random(seed));
    let mut rules = PartyRules::default();
    rules.change(Rule::SuddenDeath, 1);
    let mut several = Several::seat(seats, rules, &mut random).unwrap();
    (0..several.squads.len()).for_each(|player| several.prepare(player, &mut random));
    let count = several.squads.len();
    let (group, &level) = Group::ALL.into_iter().flat_map(|group| group.levels().iter().filter(|level| level.is_for(count)).map(move |level| (group, level))).nth(level).unwrap();
    several.choose_level(group, level);
    Beginning { choice: several.choice(seed), computers_walk: true, repairs: Default::default(), has_speech: true, volumes: [0, 0], names: several.names(|number| texts.of_menus(number)) }
}

fn installed() -> Installed {
    Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into())
}

fn number(name: &str, usual: usize) -> usize {
    std::env::var(name).map_or(usual, |v| v.parse().unwrap())
}

const PERSON: Place = Place::Person;
const PASS: u32 = 4711;

/// `LEVEL=n`, `SEED=n`, `MOST=steps`.
fn play(seats: &[Place; 4], places: &[u8]) {
    let (files, began) = (installed(), Instant::now());
    let most = number("MOST", 60_000) as u32;
    let beginning = beginning(&files, seats, number("LEVEL", 0), number("SEED", 1) as u32);
    let (one, other) = Line::pair();
    let mut both = [(one, 0), (other, 1)].map(|(line, me)| Copy::new(&files, &beginning, (line, None), me, places));
    let (mut compared, mut changes, mut decider, mut order) = (0, 0, 0, Vec::new());
    // How the battle stood after each step at the one that is ahead, until the other one comes there.
    let mut ahead: VecDeque<(u32, World)> = VecDeque::new();
    while both.iter().any(|copy| copy.end.is_none()) {
        assert!(compared < most, "equal for {most} steps, but it has no end");
        // Who comes first changes, and now and then one of them lags.
        let first = both[0].lot.below(2) as usize;
        let times = 1 + both[1].lot.below(4) as usize;
        let mut has_moved = false;
        for copy in std::iter::repeat_n(first, times).chain([1 - first]) {
            let copy = &mut both[copy];
            if !copy.go_on(None) { continue }
            has_moved = true;
            assert_eq!(copy.link.trouble(), None, "after step {}", copy.link.steps());
            if compared + ahead.len() as u32 >= copy.link.steps() {
                let (step, other) = ahead.pop_front().unwrap();
                assert_eq!(step, copy.link.steps());
                assert_same(&copy.world, &other, step);
                compared = step;
                let now = decides(&other);
                (changes, decider) = (changes + u32::from(now != decider), now);
                if order.last() != Some(&(other.battle.turn, other.stage.at_play)) { order.push((other.battle.turn, other.stage.at_play)) }
            } else {
                ahead.push_back((copy.link.steps(), copy.world.clone()));
            }
        }
        if !has_moved { std::thread::sleep(Duration::from_micros(20)) }
    }
    assert_eq!(compared, both[0].link.steps(), "every step was compared");
    let order: String = order.iter().map(|(_, player)| player.to_string()).collect();
    let [one, other] = &both;
    println!("{} steps, {:?}, {} turns, decided by {} and {}, {changes} changes, pressed in vain {} and {}; turns of {order}; {:.0} s", one.link.steps(), one.end, one.world.battle.turn, one.decided, other.decided, one.ignored, other.ignored, began.elapsed().as_secs_f64());
    assert!(one.end.is_some() && one.end == other.end, "it has an end");
    assert!(changes > 1 && one.ignored > 100 && other.ignored > 100);
    assert_same(&one.world, &other.world, one.link.steps());
    let end = note(&one.world);
    let files_of = both.map(|copy| {
        copy.recorder.end().unwrap();
        let written = std::fs::read(&copy.file).unwrap();
        std::fs::remove_file(copy.file).unwrap();
        written
    });
    assert!(files_of[0] == files_of[1], "both have written down the same");
    let (world, _, stop) = play_back(&files, &files_of[0], |_, _| {}).unwrap();
    assert_eq!((note(&world), stop), (end, Stop::End), "it plays back");
}

/// Who leaves after how many steps, and when then: on their own turn, on somebody else's, or in a pause of their own.
#[derive(Debug, Clone, Copy, PartialEq)]
enum When { Own, Others, Paused }

/// Several PCs with a person each, all lines to the first. After the steps of `leaves` that PC goes, one after the other. What stays equal is compared after
/// every step, and in the end what each has written down.
fn play_over_the_host(seats: &[Place; 4], leaves: &[(u8, u32, When)]) -> Vec<Option<Trouble>> {
    let (files, began, seed) = (installed(), Instant::now(), number("SEED", 1) as u32);
    let most = number("MOST", 60_000) as u32;
    let beginning = beginning(&files, seats, number("LEVEL", 0), seed);
    let mut persons = 0..;
    let places: Vec<u8> = seats.iter().filter(|&&seat| seat != Place::Nobody).map(|&seat| if seat == PERSON { persons.next().unwrap() } else { HOST }).collect();
    let count = persons.next().unwrap();
    let (mut hosts, mut copies) = (Vec::new(), Vec::new());
    for pc in 1..count {
        let (one, other) = Line::pair();
        hosts.push(Peer::new(pc, one, None, PASS));
        copies.push(Copy::with(&files, &beginning, vec![Peer::new(HOST, other, None, PASS)], pc, &places));
    }
    copies.insert(0, Copy::with(&files, &beginning, hosts, HOST, &places));
    let mut all: Vec<Option<Copy>> = copies.into_iter().map(Some).collect();
    let mut troubles = vec![None; all.len()];
    let mut leaves = leaves.iter().copied().peekable();
    let mut lot = Random(seed);
    // How the battle stood after each step at whoever took it first, until all have.
    let (mut stood, mut first): (VecDeque<World>, u32) = (VecDeque::new(), 1);
    let mut compared = 0;
    while all.iter().flatten().any(|copy| copy.end.is_none()) {
        let Some(pc) = Some(lot.below(all.len() as i32) as usize).filter(|&pc| all[pc].is_some()) else { continue };
        let copy = all[pc].as_mut().unwrap();
        let now = (&copy.world.stage.state, copy.world.battle.turn, copy.world.stage.at_play, copy.world.stage.pause.state_before, copy.world.stage.paused_by, copy.world.faults.stands_still, copy.world.camera.mode);
        assert!(copy.link.steps() < most, "equal for {most} steps, but it has no end: {now:?}, state since {} of {}", copy.world.stage.state_since, copy.world.battle.clock);
        if copy.go_on(None) && copy.link.trouble() != Some(Trouble::ILeave) {
            let at = (copy.link.steps() - first) as usize;
            match stood.get(at) {
                Some(world) => { assert_same(&copy.world, world, copy.link.steps()); compared += 1; }
                None => { assert_eq!(at, stood.len()); stood.push_back(copy.world.clone()); }
            }
        }
        let trouble = copy.link.trouble();
        let goes = leaves.peek().is_some_and(|&(who, after, when)| usize::from(who) == pc && copy.link.steps() >= after && match when {
            When::Own => copy.link.is_mine(&copy.world) && copy.world.stage.state == State::Normal,
            When::Others => !copy.link.is_mine(&copy.world),
            When::Paused => copy.link.is_mine(&copy.world) && copy.world.stage.state == State::Paused,
        });
        if goes { leaves.next(); }
        if goes || trouble.is_some() {
            assert!(goes || matches!(trouble, Some(Trouble::Left | Trouble::HostLeft)), "PC {pc}: {trouble:?} after step {}", copy.link.steps());
            let copy = all[pc].take().unwrap();
            troubles[pc] = trouble;
            println!("PC {pc} {} after step {}, turn {}, in {:?}", if goes { "goes" } else { "stops" }, copy.link.steps(), copy.world.battle.turn, copy.world.stage.state);
            copy.link.end();
            std::fs::remove_file(copy.file).unwrap();
        }
        let slowest = all.iter().flatten().map(|copy| copy.link.steps()).min().unwrap_or(first);
        while first <= slowest && !stood.is_empty() { stood.pop_front(); first += 1; }
    }
    assert!(leaves.next().is_none(), "somebody never went");
    let mut written: Vec<Vec<u8>> = Vec::new();
    for copy in all.into_iter().flatten() {
        println!("{} steps, {:?}, {} turns, {} decided here, winners {:?}", copy.link.steps(), copy.end, copy.world.battle.turn, copy.decided, &copy.world.stage.winners[..seats.len()]);
        let end = note(&copy.world);
        copy.recorder.end().unwrap();
        written.push(std::fs::read(&copy.file).unwrap());
        std::fs::remove_file(copy.file).unwrap();
        if written.len() == 1 {
            let (world, _, stop) = play_back(&files, &written[0], |_, _| {}).unwrap();
            assert_eq!((note(&world), stop), (end, Stop::End), "it plays back");
        }
    }
    assert!(written.windows(2).all(|pair| pair[0] == pair[1]), "all have written down the same");
    println!("{compared} steps compared; {:.0} s", began.elapsed().as_secs_f64());
    troubles
}

const NOBODY: Place = Place::Nobody;

#[test]
fn three_pcs_to_the_end() {
    play_over_the_host(&[PERSON, PERSON, PERSON, NOBODY], &[]);
}

#[test]
fn four_pcs_to_the_end() {
    play_over_the_host(&[PERSON, PERSON, PERSON, PERSON], &[]);
}

/// The computer plays on for whoever goes, in the same step for all that stay, and they come to the same end.
#[test]
fn the_computer_takes_over() {
    for when in [When::Own, When::Others, When::Paused] {
        println!("{when:?}");
        play_over_the_host(&[PERSON, PERSON, PERSON, NOBODY], &[(1, 900, when)]);
    }
}

#[test]
fn two_go_one_after_the_other_and_the_last_one_stays() {
    let troubles = play_over_the_host(&[PERSON, PERSON, PERSON, PERSON], &[(3, 700, When::Others), (1, 1100, When::Own), (2, 1500, When::Others)]);
    assert_eq!(troubles[0], Some(Trouble::Left), "nobody else is there any more");
}

/// All lines go to the host: without them nobody can play on, and nobody has won.
#[test]
fn the_host_ends_it_for_everybody() {
    let troubles = play_over_the_host(&[PERSON, PERSON, PERSON, NOBODY], &[(0, 800, When::Own)]);
    assert_eq!(troubles[1..], [Some(Trouble::HostLeft); 2]);
    // With two left it is as with two from the beginning.
    let troubles = play_over_the_host(&[PERSON, PERSON, PERSON, NOBODY], &[(2, 500, When::Others), (0, 1000, When::Own)]);
    assert_eq!(troubles[1], Some(Trouble::Left));
}

#[test]
fn two_persons_to_the_end() {
    play(&[PERSON, PERSON, Place::Nobody, Place::Nobody], &[0, 1]);
}

/// The computers' turns are decided by the first person's PC.
#[test]
fn with_computers_between_them() {
    play(&[Place::Computer, PERSON, Place::Computer, PERSON], &[0, 0, 0, 1]);
}

/// One number changed behind everybody's back is noticed in the same step, whoever decides then, and both hear of it.
#[test]
fn a_difference_shows_at_once() {
    let files = installed();
    let beginning = beginning(&files, &[PERSON, PERSON, Place::Nobody, Place::Nobody], 0, 3);
    for (liar, at) in [(0, 200), (1, 200), (0, 1500), (1, 1500)] {
        let (one, other) = Line::pair();
        let mut both = [(one, 0), (other, 1)].map(|(line, me)| Copy::new(&files, &beginning, (line, None), me, &[0, 1]));
        let began = Instant::now();
        while both.iter().any(|copy| copy.link.trouble().is_none()) {
            for (i, copy) in both.iter_mut().enumerate() { copy.go_on((i == liar).then_some(at)); }
            assert!(began.elapsed() < Duration::from_secs(60), "nobody has noticed anything");
        }
        for copy in both {
            assert_eq!(copy.link.trouble(), Some(Trouble::Parted(at + 1)));
            std::fs::remove_file(copy.file).unwrap();
        }
    }
}

/// What lies between them: everything goes through until so many bytes have, then it breaks, perhaps in the middle of a word. Each new line gets the next number.
fn between(inside: SocketAddr, breaks: Vec<usize>) -> SocketAddr {
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let outside = door.local_addr().unwrap();
    std::thread::spawn(move || {
        for most in breaks {
            let (one, other) = (door.accept().unwrap().0, TcpStream::connect(inside).unwrap());
            let gone = Arc::new(AtomicUsize::new(0));
            let ways = [(one.try_clone().unwrap(), other.try_clone().unwrap()), (other, one)].map(|(mut from, mut to)| {
                let gone = gone.clone();
                std::thread::spawn(move || {
                    let mut bytes = [0; 7];
                    while let Ok(count @ 1..) = from.read(&mut bytes) {
                        if gone.fetch_add(count, Ordering::Relaxed) > most || to.write_all(&bytes[..count]).is_err() { break }
                    }
                    let _ = (from.shutdown(Shutdown::Both), to.shutdown(Shutdown::Both));
                })
            });
            ways.into_iter().for_each(|way| way.join().unwrap());
        }
    });
    outside
}

/// Two that play each in a thread of its own. Gives back both, and when they stopped.
fn over_a_line(breaks: Vec<usize>) -> [(Copy, Instant); 2] {
    // A free address: nobody else here asks for one that was just given back.
    let inside = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let outside = between(inside, breaks);
    let side = move |me: u8| {
        let files = installed();
        let beginning = beginning(&files, &[PERSON, PERSON, Place::Nobody, Place::Nobody], 2, 5);
        let (line, meeting) = if me == 0 { meeting::host(inside) } else { std::thread::sleep(Duration::from_millis(200)); meeting::join(outside) }.unwrap();
        let mut copy = Copy::new(&files, &beginning, (line, Some(meeting)), me, &[0, 1]);
        while copy.end.is_none() && copy.link.trouble().is_none() {
            if !copy.go_on(None) { std::thread::sleep(Duration::from_micros(50)) }
        }
        (copy, Instant::now())
    };
    std::thread::scope(|scope| {
        let host = scope.spawn(move || side(0));
        let guest = scope.spawn(move || {
            let (copy, when) = side(1);
            // It stays until the other one has heard the end.
            if copy.end.is_some() { std::thread::sleep(Duration::from_millis(300)) }
            (copy, when)
        });
        [host.join().unwrap(), guest.join().unwrap()]
    })
}

/// The line breaks again and again, and the battle goes on where it was, to its end.
#[test]
fn a_line_that_breaks_comes_back() {
    let breaks: Vec<usize> = (1..30).map(|i| 1500 + i * 997).chain([usize::MAX]).collect();
    let [(host, _), (guest, _)] = over_a_line(breaks);
    println!("{} steps, {:?}", host.link.steps(), host.end);
    assert!(host.end.is_some() && host.end == guest.end, "{:?} {:?}", host.link.trouble(), guest.link.trouble());
    assert_same(&host.world, &guest.world, host.link.steps());
    // Once it is over, nobody wins or loses by leaving.
    let winner = host.world.stage.winners.iter().position(|&wins| wins);
    for (copy, by_me) in [(&host, false), (&host, true), (&guest, false), (&guest, true)] {
        assert!(copy.link.is_over() && winner_if_left(copy, by_me) == winner, "{winner:?}");
    }
    for copy in [host, guest] { std::fs::remove_file(copy.file).unwrap() }
}

fn winner_if_left(copy: &Copy, by_me: bool) -> Option<usize> {
    let mut stage = copy.world.clone();
    copy.link.leave(&mut stage, by_me);
    stage.stage.winners.iter().position(|&wins| wins)
}

/// A line that stays dead: whoever is left waits for some time, and then the other one counts as gone and has lost.
#[test]
fn whoever_does_not_come_back_has_left() {
    let began = Instant::now();
    let [(host, when), (guest, died)] = over_a_line(vec![6000]);
    for (copy, mine, other) in [(&host, 0, 1), (&guest, 1, 0)] {
        assert_eq!((copy.end, copy.link.trouble()), (None, Some(Trouble::Left)));
        assert_eq!((winner_if_left(copy, false), winner_if_left(copy, true)), (Some(mine), Some(other)));
    }
    println!("after {:.1} and {:.1} s", (when - began).as_secs_f64(), (died - began).as_secs_f64());
    assert!(when - began > Duration::from_secs(10) && when - began < Duration::from_secs(25), "not at once, and not for ever");
    for copy in [host, guest] { std::fs::remove_file(copy.file).unwrap() }
}

/// The line answers, but no step comes any more: after half a minute one may stop waiting. Then whoever hung has lost, and hears of it.
#[test]
fn nobody_has_to_wait_for_ever() {
    let (files, [one, other]) = (installed(), { let (one, other) = Line::pair(); [one, other] });
    let beginning = beginning(&files, &[PERSON, PERSON, Place::Nobody, Place::Nobody], 0, 3);
    let (mut waits, mut hangs) = (Copy::new(&files, &beginning, (one, None), 0, &[0, 1]), Copy::new(&files, &beginning, (other, None), 1, &[0, 1]));
    while hangs.link.steps() < 400 { waits.go_on(None); hangs.go_on(None); }
    let began = Instant::now();
    while !waits.link.may_give_up() {
        if !waits.go_on(None) { std::thread::sleep(Duration::from_millis(5)) }
        assert_eq!(waits.link.trouble(), None);
        assert!(began.elapsed() < Duration::from_secs(40), "for ever");
    }
    assert!(waits.link.waits() && began.elapsed() > Duration::from_secs(29), "too soon");
    waits.link.give_up(&waits.world);
    std::thread::sleep(Duration::from_millis(100));
    hangs.link.listen();
    assert_eq!((waits.link.trouble(), hangs.link.trouble()), (Some(Trouble::Left), Some(Trouble::TooLate)));
    assert_eq!((winner_if_left(&waits, false), winner_if_left(&hangs, true)), (Some(0), Some(0)));
    for copy in [waits, hangs] { std::fs::remove_file(copy.file).unwrap() }
}

/// `LINK=host:127.0.0.1:0` writes its address into the file `LINK_AT`; `LINK=join:<address>`. The recordings stay where `LINK_KEEP` says.
#[test]
#[ignore = "two programs have to be started"]
fn one_of_two_programs() {
    let link = std::env::var("LINK").expect("LINK says which of the two this is");
    let (me, address) = link.strip_prefix("host:").map(|at| (0, at)).or_else(|| link.strip_prefix("join:").map(|at| (1, at))).unwrap();
    let stream = if me == 0 {
        let door = TcpListener::bind(address).unwrap();
        std::fs::write(std::env::var("LINK_AT").unwrap(), door.local_addr().unwrap().to_string()).unwrap();
        door.accept().unwrap().0
    } else {
        TcpStream::connect(address).unwrap()
    };
    let (files, began) = (installed(), Instant::now());
    let beginning = beginning(&files, &[PERSON, PERSON, Place::Nobody, Place::Nobody], number("LEVEL", 0), number("SEED", 1) as u32);
    let mut copy = Copy::new(&files, &beginning, (Line::over(stream).unwrap(), None), me, &[0, 1]);
    while copy.end.is_none() {
        if !copy.go_on(None) { std::thread::sleep(Duration::from_micros(50)) }
        // Whoever comes to the end first may leave.
        assert!(copy.end.is_some() || copy.link.trouble().is_none(), "{:?} after step {}", copy.link.trouble(), copy.link.steps());
    }
    let (steps, state) = (copy.link.steps(), note(&copy.world));
    copy.link.end();
    copy.recorder.end().unwrap();
    std::fs::copy(&copy.file, std::env::var("LINK_KEEP").unwrap()).unwrap();
    std::fs::remove_file(copy.file).unwrap();
    println!("PC {me}: {steps} steps, decided {}, {:?}, state {state:08x}; {:.0} s", copy.decided, copy.end, began.elapsed().as_secs_f64());
}
