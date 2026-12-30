//! The computer as a player. In every step of its turn it is asked which keys it presses, as a person is.
//!
//! It chooses an enemy ([`crate::computer_enemy`]), makes a list of what the pig could do and sorts it by how good each
//! seems ([`crate::computer_plan`], [`crate::computer_judge`]), and follows the first plan until it is done or cannot be done
//! ([`crate::computer_act`], [`crate::computer_special`], [`crate::computer_walk`], [`crate::computer_aim`]). Then comes the
//! next one, and after some failures the end of the turn.
//!
//! While it thinks the battle goes on: again and again it gives the battle a step from within its own. Whatever happens
//! there may take its plan away, so it asks [`Computer::is_awake`] after every rest.

use crate::paths::{Way, Ways};
use crate::pig::Pig;
use crate::stage::{keys, State};
use crate::thing::Kind;
use crate::weapons;
use crate::world::{ThingId, World};

/// What a plan is about, one bit each: together they say what may be thought of.
pub mod deeds {
    /// Fire a weapon, or throw it.
    pub const SHOOT: u32 = 1;
    /// Hit the enemy with what is in the hands.
    pub const STRIKE: u32 = 2;
    /// Run after an enemy. Never asked for by the original, and never found good.
    pub const CHASE: u32 = 4;
    pub const HEAL: u32 = 0x10;
    pub const FETCH_CRATE: u32 = 0x40;
    pub const ENTER_BUILDING: u32 = 0x80;
    pub const LEAVE_BUILDING: u32 = 0x100;
    pub const BOARD_VEHICLE: u32 = 0x200;
    pub const LEAVE_VEHICLE: u32 = 0x400;
    /// Mines, pockets, rocket packs, planes.
    pub const SPECIAL: u32 = 0x2000;
    /// Go somewhere else.
    pub const RUN: u32 = 0x1_0000;
    /// Fire anything in the direction of the enemy, because the time is nearly up or nothing else is left.
    pub const LAST_SHOT: u32 = 0x2_0000;

    /// At the beginning of a turn.
    pub const FIRST: u32 = 0x27d3;
    /// When things have changed.
    pub const AGAIN: u32 = SHOOT | STRIKE | FETCH_CRATE | SPECIAL;
}

/// Keys that only have a meaning in a battle.
pub mod moves {
    pub const FORWARD: u32 = 1;
    pub const BACK: u32 = 2;
    /// The direction the pig looks in grows, or gets smaller.
    pub const TURN_UP: u32 = 4;
    pub const TURN_DOWN: u32 = 8;
    pub const ACTION: u32 = 0x20;
    pub const AIM_DOWN: u32 = 0x400;
    pub const AIM_UP: u32 = 0x800;
    /// Pressed while there is nothing to do. What it does is not settled.
    pub const IDLE: u32 = 0x2000;
}

/// Actions that are chosen like weapons.
pub mod actions {
    pub const HIDE: i32 = 0x37;
    pub const END_TURN: i32 = 0x41;
}

/// The key that takes a weapon by its number.
pub fn choose(weapon: i32) -> u32 {
    (weapon as u32) << 24 | keys::WEAPON
}

/// One thing the pig could do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// One of [`deeds`], 0 for none.
    pub deed: u32,
    pub pig: Option<ThingId>,
    pub target: Option<ThingId>,
    /// [`Plan::NO_WEAPON`] where it needs none.
    pub weapon: i32,
    pub flags: u32,
    /// A place or a side of the target, as the flags say: see [`Plan::spot`] and [`Plan::side`].
    pub spot: u32,
    pub is_set: bool,
    /// How good it seems, -1 for a place in the list that is not taken.
    pub score: i32,
}

impl Plan {
    pub const NONE: Plan = Plan { deed: 0, pig: None, target: None, weapon: 0, flags: 0, spot: 0, is_set: false, score: -1 };
    pub const NO_WEAPON: i32 = -1;

    /// The target stands beside water or a mine, on the side that is told.
    pub const BESIDE_DANGER: u32 = 1;
    /// First to the other side of it. Nothing in the original asks for this.
    pub const DETOUR: u32 = 2;
    /// The work is done, now away from there.
    pub const RETREAT: u32 = 4;
    /// Not the target itself but a place.
    pub const AT_SPOT: u32 = 8;

    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    pub fn put_spot(&mut self, [x, z]: [i32; 2]) {
        self.spot = ((x + 0x4000) as u32) << 16 | (z + 0x4000) as u32;
        self.flags |= Plan::AT_SPOT;
    }

    pub fn spot(&self) -> [i32; 2] {
        [self.spot >> 16, self.spot].map(|v| (v & 0x7fff) as i32 - 0x4000)
    }

    /// The side across from the danger, as one of [`SIDES`].
    pub fn side(&self) -> [i32; 2] {
        SIDES[((self.spot >> 16).wrapping_sub(4) & 7) as usize]
    }
}

/// The eight directions to a neighbouring tile, along `x` and `z`.
pub const SIDES: [[i32; 2]; 8] = [[0, 1], [1, 1], [1, 0], [1, -1], [0, -1], [-1, -1], [-1, 0], [-1, 1]];

/// How far a kind of pig has got, by rank: beginners 0, legends 7.
const LEVELS: [i32; 17] = [0, 1, 2, 3, 4, 1, 2, 3, 1, 2, 3, 1, 2, 3, 5, 6, 7];

pub fn level(rank: i32) -> i32 {
    usize::try_from(rank).ok().and_then(|rank| LEVELS.get(rank)).copied().unwrap_or(0)
}

/// Whether the enemy stands in the shelter the pig sits in, or beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Closeness {
    #[default]
    Unknown,
    Away,
    TooClose,
}

/// What one computer knows and wants. Times are readings of the battle's clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Computer {
    /// A list of plans is there and one of them is being followed.
    pub has_plan: bool,
    /// The thoughts of this turn still hold. Something that happens may end that at any time.
    pub is_awake: bool,
    pub plans: [Plan; 20],
    /// The place in the list that is worked on. While the list is made, the first free one.
    pub current: Option<usize>,
    pub count: i32,
    /// The number of the plan that is followed, and a copy of the last one that failed.
    pub number: i16,
    pub failed: Plan,
    /// Lists that led to nothing, and how often it has thought anew.
    pub failures: i32,
    pub rethinks: i32,

    /// What it pressed last, and where it holds the stick: to the side in the lowest byte, forward in the next, up in the
    /// highest one.
    pub keys: u32,
    pub stick: u32,
    pub thought_at: i32,
    pub turn_since: Option<i32>,

    pub enemy: Option<ThingId>,
    /// Where the enemy was when the plans were made.
    pub enemy_place: [i16; 3],
    /// Not thought of any more in this turn: it was robbed already.
    pub spared: Option<ThingId>,
    /// All enemies, the nearest first, and which one comes next.
    pub enemies: [Option<ThingId>; Computer::MOST_ENEMIES],
    pub enemy_count: i32,
    pub next_enemy: i32,

    /// What it is walking to. Gone from the world, it becomes nothing.
    pub goal: Option<ThingId>,
    /// The goal has gone: it has to think again.
    pub goal_is_gone: bool,
    pub way: Option<Way>,
    /// The turn of the way it goes to next.
    pub way_turn: i32,
    /// How far that was in the last step.
    pub way_left: i32,
    /// Where the pig stood when the enemy was chosen.
    pub start: [i16; 3],
    /// A place to walk to that is no thing, and whether it was chosen already.
    pub place: [i16; 3],
    pub has_place: bool,
    pub has_walked: bool,
    /// Weak and on the way to its post.
    pub goes_home: bool,
    /// How far the pig gets in a step.
    pub speed: i16,
    /// Something threw the pig out of its way.
    pub was_moved: bool,
    /// The way out of the water was asked for.
    pub leaves_water: bool,
    /// Which way it turns to step aside.
    pub sidestep: u32,
    pub is_too_close: bool,
    pub closeness: Closeness,

    pub has_aimed: bool,
    pub heading: u16,
    pub rise: i16,
    /// Out of 4096.
    pub strength: u16,
    /// By how much the best shot misses.
    pub miss: i32,
    pub aimed_since: Option<i32>,
    pub is_charging: bool,
    /// How far a weapon with several parts has got: thrown, burst and so on.
    pub phase: i32,
    pub is_done: bool,
    /// The direction in the last step, and how often it was the same although the pig should have turned.
    pub last_heading: i32,
    pub stuck_for: i32,
    /// Never misses by intention: so it is when the war is fought for the second time.
    pub is_perfect: bool,
    /// How far from the target it sets off a shot; below 0, how far behind it. In squares.
    pub mistake: i32,
    /// The square of the distance of its shot to the target, and its own height, in the last step.
    pub distance: i32,
    pub height: i32,
    /// Sets off a shot that bursts more than once, and until when, in thousandths of a second.
    pub bursts: bool,
    pub bursts_until: i32,

    /// With the rocket pack: at the place to start from, has flown, and since when it is in the air.
    pub is_at_start: bool,
    pub has_flown: bool,
    pub flies_since: Option<i32>,

    /// The weapons before a crate was opened, and what was in it.
    pub weapons_before: [i32; 16],
    pub new_weapon: i32,
    pub crates_seen: i32,

    /// The last seconds have come, and it has thought of a last shot.
    pub was_hurried: bool,
    pub gives_up: bool,
    pub gives_up_since: i32,
}

impl Computer {
    pub const MOST_ENEMIES: usize = 14;
    pub const NO_PLACE: [i16; 3] = [-1; 3];

    /// Before its first turn. Where the original leaves what was in the memory, there is nothing here.
    pub fn new() -> Computer {
        Computer {
            has_plan: false,
            is_awake: false,
            plans: [Plan { score: 0, ..Plan::NONE }; 20],
            current: None,
            count: 0,
            number: 0,
            failed: Plan::NONE,
            failures: 0,
            rethinks: 0,
            keys: 0,
            stick: 0,
            thought_at: 0,
            turn_since: None,
            enemy: None,
            enemy_place: [0; 3],
            spared: None,
            enemies: [None; Computer::MOST_ENEMIES],
            enemy_count: 0,
            next_enemy: 0,
            goal: None,
            goal_is_gone: false,
            way: None,
            way_turn: 0,
            way_left: 0,
            start: [0; 3],
            place: [0; 3],
            has_place: false,
            has_walked: false,
            goes_home: false,
            speed: 0,
            was_moved: false,
            leaves_water: false,
            sidestep: 0,
            is_too_close: false,
            closeness: Closeness::Unknown,
            has_aimed: false,
            heading: 0,
            rise: 0,
            strength: 0,
            miss: 0,
            aimed_since: None,
            is_charging: false,
            phase: 0,
            is_done: false,
            last_heading: 0,
            stuck_for: 0,
            is_perfect: false,
            mistake: 0,
            distance: 0,
            height: 0,
            bursts: false,
            bursts_until: 0,
            is_at_start: false,
            has_flown: false,
            flies_since: None,
            weapons_before: [0; 16],
            new_weapon: 0,
            crates_seen: 0,
            was_hurried: false,
            gives_up: false,
            gives_up_since: 0,
        }
    }
}

impl Default for Computer {
    fn default() -> Self {
        Computer::new()
    }
}

/// What all computers of a battle have in common.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Computers {
    /// They find ways and walk. In the shipped game they never do, by a fault.
    pub walk: bool,
    /// The battle takes a step while one of them thinks. Meanwhile none of them does anything.
    pub is_resting: bool,
    /// The enemy the list of enemies was gone through for.
    pub passed_over: Option<ThingId>,
    /// Steps in which a pig did not get any nearer to where it goes.
    pub stalls: i32,
    pub ways: Ways,
}

/// The keys of a step, and the stick if it was moved at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Press {
    pub keys: u32,
    pub stick: Option<u32>,
}

/// What following a plan led to in this step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Keys(u32),
    /// It is where it wanted to be.
    Arrived,
    /// The next plan, please.
    Impossible,
}

impl Answer {
    pub const NOTHING: Answer = Answer::Keys(0);

    fn keys(self) -> u32 {
        match self {
            Answer::Keys(keys) => keys,
            Answer::Arrived | Answer::Impossible => 0,
        }
    }
}

/// A shot to be tried out: the kind of ammunition, from where and to where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trial {
    pub ammunition: usize,
    pub from: [i16; 3],
    pub to: [i16; 3],
}

/// The best way to fire it, whether that hits, and where it comes down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Solution {
    pub hits: bool,
    pub heading: i16,
    pub rise: i16,
    pub strength: u16,
    pub lands: [i16; 3],
}

/// What the computer needs from parts that are not its own.
pub trait Outside {
    /// Whether so much time has gone by since the last step that the battle needs one. A game that can be repeated says no.
    fn is_due(&mut self, world: &mut World) -> bool;
    /// Gives the battle a step from within the computer's thoughts.
    fn step(&mut self, world: &mut World);
    /// A tile more is tried in the search for a way: the battle's clock may go on.
    fn time_passes(&mut self, world: &mut World);
    /// A clock in thousandths of a second.
    fn milliseconds(&mut self, world: &World) -> i32;
    /// Fires shots nobody sees until one hits.
    fn try_shot(&mut self, world: &mut World, trial: Trial) -> Solution;
    /// The pig looks for the nearest ground to stand on, and dies if there is none.
    fn leave_water(&mut self, world: &mut World, pig: ThingId);
    /// Where the gun of a vehicle or building is, and its rise and heading.
    fn gun_place(&mut self, world: &World, shell: ThingId) -> Option<[i16; 3]>;
    fn gun_direction(&mut self, world: &World, shell: ThingId) -> [i32; 2];
    /// The place on the ground the view from above looks at, and moving it along `x` and `z`.
    fn viewed_place(&mut self, world: &World) -> [i16; 3];
    fn move_view(&mut self, world: &mut World, by: [i16; 2]);
}

/// A computer at work.
pub struct Thinker<'a> {
    pub world: &'a mut World,
    /// Which of the players it is.
    pub seat: usize,
    pub outside: &'a mut dyn Outside,
}

/// The keys the computer on a seat presses in this step.
pub fn press(world: &mut World, seat: usize, outside: &mut dyn Outside) -> Press {
    Thinker { world, seat, outside }.press()
}

/// Its thoughts are worth nothing any more. `is_new_turn`: it waits a moment before it begins again.
pub fn forget(world: &mut World, seat: usize, is_new_turn: bool) {
    restart_way(world, seat);
    let me = computer_mut(world, seat);
    me.current = None;
    (me.has_plan, me.is_awake, me.is_done, me.gives_up) = (false, false, false, false);
    if is_new_turn {
        me.turn_since = None;
    }
}

/// The next way begins where the pig is now.
fn restart_way(world: &mut World, seat: usize) {
    let mut way = computer_mut(world, seat).way.take();
    if let (Some(way), Some(pig)) = (&mut way, world.stage.players[seat].pig) {
        way.is_found = false;
        let from = crate::paths::start(world, pig);
        way.start_from(world, from);
    }
    let me = computer_mut(world, seat);
    (me.way, me.way_turn) = (way, 0);
}

pub fn computer(world: &World, seat: usize) -> &Computer {
    world.stage.players[seat].computer.as_deref().expect("a seat of a person")
}

pub fn computer_mut(world: &mut World, seat: usize) -> &mut Computer {
    world.stage.players[seat].computer.as_deref_mut().expect("a seat of a person")
}

#[track_caller]
pub fn pig(world: &World, id: ThingId) -> &Pig {
    match &world.thing(id).kind {
        Kind::Pig(pig) => pig,
        other => panic!("not a pig: {other:?}"),
    }
}

/// The member of a list that comes after another one, also when the list has changed meanwhile.
pub fn after(list: &[ThingId], id: ThingId) -> Option<ThingId> {
    let at = list.iter().position(|&other| other == id)?;
    list.get(at + 1).copied()
}

impl Thinker<'_> {
    pub fn me(&self) -> &Computer {
        computer(self.world, self.seat)
    }

    pub fn me_mut(&mut self) -> &mut Computer {
        computer_mut(self.world, self.seat)
    }

    /// The pig whose turn it is.
    pub fn own_pig(&self) -> ThingId {
        self.world.stage.players[self.seat].pig.expect("a turn without a pig")
    }

    #[track_caller]
    pub fn pig(&self, id: ThingId) -> &Pig {
        pig(self.world, id)
    }

    pub fn place(&self, id: ThingId) -> [i16; 3] {
        self.world.thing(id).place()
    }

    /// Where a thing is along `x` and `z`.
    pub fn spot_of(&self, id: ThingId) -> [i32; 2] {
        let [x, _, z] = self.place(id);
        [x, z].map(i32::from)
    }

    pub fn enemy(&self) -> Option<ThingId> {
        self.me().enemy.filter(|&enemy| self.world.exists(enemy))
    }

    /// The plan that is followed. A plan writes into itself how far it has got.
    pub fn plan(&self, at: usize) -> Plan {
        self.me().plans[at]
    }

    pub fn plan_mut(&mut self, at: usize) -> &mut Plan {
        &mut self.me_mut().plans[at]
    }

    pub fn clock(&self) -> i32 {
        self.world.battle.clock
    }

    /// Whether so many hundredths of a second have gone by.
    pub fn has_passed(&self, since: i32, time: u32) -> bool {
        self.clock().wrapping_sub(since) as u32 >= time
    }

    pub fn is_aboard(&self, id: ThingId) -> bool {
        Pig::ABOARD.contains(&self.pig(id).state)
    }

    /// One of the others that is still worth a thought.
    pub fn is_enemy(&self, id: ThingId) -> bool {
        let pig = self.pig(id);
        pig.state != Pig::GONE && !self.is_mine(id) && pig.state != Pig::DEAD && !pig.is_disguised && Some(id) != self.me().spared
    }

    /// One of its own that can be helped.
    pub fn is_friend(&self, id: ThingId) -> bool {
        self.pig(id).state != Pig::GONE && self.is_mine(id) && id != self.own_pig() && !self.is_aboard(id)
    }

    pub fn is_mine(&self, id: ThingId) -> bool {
        self.pig(id).owner == Some(self.seat)
    }

    /// Its picture shows it swimming or drowning.
    pub fn swims(&self, id: ThingId) -> bool {
        matches!(self.pig(id).stance.legs.movement, Some(5 | 6 | 0x4a))
    }

    /// Whether the weapon in its hands can be used at once.
    pub fn is_ready(&mut self) -> bool {
        let pig = self.own_pig();
        crate::pig::can_move_aim(self.world, pig)
    }

    /// Lets the battle go on for a step, at once or only when it is time. Whether the thoughts still hold.
    pub fn rest(&mut self, at_once: bool) -> bool {
        if at_once || self.outside.is_due(self.world) {
            let outside = &mut *self.outside;
            crate::battle_step::interrupt(self.world, |world| outside.step(world));
            // The original goes on thinking about an enemy that is gone, on the memory it leaves.
            if self.enemy().is_none() && self.me().enemy.is_some() {
                self.me_mut().is_awake = false;
            }
        }
        self.me().is_awake
    }

    fn press(&mut self) -> Press {
        /// Hundredths of a second before it does the first thing in its turn.
        const THINKS_FOR: u32 = 150;
        let keys = |keys| Press { keys, stick: None };
        if !self.may_act() {
            return Press::default();
        }
        if self.me().gives_up {
            return keys(self.give_up(false).keys());
        }
        let Some(since) = self.me().turn_since else {
            self.me_mut().turn_since = Some(self.clock());
            return Press::default();
        };
        if !self.has_passed(since, THINKS_FOR) {
            return Press::default();
        }
        let state = self.world.stage.state;
        if !self.me().has_plan {
            if self.me().keys & !0x1f != 0 {
                self.me_mut().keys = 0;
                return Press::default();
            }
            return keys(match state {
                State::SelectPig | State::Normal => self.think().keys(),
                _ => moves::IDLE,
            });
        }
        match state {
            State::SelectPig => keys(moves::ACTION),
            State::Normal | State::RunAway | State::Settles | State::Waits => self.go_on(),
            // Presses and releases it to get ahead.
            _ => {
                let me = self.me_mut();
                me.keys = if me.keys == moves::ACTION { 0 } else { moves::ACTION };
                keys(me.keys)
            }
        }
    }

    fn may_act(&self) -> bool {
        let is_turn = self.world.stage.at_play == self.seat && !matches!(self.world.stage.state, State::Paused | State::Over);
        !self.world.computers.is_resting && is_turn && !self.me().is_done && matches!(self.pig(self.own_pig()).state, 0 | 3 | 4 | Pig::FALLS)
    }

    /// Follows its plan for a step.
    fn go_on(&mut self) -> Press {
        if self.has_to_hurry() {
            self.replan(self.own_pig(), deeds::LAST_SHOT);
            self.me_mut().was_hurried = true;
            return Press::default();
        }
        let keys = match self.follow() {
            Answer::Impossible => return Press { keys: self.try_next(), stick: None },
            Answer::Keys(keys) => keys,
            Answer::Arrived => 0,
        };
        let stick = Some(std::mem::take(&mut self.me_mut().stick));
        if keys == 0 {
            return Press { keys: 0, stick };
        }
        let pig = self.own_pig();
        let me = self.me_mut();
        // The key that sets off a shot has to be let go before it counts again.
        let is_held = me.keys == keys && keys == moves::ACTION && !me.is_charging && me.phase == 0;
        me.keys = if is_held { 0 } else { keys };
        let deed = me.current.map_or(0, |at| me.plans[at].deed);
        if keys == moves::ACTION && deed != deeds::LAST_SHOT {
            crate::pig::pig_mut(self.world, pig).tries = 0;
        }
        if keys == choose(actions::END_TURN) {
            let keys = self.give_up(false).keys();
            self.me_mut().keys = keys;
            self.note_try(false);
        }
        Press { keys: self.me().keys, stick }
    }

    fn has_to_hurry(&self) -> bool {
        const LAST: i32 = 500;
        const LAST_ABOARD: i32 = 800;
        let stage = &self.world.stage;
        let pig = self.own_pig();
        let last = if self.pig(pig).inside.is_some() { LAST_ABOARD } else { LAST };
        let me = self.me();
        stage.turn_length - stage.turn_time <= last && !me.was_hurried && me.phase == 0 && stage.weapon == 0 && !self.swims(pig)
    }

    /// The pig remembers over its turns which enemy it could do nothing about, and how often.
    pub fn note_try(&mut self, is_first: bool) {
        let (pig, enemy) = (self.own_pig(), self.me().enemy);
        let pig = crate::pig::pig_mut(self.world, pig);
        pig.tries = if is_first { 1 } else { pig.tries + 1 };
        pig.tried = enemy;
    }

    /// The plan has failed: takes the next one. After the last it moves away and thinks again, once.
    fn try_next(&mut self) -> u32 {
        let me = self.me_mut();
        if let Some(at) = me.current {
            me.failed = me.plans[at];
        }
        me.number += 1;
        let next = usize::try_from(me.number).ok().filter(|_| i32::from(me.number) < me.count);
        if let Some(next) = next.filter(|&next| me.plans[next].score >= 0) {
            me.current = Some(next);
            return 0;
        }
        me.failures += 1;
        let pig = self.own_pig();
        if self.me().failures >= 2 {
            self.note_try(false);
        } else if self.pig(pig).state != Pig::ABOARD[1] {
            self.replan(pig, deeds::RUN);
            return 0;
        }
        self.give_up(false).keys()
    }

    /// The first thoughts of a turn.
    pub fn think(&mut self) -> Answer {
        if self.world.computers.is_resting {
            return Answer::Keys(self.me().keys);
        }
        if !self.me().is_awake {
            self.begin(None);
        }
        if self.me().has_plan {
            let answer = self.follow();
            self.me_mut().keys = answer.keys();
            if answer != Answer::NOTHING {
                return answer;
            }
            return self.end_thoughts(false);
        }
        if self.choose_plans(self.own_pig(), deeds::FIRST) {
            self.me_mut().has_plan = true;
            return Answer::NOTHING;
        }
        if !self.me().is_awake {
            return Answer::NOTHING;
        }
        if self.enemy().is_some_and(|enemy| self.is_friend(enemy)) {
            self.find_enemy(self.own_pig(), true);
            return Answer::NOTHING;
        }
        self.end_thoughts(true)
    }

    fn end_thoughts(&mut self, at_once: bool) -> Answer {
        let me = self.me_mut();
        me.keys = choose(actions::END_TURN);
        me.is_awake = false;
        self.give_up(at_once)
    }

    /// Makes the list of plans, the best first. Whether there is one.
    pub fn choose_plans(&mut self, pig: ThingId, deeds: u32) -> bool {
        let count = self.collect(pig, deeds);
        let me = self.me_mut();
        me.closeness = Closeness::Unknown;
        if count == 0 || !me.is_awake || me.enemy.is_none() {
            return false;
        }
        let count = usize::from(count.unsigned_abs()).min(me.plans.len());
        crate::sorting::sort(&mut me.plans[..count], |a, b| b.score.wrapping_sub(a.score));
        (me.number, me.current) = (0, Some(0));
        // Only the lower half of the number is looked at.
        me.plans[0].score as i16 != 0
    }

    /// Clears the table for new thoughts. With an enemy it goes on with what it knew.
    pub fn begin(&mut self, enemy: Option<ThingId>) {
        let sidestep = if self.world.random.draw() & 1 == 0 { moves::TURN_UP } else { moves::TURN_DOWN };
        let me = self.me_mut();
        if enemy.is_none() {
            me.way = None;
        }
        for plan in &mut me.plans {
            (plan.score, plan.is_set) = (-1, false);
        }
        (me.current, me.count, me.number, me.stick) = (Some(0), 0, 0, 0);
        (me.flies_since, me.aimed_since) = (None, None);
        (me.has_aimed, me.is_charging, me.is_done, me.has_place) = (false, false, false, false);
        (me.phase, me.miss, me.distance, me.height, me.mistake) = (0, 0, i32::MAX, 0, 1);
        (me.bursts, me.bursts_until) = (false, 0);
        (me.was_hurried, me.gives_up, me.is_too_close, me.was_moved) = (false, false, false, false);
        (me.last_heading, me.stuck_for, me.closeness) = (0xffff, 0, Closeness::Unknown);
        (me.sidestep, me.enemy) = (sidestep, enemy);
        let pig = self.own_pig();
        match enemy {
            None => {
                self.list_enemies();
                let start = self.place(pig);
                let me = self.me_mut();
                (me.start, me.goal, me.spared) = (start, None, None);
                (me.has_walked, me.goal_is_gone, me.goes_home) = (false, false, false);
                (me.is_at_start, me.has_flown) = (false, false);
                (me.new_weapon, me.crates_seen, me.failures, me.rethinks) = (0, 0, 0, 0);
                self.world.computers.passed_over = None;
            }
            // Far from where the enemy was chosen it looks for another. It looks from where the enemy is, not from its own
            // place, which can only be a mistake.
            Some(enemy) if crate::angles::distance(self.place(pig), self.me().start) > 0x13ff => {
                self.find_enemy(enemy, false);
                let start = self.place(pig);
                crate::pig::pig_mut(self.world, pig).tries = 1;
                let me = self.me_mut();
                (me.start, me.rethinks) = (start, 0);
            }
            Some(_) => {}
        }
        let speed = (self.walking_speed(pig) as i16).max(1);
        let me = self.me_mut();
        (me.speed, me.is_awake, me.leaves_water) = (speed, true, false);
    }

    /// Throws the plans away and makes others.
    pub fn replan(&mut self, pig: ThingId, deeds: u32) -> Answer {
        self.me_mut().rethinks += 1;
        forget(self.world, self.seat, false);
        self.begin(self.enemy());
        if self.choose_plans(pig, deeds) {
            self.me_mut().has_plan = true;
            return Answer::NOTHING;
        }
        if self.enemy().is_some_and(|enemy| self.is_friend(enemy)) {
            self.me_mut().rethinks -= 1;
            self.find_enemy(pig, true);
            return Answer::NOTHING;
        }
        self.give_up(true)
    }

    /// Nothing worked. Tries the other enemies one after another, then to get out, then a last shot. `at_once`: ends the turn
    /// without all that.
    pub fn give_up(&mut self, at_once: bool) -> Answer {
        /// The hand is given time to put away what it held.
        const WAITS_FOR: u32 = 101;
        let own = self.own_pig();
        let is_inside = self.pig(own).inside.is_some();
        if !self.me().gives_up && !at_once {
            if self.world.computers.passed_over.is_none() {
                self.world.computers.passed_over = self.me().enemy;
                self.me_mut().next_enemy = 0;
            }
            let next = self.take_next_enemy();
            self.me_mut().enemy = next;
            if next.is_some() {
                return self.replan(own, deeds::AGAIN);
            }
            if is_inside && self.can_throw(own) {
                self.me_mut().next_enemy = 0;
                let is_building = self.pig(own).state == Pig::ABOARD[1];
                return self.replan(own, if is_building { deeds::LEAVE_BUILDING } else { deeds::LEAVE_VEHICLE });
            }
            if self.me().failed.deed != deeds::LAST_SHOT {
                let me = self.me_mut();
                me.enemy = me.enemies[0];
                return self.replan(own, deeds::LAST_SHOT);
            }
        }
        self.me_mut().gives_up = true;
        let hides = matches!(self.pig(own).rank, 8..=10) && !is_inside;
        let action = if hides { actions::HIDE } else { actions::END_TURN };
        if self.world.stage.weapon != action {
            self.me_mut().gives_up_since = self.clock();
            return Answer::Keys(choose(action));
        }
        if self.has_passed(self.me().gives_up_since, WAITS_FOR) && self.is_ready() && self.me().keys != moves::ACTION {
            self.me_mut().is_done = true;
            return Answer::Keys(moves::ACTION);
        }
        Answer::NOTHING
    }

    /// Something that can be thrown or fired over a wall.
    pub fn can_throw(&self, pig: ThingId) -> bool {
        self.pig(pig).load.0.iter().any(|item| matches!(item.weapon, 0x13..=0x22) && item.count != 0)
    }

    /// Goes on with the current plan. If the enemy has moved it thinks again.
    pub fn follow(&mut self) -> Answer {
        let own = self.own_pig();
        let Some(at) = self.me().current else { return Answer::NOTHING };
        self.plan_mut(at).pig = Some(own);
        let plan = self.plan(at);
        if let Some(enemy) = self.enemy().filter(|_| !self.me().is_charging && self.me().phase == 0) {
            let place = self.place(enemy);
            if place != self.me().enemy_place {
                self.me_mut().enemy_place = place;
                return self.replan(own, plan.deed);
            }
        }
        // A crate may be gone because the pig has taken it. With other things that are gone the original goes on, on the memory
        // they leave.
        let may_be_gone = self.me().goal_is_gone && matches!(plan.deed, deeds::FETCH_CRATE | deeds::SPECIAL);
        let target = plan.target.filter(|&target| may_be_gone || self.world.exists(target));
        let Some(target) = target else { return Answer::Impossible };
        match plan.deed {
            deeds::SHOOT => self.shoot(at, target),
            deeds::STRIKE => self.strike(at, target),
            deeds::CHASE => self.chase(at, target),
            deeds::HEAL => self.heal(at, target),
            deeds::FETCH_CRATE => self.fetch_crate(at, target),
            deeds::ENTER_BUILDING => self.enter_building(at, target),
            deeds::LEAVE_BUILDING => self.leave_building(at, target),
            deeds::BOARD_VEHICLE => self.board_vehicle(at, target),
            deeds::LEAVE_VEHICLE => self.leave_vehicle(at, target),
            deeds::SPECIAL => self.act_specially(at, target),
            deeds::RUN => self.run(at),
            deeds::LAST_SHOT => self.shoot_last(at, target),
            _ => Answer::NOTHING,
        }
    }

    pub fn restart_way(&mut self) {
        restart_way(self.world, self.seat);
    }

    /// How far a pig gets in a step, less when it is hurt.
    pub fn walking_speed(&self, id: ThingId) -> i32 {
        let speed = self.pig(id).speed * 4;
        match self.world.thing(id).health {
            _ if speed <= 0 => speed,
            ..=0x500 => speed / 3,
            0x501..=0xc80 => speed * 2 / 3,
            _ => speed,
        }
    }

    /// The key that takes the weapon of a plan, if the pig has another one in its hands.
    pub fn change_weapon(&self, weapon: i32) -> Option<Answer> {
        (self.world.stage.weapon != weapon).then(|| Answer::Keys(choose(weapon)))
    }
}

/// Weapons that go up in a bow. How strong the throw is counts for them.
pub fn is_lobbed(weapon: i32) -> bool {
    weapon != weapons::RUN_OVER && weapons::hold(weapon).has_scope || matches!(weapon, 0x1c | 0x31)
}
