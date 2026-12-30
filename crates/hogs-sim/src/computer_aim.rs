//! How the computer aims: it tries shots out until one hits, spoils the result a little so that it does not always hit, and
//! turns the pig until it can fire.

use crate::angles::distance;
use crate::computer::{deeds, is_lobbed, level, moves, Answer, Plan, Thinker, Trial};
use crate::computer_walk::turn_key;
use crate::pig::Pig;
use crate::stage::State;
use crate::thing::Kind;
use crate::world::ThingId;

/// The kind of ammunition a weapon fires. Weapons that fire nothing have that of the grenade.
pub fn ammunition_of(weapon: i32) -> usize {
    match weapon {
        6..=8 => weapon as usize + 6,
        9 | 10 => weapon as usize + 7,
        0xb => 0xf,
        0xc | 0xd => weapon as usize + 6,
        0xe => 0x17,
        0xf => 0x2e,
        0x10 => 0x22,
        0x11 => 0x24,
        0x12 => 0x36,
        0x14 => 0x19,
        0x15 => 0x1d,
        0x16 => 0x1f,
        0x17 | 0x1a => 0x1c,
        0x18 => 0x1a,
        0x19 => 0x1b,
        0x1b => 0x20,
        0x1c => 0x2a,
        0x1d => 0xa,
        0x1e => 0x1e,
        0x1f => 0,
        0x20 => 1,
        0x21 => 0x25,
        0x22 => 0x23,
        0x23 | 0x24 => weapon as usize + 3,
        0x25 => 0x35,
        0x26 => 0x34,
        0x27 => 6,
        0x28 => 7,
        0x29 => 4,
        0x2a => 5,
        0x2b => 9,
        0x2c | 0x38 => 8,
        0x2d | 0x2e => weapon as usize - 1,
        0x2f | 0x30 => weapon as usize + 1,
        0x31 => 0x33,
        0x32 => 0x2f,
        0x3a => 2,
        0x3b => 3,
        _ => 0x18,
    }
}

/// The damage a weapon does, in 128ths.
pub fn damage_of(weapon: i32) -> i32 {
    crate::ammunition::damage(ammunition_of(weapon))
}

/// What aiming led to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    /// This cannot be asked for now. It counts as a shot that misses.
    NotNow,
    /// By how much the best shot misses, 0 if it hits.
    Misses(i32),
}

/// Weapons with their own rules here.
const PISTOL_GRENADE: i32 = 0x14;
const TROTTER: i32 = 0x1c;
const ROCKET_PACK: i32 = 0x32;

/// Half of the way up: more a gun of a building does not reach.
const HALF_UP: i16 = 0x200;

/// Difference of two angles after a quarter turn, so that both lie on the same side of 0.
fn above(a: i32, b: i32) -> i32 {
    (a + 0x400 & 0xfff) - (b + 0x400 & 0xfff)
}

impl Thinker<'_> {
    /// Looks for the shot that hits and keeps it, not quite exactly.
    pub fn aim(&mut self, at: usize, from: [i16; 3], to: [i16; 3]) -> Aim {
        /// Shots that can be tried out.
        const KINDS: usize = 0x37;
        if self.world.computers.is_resting {
            return Aim::Misses(0);
        }
        if self.world.stage.state != State::Normal {
            return Aim::NotNow;
        }
        let plan = self.plan(at);
        let ammunition = ammunition_of(plan.weapon);
        if ammunition >= KINDS {
            return Aim::Misses(1);
        }
        let solution = self.outside.try_shot(self.world, Trial { ammunition, from, to });
        let me = self.me_mut();
        (me.heading, me.rise, me.strength) = (solution.heading as u16 & 0xfff, solution.rise, solution.strength);
        let has_no_gun = plan.pig.is_some_and(|pig| self.sits_without_a_gun(pig));
        if solution.hits && !has_no_gun {
            self.spoil(plan, from, to);
            return Aim::Misses(0);
        }
        // There is no gun to hit with, wherever the shot would have come from.
        let miss = distance(to, solution.lands).max(has_no_gun.into());
        self.me_mut().miss = miss;
        if plan.deed == deeds::LAST_SHOT {
            self.spoil(plan, from, to);
        }
        Aim::Misses(miss)
    }

    /// Adds mistakes to a good shot: larger ones for low ranks and long ways, smaller ones in later missions.
    pub fn spoil(&mut self, plan: Plan, from: [i16; 3], to: [i16; 3]) {
        if self.me().is_perfect || plan.weapon == ROCKET_PACK {
            return;
        }
        let Some(pig) = plan.pig else { return };
        let skill = if self.world.battle.sides > 1 { 2 } else { level(self.pig(pig).rank) };
        let spread = 8 - skill;
        if is_lobbed(plan.weapon) {
            self.spoil_throw(plan.weapon, pig, skill, spread + distance(from, to) / 0xc00 - (self.world.battle.mission >> 2));
        } else {
            self.spoil_line(pig, spread);
        }
    }

    fn spoil_throw(&mut self, weapon: i32, pig: ThingId, skill: i32, spread: i32) {
        /// The mission in which the enemy's last pig is stronger than the others: it sets off its shots far away.
        const LAST_STAND: i32 = 25;
        const STRONG: i32 = 100;
        let mut spread = spread.max(2);
        if weapon == TROTTER {
            spread += 5;
        }
        let is_in_building = self.pig(pig).state == Pig::ABOARD[1];
        let is_last_stand = self.world.battle.mission == LAST_STAND && self.world.stage.players[self.seat].health >> 7 == STRONG;
        let random = &mut self.world.random;
        // A mistake of that many steps, larger or smaller by chance.
        let mut mistake = |steps: i32| {
            let by = random.below(spread) * steps + spread;
            (if random.draw() & 1 == 0 { by } else { -by }) as i16
        };
        let (strength, rise, heading) = (mistake(0x40), mistake(2), mistake(3));
        let most = ((spread + 4 + (4 - skill) * 2) * 0x40).max(1);
        let mut early = random.below(most);
        if is_last_stand {
            early += 0x800;
        }
        early *= early;
        if random.draw() & 1 != 0 {
            early = -early;
        }
        let me = self.me_mut();
        me.strength = me.strength.wrapping_add_signed(strength).min(0xfff);
        me.rise = me.rise.wrapping_add(rise) & 0xfff;
        me.heading = me.heading.wrapping_add_signed(heading) & 0xfff;
        if is_in_building {
            me.rise = me.rise.min(HALF_UP);
        } else if weapon == TROTTER {
            me.rise = me.rise.max(HALF_UP);
        }
        me.mistake = early;
    }

    /// A shot in a straight line: every third one is good, every second one of a scout.
    fn spoil_line(&mut self, pig: ThingId, spread: i32) {
        const SCOUT: i32 = 8;
        let is_scout = self.pig(pig).rank == SCOUT;
        let is_in_building = self.pig(pig).state == Pig::ABOARD[1];
        let random = &mut self.world.random;
        if random.below(if is_scout { 2 } else { 3 }) == 0 {
            return;
        }
        let mut mistake = || (if random.draw() & 1 == 0 { -(spread / 2) } else { spread / 2 }) as i16;
        let (rise, heading) = (mistake(), mistake());
        let me = self.me_mut();
        me.rise = me.rise.wrapping_add(rise);
        me.heading = me.heading.wrapping_add_signed(heading) & 0xfff;
        if is_in_building {
            me.rise = me.rise.min(HALF_UP);
        }
    }

    /// Where the pig or its gun aims now, up or down.
    pub fn rise_of(&self, pig: ThingId) -> i32 {
        let state = self.pig(pig).state;
        if !Pig::ABOARD.contains(&state) {
            return self.pig(pig).rise;
        }
        match crate::pig::shell(self.world, pig).map(|shell| &self.world.thing(shell).kind) {
            Some(Kind::Vehicle(vehicle)) => i32::from(vehicle.gun.rise),
            Some(Kind::Building(building)) => i32::from(building.gun.rise),
            _ => 0,
        }
    }

    /// Raises or lowers the weapon to where it should be, in large steps. `None`: it is nearly there.
    pub fn raise_key(off: i32) -> Option<u32> {
        const NEARLY: i32 = 0x10;
        (off.abs() > NEARLY).then_some(if off <= 0 { moves::AIM_UP } else { moves::AIM_DOWN })
    }

    /// Turns the pig, takes the weapon, raises it, waits a moment, and fires; for a lobbed weapon it holds the key until the
    /// throw is strong enough.
    pub fn fire(&mut self, at: usize) -> Answer {
        const HOLDS_STILL: u32 = 100;
        const TOO_CLOSE: i32 = 300;
        let plan = self.plan(at);
        let Some(pig) = plan.pig else { return Answer::NOTHING };
        if self.swims(self.own_pig()) {
            return self.get_out_of_water();
        }
        if self.me().leaves_water {
            let me = self.me_mut();
            (me.leaves_water, me.has_aimed) = (false, false);
            return Answer::NOTHING;
        }
        let state = self.pig(pig).state;
        let looks = self.world.thing(pig).angles()[1];
        let wanted = i32::from(self.me().heading as i16);
        // How well it has to look there, and by how much it is off.
        let (good, off, rise) = match (state, crate::pig::shell(self.world, self.own_pig())) {
            (3, Some(vehicle)) => {
                let [rise, heading] = self.outside.gun_direction(self.world, vehicle);
                (5, above(heading, wanted), rise)
            }
            (4, _) => (1, looks - wanted, self.rise_of(pig)),
            _ => (31, looks - wanted, self.rise_of(pig)),
        };
        if off.abs() > good {
            let key = Answer::Keys(turn_key(off));
            return self.unless_stuck(at, state, looks, key);
        }
        if off.abs() > 3 && state != 3 {
            self.me_mut().stick = (off * 4) as u32 & 0xff;
            return self.unless_stuck(at, state, looks, Answer::NOTHING);
        }
        if let Some(answer) = self.change_weapon(plan.weapon) {
            return answer;
        }
        if self.is_ready() {
            if !self.me().is_charging {
                let Some(since) = self.me().aimed_since else {
                    self.me_mut().aimed_since = Some(self.clock());
                    return Answer::NOTHING;
                };
                if !self.has_passed(since, HOLDS_STILL) {
                    return Answer::NOTHING;
                }
            }
            let off = above(rise, i32::from(self.me().rise));
            if let Some(key) = Self::raise_key(off) {
                return Answer::Keys(key);
            }
            if off.abs() > 5 {
                self.me_mut().stick = (off as u32) << 26;
                return Answer::NOTHING;
            }
        }
        let is_lobbed = is_lobbed(plan.weapon);
        if !is_lobbed {
            if self.enemy().is_some_and(|enemy| self.distance(pig, enemy) < TOO_CLOSE) {
                self.me_mut().is_too_close = true;
                return self.step_back(false);
            }
            if self.me().is_too_close {
                let me = self.me_mut();
                (me.is_too_close, me.has_aimed) = (false, false);
                return Answer::NOTHING;
            }
        }
        if is_lobbed && self.is_strong_enough() {
            let me = self.me_mut();
            me.phase += 1;
            if me.is_charging && me.phase == 0 {
                me.phase = 1;
            }
            me.is_charging = false;
            return Answer::NOTHING;
        }
        if self.is_ready() {
            self.me_mut().is_charging = true;
            return Answer::Keys(moves::ACTION);
        }
        Answer::NOTHING
    }

    pub fn is_strong_enough(&self) -> bool {
        const NEARLY: i32 = 0x50;
        i32::from(self.me().strength) - (self.world.stage.charge as i32) < NEARLY
    }

    /// A gun of a vehicle or building that does not turn any more: the pig gets out.
    fn unless_stuck(&mut self, at: usize, state: i32, looks: i32, answer: Answer) -> Answer {
        const MOST: i32 = 10;
        if !Pig::ABOARD.contains(&state) {
            return answer;
        }
        let me = self.me_mut();
        if looks != me.last_heading {
            me.last_heading = looks;
            return answer;
        }
        if me.stuck_for <= MOST {
            me.stuck_for += 1;
            return answer;
        }
        // The one it is in is not always the target of this plan.
        let Some(target) = self.plan(at).target else { return Answer::Impossible };
        if state == 4 { self.leave_building(at, target) } else { self.leave_vehicle(at, target) }
    }

    /// The first key that is pressed in the water makes the pig look for the shore.
    pub fn get_out_of_water(&mut self) -> Answer {
        if !self.me().leaves_water {
            let own = self.own_pig();
            self.outside.leave_water(self.world, own);
            self.me_mut().leaves_water = true;
        }
        Answer::NOTHING
    }

    /// Sets off what it has thrown when it is near enough to the target, or has just begun to get farther away.
    pub fn set_off(&mut self, at: usize, to: [i16; 3]) -> Answer {
        let weapon = self.plan(at).weapon;
        if matches!(weapon, 0x17..=0x1a) || self.me().is_done {
            return Answer::NOTHING;
        }
        let Some(shot) = self.pig(self.own_pig()).shot.filter(|&shot| self.world.exists(shot)) else { return Answer::NOTHING };
        let is_armed = matches!(&self.world.thing(shot).kind, Kind::Ammunition(ammunition) if ammunition.armed);
        if !is_armed {
            return Answer::NOTHING;
        }
        let [x, z] = self.spot_of(shot);
        let square = (z - i32::from(to[2])).wrapping_pow(2).wrapping_add((x - i32::from(to[0])).wrapping_pow(2));
        let (before, mistake) = (self.me().distance, self.me().mistake);
        let is_time = if mistake < 1 { square > before && square > mistake.wrapping_neg() } else { square < mistake || square > before };
        if is_time && weapon != PISTOL_GRENADE {
            self.me_mut().is_done = true;
            return Answer::Keys(moves::ACTION);
        }
        if is_time && self.may_burst() {
            return Answer::Keys(moves::ACTION);
        }
        self.me_mut().distance = square;
        Answer::NOTHING
    }

    /// A weapon that bursts again and again: once at the beginning, and after some seconds for the last time.
    fn may_burst(&mut self) -> bool {
        let now = self.outside.milliseconds(self.world);
        if self.me().bursts {
            let is_over = self.me().bursts_until.wrapping_sub(now) < 0;
            self.me_mut().is_done = is_over;
            return is_over;
        }
        let time = (self.world.random.below(3) + 2) * 800;
        let me = self.me_mut();
        (me.bursts, me.bursts_until) = (true, now.wrapping_add(time));
        true
    }
}
