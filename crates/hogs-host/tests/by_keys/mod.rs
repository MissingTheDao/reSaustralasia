//! Plays the person's side of a battle without a person. The game's own computer player thinks on a copy of the battle, and only the keys it would press for
//! that side go into the battle, as if somebody held them. It is a weak player, so each turn is tried out in several ways on copies, up to the person's next
//! turn, and the best one is taken. The enemy is the shipped one, and nobody's health or weapons are touched.

use std::sync::atomic::{AtomicUsize, Ordering};

use hogs_sim::angles::{distance, heading_and_rise};
use hogs_sim::computer::Computer;
use hogs_sim::game::Shell;
use hogs_sim::stage::{keys, Outcome, State};
use hogs_sim::thing::Kind;
use hogs_sim::world::World;

/// How the battle goes on by one step while the person's side holds something.
pub type Step<'a> = &'a (dyn Fn(&mut World, Held) -> Outcome + Sync);

/// What the person's side holds.
#[derive(Default, Clone, Copy)]
pub struct Held(pub u32, pub u32);

impl Shell for Held {
    fn keys(&mut self, _: usize, _: bool) -> (u32, u32) {
        (self.0, self.1)
    }
    fn alarm(&mut self, _: i32, _: i32) -> i32 {
        -1
    }
}

pub const PERSON: usize = 0;

/// What the computer would press in the person's place, and what it remembers of its thoughts.
fn advice(go: Step, world: &World, memory: &mut Computer, walks: bool) -> Held {
    let mut ghost = world.clone();
    ghost.computers.walk = walks;
    let seat = &mut ghost.stage.players[PERSON];
    (seat.by_computer, seat.computer) = (true, Some(Box::new(std::mem::take(memory))));
    ghost.battle.player.by_computer |= ghost.stage.at_play == PERSON;
    for id in ghost.order.clone() {
        if let Kind::Pig(pig) = &mut ghost.thing_mut(id).kind {
            pig.by_computer |= pig.owner == Some(PERSON);
        }
    }
    let is_mine = ghost.stage.at_play == PERSON;
    go(&mut ghost, Held::default());
    *memory = *ghost.stage.players[PERSON].computer.take().expect("it was put there");
    if is_mine { Held(ghost.stage.keys.now, ghost.stage.stick) } else { Held::default() }
}

/// A way to play a turn: so many steps with the search for ways, and then a new thought without it.
#[derive(Debug, Clone, Copy)]
pub struct Way {
    walks_for: u32,
    is_perfect: bool,
    waits: u32,
    /// Instead of that search: straight on to the nearest enemy, or so far to the side of it.
    beside: Option<i32>,
}

/// Straight on, and a jump where it does not go on.
fn march(world: &World, beside: i32, stood: &mut (u32, [i16; 3])) -> Held {
    const ROUND: i32 = 0x1000;
    let Some(pig) = world.stage.players[PERSON].pig else { return Held::default() };
    let from = world.thing(pig).place();
    let far = |to: [i16; 3]| distance([from[0], 0, from[2]], [to[0], 0, to[2]]);
    let enemies = world.order.iter().filter(|&&id| matches!(&world.thing(id).kind, Kind::Pig(pig) if pig.owner.is_some_and(|owner| owner != PERSON)) && world.thing(id).health > 0);
    let Some(to) = enemies.map(|&id| world.thing(id).place()).min_by_key(|&to| far(to)) else { return Held::default() };
    let heading = heading_and_rise([from[0], 0, from[2]], [to[0], 0, to[2]])[0] + beside;
    let off = (world.thing(pig).angles()[1] - heading + ROUND / 2).rem_euclid(ROUND) - ROUND / 2;
    *stood = if distance(stood.1, from) < 4 { (stood.0 + 1, stood.1) } else { (0, from) };
    if off.abs() > 0x80 {
        return Held(0, if off < 0 { 0x80 } else { 0x7f });
    }
    Held(if stood.0 > 10 { keys::JUMP } else { 0 }, 0x8100 | off as u32 & 0xff)
}

/// How a turn went that was tried out.
pub struct Tried {
    pub way: Way,
    pub keys: Vec<Held>,
    pub score: f64,
    pub end: Option<State>,
}

/// Health of a side, its living pigs, and how far its next enemy is.
pub fn strength(world: &World, side: usize) -> (f64, f64) {
    let pigs = world.order.iter().filter_map(|&id| match &world.thing(id).kind {
        Kind::Pig(pig) if pig.owner == Some(side) && world.thing(id).health > 0 => Some(f64::from(world.thing(id).health) / 128.0),
        _ => None,
    });
    pigs.fold((0.0, 0.0), |(health, count), its| (health + its, count + 1.0))
}

fn nearest(world: &World) -> f64 {
    let places = |mine: bool| -> Vec<[i16; 3]> {
        world.order.iter().filter(|&&id| matches!(&world.thing(id).kind, Kind::Pig(pig) if pig.owner.is_some() && (pig.owner == Some(PERSON)) == mine && world.thing(id).health > 0)).map(|&id| world.thing(id).place()).collect()
    };
    let (mine, theirs) = (places(true), places(false));
    let far = |a: &[i16; 3], b: &[i16; 3]| (f64::from(a[0]) - f64::from(b[0])).hypot(f64::from(a[2]) - f64::from(b[2]));
    let sum: f64 = mine.iter().map(|a| theirs.iter().map(|b| far(a, b)).fold(1e5, f64::min)).sum();
    sum / mine.len().max(1) as f64
}

/// Plays from the beginning of a turn to the beginning of the person's next one.
fn try_out(go: Step, from: &World, way: Way) -> Tried {
    const LONGEST: u32 = 12_000;
    let mut world = from.clone();
    let turn = world.battle.turn;
    let new = || Computer { is_perfect: way.is_perfect, ..Computer::default() };
    let (mut memory, mut keys, mut end) = (new(), Vec::new(), None);
    let (mut in_turn, mut stood) = (0, (0, [0; 3]));
    while keys.len() < LONGEST as usize {
        let is_mine = world.stage.at_play == PERSON;
        if world.battle.turn != turn && is_mine {
            break;
        }
        let mut held = Held::default();
        if is_mine && world.stage.state == State::Normal {
            in_turn += 1;
        }
        if is_mine && in_turn >= way.waits {
            if in_turn == way.waits + way.walks_for {
                memory = new();
            }
            let walks = in_turn < way.waits + way.walks_for;
            held = match way.beside {
                Some(beside) if walks => march(&world, beside, &mut stood),
                _ => advice(go, &world, &mut memory, walks),
            };
        }
        // What a person answers by hand and the computer does not: go on.
        let asks = matches!(world.stage.state, State::Opening | State::GetReady | State::NextPlayer | State::Left | State::Decided);
        if asks && keys.len() % 12 < 6 {
            held.0 |= keys::ACTION;
        }
        keys.push(held);
        if let Outcome::Ends(state) = go(&mut world, held) {
            end = Some(state);
            break;
        }
    }
    let gain = |side: usize| {
        let ((health, pigs), (left, alive)) = (strength(from, side), strength(&world, side));
        (health - left) + 40.0 * (pigs - alive)
    };
    let mut score = gain(1) - gain(0) - (nearest(&world) - nearest(from)) / 500.0;
    if end.is_some() {
        score += if world.stage.winners[PERSON] { 1000.0 } else { -1000.0 };
    }
    Tried { way, keys, score, end }
}

fn ways() -> Vec<Way> {
    let mut ways = Vec::new();
    for walks_for in [0, 400, 1300] {
        ways.extend([(true, 0), (false, 0), (true, 7)].map(|(is_perfect, waits)| Way { walks_for, is_perfect, waits, beside: None }));
    }
    for beside in [0, 0x155, -0x155, 0x2ab, -0x2ab, 0x400, -0x400] {
        ways.extend([200, 600, 1100, 1700].map(|walks_for| Way { walks_for, is_perfect: true, waits: 0, beside: Some(beside) }));
    }
    ways
}

/// The best of all ways from here to the person's next turn.
pub fn best_turn(go: Step, from: &World, threads: usize) -> Tried {
    let (ways, next) = (ways(), AtomicUsize::new(0));
    let tried = std::thread::scope(|scope| {
        let work = || std::iter::from_fn(|| ways.get(next.fetch_add(1, Ordering::Relaxed))).map(|&way| try_out(go, from, way)).collect::<Vec<_>>();
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect::<Vec<_>>()
    });
    // Of equal ones always the same, whichever thread was faster.
    tried.into_iter().max_by(|a, b| a.score.total_cmp(&b.score).then_with(|| format!("{:?}", b.way).cmp(&format!("{:?}", a.way)))).expect("there are ways")
}
