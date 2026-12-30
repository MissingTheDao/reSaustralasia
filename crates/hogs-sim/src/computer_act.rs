//! What the computer does for its plans with weapons, crates, buildings and vehicles. Each function is one step of it.
//! Mines, pockets and what comes from the sky are in [`crate::computer_special`].

use crate::computer::{choose, deeds, is_lobbed, moves, Answer, Closeness, Plan, Thinker};
use crate::computer_aim::Aim;
use crate::pig::Pig;
use crate::weapons;
use crate::world::ThingId;

/// Guns that belong to vehicles and buildings: nobody carries them.
fn is_mounted(weapon: i32) -> bool {
    matches!(weapon, 0x27..=0x31)
}

const VEHICLE: i32 = Pig::ABOARD[0];
const BUILDING: i32 = Pig::ABOARD[1];

impl Thinker<'_> {
    /// Moves away, and thinks of the weapons again from there.
    pub fn run(&mut self, at: usize) -> Answer {
        let Some(pig) = self.plan(at).pig else { return Answer::NOTHING };
        if self.pig(pig).state == BUILDING {
            return self.give_up(false);
        }
        self.me_mut().miss = 0x800;
        let answer = self.approach(at, None);
        if answer != Answer::Arrived {
            return answer;
        }
        let me = self.me_mut();
        if std::mem::take(&mut me.goes_home) {
            return self.replan(pig, deeds::ENTER_BUILDING);
        }
        me.has_walked = false;
        self.replan(pig, deeds::SHOOT | deeds::STRIKE | deeds::SPECIAL)
    }

    /// First to the side of the enemy it wants to push from, then to the enemy itself, and hits.
    pub fn strike(&mut self, at: usize, target: ThingId) -> Answer {
        const NEAR: i32 = 200;
        const REACH: i32 = 90_000;
        const HIGH: i32 = 300;
        let plan = self.plan(at);
        let Some(pig) = plan.pig else { return Answer::NOTHING };
        self.me_mut().goal = Some(target);
        let to = self.spot_of(target);
        if plan.has(Plan::DETOUR) {
            return self.walk_around(at, pig, to, NEAR);
        }
        let from = self.spot_of(pig);
        let square = (from[1] - to[1]).wrapping_pow(2).wrapping_add((from[0] - to[0]).wrapping_pow(2));
        let answer = if square < REACH {
            match self.turn_to(at, None) {
                0 => Answer::Arrived,
                key => Answer::Keys(key),
            }
        } else {
            self.walk_to(pig, to, NEAR)
        };
        if answer != Answer::Arrived || self.me().stick != 0 {
            return answer;
        }
        let Some(enemy) = self.enemy() else { return Answer::Impossible };
        let height = |id: ThingId| i32::from(self.place(id)[1]);
        if (height(pig) - height(enemy)).abs() > HIGH {
            return Answer::Impossible;
        }
        self.use_and_end(plan.weapon).unwrap_or(answer)
    }

    /// Takes the weapon and uses it, and that is all for this turn.
    pub fn use_and_end(&mut self, weapon: i32) -> Option<Answer> {
        if let Some(answer) = self.change_weapon(weapon) {
            return Some(answer);
        }
        if !self.is_ready() {
            return None;
        }
        self.me_mut().is_done = true;
        Some(Answer::Keys(moves::ACTION))
    }

    /// To a place beside the target from which it can be pushed into something.
    pub fn walk_around(&mut self, at: usize, pig: ThingId, [x, z]: [i32; 2], tolerance: i32) -> Answer {
        const ASIDE: i32 = 768;
        let [by_x, by_z] = self.plan(at).side();
        let answer = self.walk_to(pig, [x + by_x * ASIDE, z + by_z * ASIDE], tolerance);
        if answer != Answer::Arrived {
            return answer;
        }
        self.restart_way();
        self.plan_mut(at).flags = 0;
        Answer::NOTHING
    }

    pub fn chase(&mut self, at: usize, target: ThingId) -> Answer {
        let Some(pig) = self.plan(at).pig else { return Answer::NOTHING };
        if self.walk_to(pig, self.spot_of(target), 1) != Answer::NOTHING {
            return Answer::Keys(moves::FORWARD);
        }
        match self.turn_to(at, None) {
            0 => self.give_up(false),
            key => Answer::Keys(key),
        }
    }

    pub fn enter_building(&mut self, at: usize, target: ThingId) -> Answer {
        let Some(pig) = self.plan(at).pig else { return Answer::NOTHING };
        if self.pig(pig).state != BUILDING || self.pig(pig).inside != Some(target) {
            if self.pig(pig).near_building == Some(target) {
                return Answer::Keys(choose(weapons::LEAVE_BUILDING));
            }
            self.me_mut().goal = Some(target);
            let answer = self.walk_to(pig, self.spot_of(target), self.whole_radius(target) >> 1);
            return if answer == Answer::Arrived { Answer::Impossible } else { answer };
        }
        // Inside. In a hospital and the like it stays, from a tower it looks for enemies.
        let sort = self.shelter_sort(pig);
        if !matches!(sort, Some(0 | 3)) {
            return self.give_up(false);
        }
        match self.turn_to(at, None) {
            0 => {
                if sort == Some(3) {
                    self.find_enemy(pig, true);
                }
                self.replan(pig, deeds::AGAIN)
            }
            key => Answer::Keys(key),
        }
    }

    pub fn board_vehicle(&mut self, at: usize, target: ThingId) -> Answer {
        let Some(pig) = self.plan(at).pig else { return Answer::NOTHING };
        if self.pig(pig).state == VEHICLE {
            return match self.turn_to(at, None) {
                0 => self.replan(pig, deeds::SHOOT),
                key => Answer::Keys(key),
            };
        }
        if self.pig(pig).near_vehicle == Some(target) {
            let has_free_hands = self.world.stage.weapon == 0;
            return if has_free_hands { Answer::Keys(choose(weapons::LEAVE_VEHICLE)) } else { Answer::NOTHING };
        }
        self.me_mut().goal = Some(target);
        self.walk_to(pig, self.spot_of(target), 0)
    }

    pub fn leave_building(&mut self, at: usize, target: ThingId) -> Answer {
        self.get_out(at, target, BUILDING, weapons::LEAVE_BUILDING)
    }

    pub fn leave_vehicle(&mut self, at: usize, target: ThingId) -> Answer {
        self.get_out(at, target, VEHICLE, weapons::LEAVE_VEHICLE)
    }

    /// The same action that takes a pig in takes it out. Then it moves away and thinks again.
    fn get_out(&mut self, at: usize, target: ThingId, state: i32, action: i32) -> Answer {
        let Some(pig) = self.plan(at).pig else { return Answer::NOTHING };
        let inside = self.pig(pig).inside;
        if inside.is_some() {
            self.me_mut().goal = inside;
        }
        if self.pig(pig).state == state {
            let can = self.world.stage.weapon == 0 && inside.is_some();
            return if can { Answer::Keys(choose(action)) } else { Answer::NOTHING };
        }
        match self.approach(at, Some(target)) {
            Answer::Arrived => self.replan(pig, deeds::AGAIN),
            answer => answer,
        }
    }

    pub fn fetch_crate(&mut self, at: usize, target: ThingId) -> Answer {
        const NEAR: i32 = 20;
        let Some(pig) = self.plan(at).pig else { return Answer::NOTHING };
        if self.plan(at).flags == 0 {
            if self.world.exists(target) {
                let spot = self.spot_of(target);
                self.plan_mut(at).put_spot(spot);
            }
            self.remember_weapons(pig);
        }
        if !self.me().goal_is_gone {
            self.me_mut().goal = Some(target);
            let answer = self.walk_to(pig, self.plan(at).spot(), NEAR);
            if answer != Answer::Arrived {
                return answer;
            }
        }
        self.find_enemy(pig, false);
        let enemy = self.me().enemy;
        let its = crate::pig::pig_mut(self.world, pig);
        (its.tries, its.tried) = (1, enemy);
        let new = self.new_weapon(pig);
        let me = self.me_mut();
        (me.has_walked, me.new_weapon) = (false, new);
        self.replan(pig, 0xffff & !deeds::FETCH_CRATE)
    }

    pub fn remember_weapons(&mut self, pig: ThingId) {
        let mut weapons = [0; 16];
        let load = &self.pig(pig).load.0;
        let end = std::iter::once(Plan::NO_WEAPON);
        for (place, weapon) in weapons.iter_mut().zip(load.iter().map(|item| item.weapon).chain(end)) {
            *place = weapon;
        }
        let count = load.len() + 1;
        self.me_mut().weapons_before[..count].copy_from_slice(&weapons[..count]);
    }

    /// The first weapon that was not in this place before. As they lie in order it is not always the new one.
    pub fn new_weapon(&self, pig: ThingId) -> i32 {
        let load = self.pig(pig).load.0.iter().map(|item| item.weapon);
        load.zip(self.me().weapons_before).find(|(now, before)| now != before).map_or(0, |(now, _)| now)
    }

    /// With a weapon that heals, against a friend like against an enemy.
    pub fn heal(&mut self, at: usize, target: ThingId) -> Answer {
        const CLOSE: i32 = 0x600;
        const GAS: i32 = 0x21;
        let plan = self.plan(at);
        let Some(pig) = plan.pig else { return Answer::NOTHING };
        if self.me().phase != 0 && plan.weapon != GAS {
            if !self.is_ready() {
                return Answer::NOTHING;
            }
            if self.distance(pig, target) < CLOSE {
                return self.step_back(false);
            }
            self.find_enemy(self.own_pig(), true);
            return self.replan(pig, deeds::AGAIN | deeds::HEAL);
        }
        match plan.weapon {
            0x11 | GAS => self.shoot(at, target),
            // Three times before the turn ends.
            0x34 => {
                let answer = self.strike(at, target);
                if answer == Answer::Keys(moves::ACTION) {
                    let me = self.me_mut();
                    me.phase += 1;
                    if me.phase != 3 {
                        me.is_done = false;
                    }
                }
                answer
            }
            _ => Answer::NOTHING,
        }
    }

    /// Where a shot begins: at the pig, or at the gun of what it sits in.
    fn muzzle(&mut self, pig: ThingId) -> [i16; 3] {
        let shell = crate::pig::seat(self.world, pig);
        let gun = shell.and_then(|shell| self.outside.gun_place(self.world, shell));
        gun.unwrap_or_else(|| self.place(pig))
    }

    /// It sits in something that only carries pigs. The original aims from a place left over in the memory then, misses with that and thinks
    /// again; if it ever hit, it would ask a gun that is not there for its direction and stop.
    pub fn sits_without_a_gun(&mut self, pig: ThingId) -> bool {
        let shell = crate::pig::shell(self.world, pig).filter(|_| self.pig(pig).state == VEHICLE);
        shell.is_some_and(|shell| crate::guns::gun_place(self.world, shell).is_none())
    }

    /// Where it is to come down.
    fn aim_of(&self, at: usize, target: ThingId) -> [i16; 3] {
        let plan = self.plan(at);
        let [x, y, z] = self.place(target);
        if plan.has(Plan::AT_SPOT) {
            let [x, z] = plan.spot().map(|v| v as i16);
            return [x, y, z];
        }
        if !plan.has(Plan::BESIDE_DANGER) {
            return [x, y, z];
        }
        let [by_x, by_z] = plan.side().map(|by| by as i16 * 0x200);
        [x.wrapping_add(by_x), y, z.wrapping_add(by_z)]
    }

    /// Aims as well as it can and fires in any case.
    pub fn shoot_last(&mut self, at: usize, target: ThingId) -> Answer {
        const TROTTER: i32 = 0x1c;
        const HALF_UP: i16 = 0x200;
        let plan = self.plan(at);
        let Some(pig) = plan.pig else { return Answer::NOTHING };
        let state = self.pig(pig).state;
        if !self.is_aboard(pig) && is_mounted(plan.weapon) {
            return self.replan(self.own_pig(), deeds::LAST_SHOT);
        }
        if self.sits_without_a_gun(pig) {
            return Answer::Impossible;
        }
        let (from, to) = (self.muzzle(pig), self.aim_of(at, target));
        if !self.me().has_aimed {
            let Aim::Misses(miss) = self.aim(at, from, to) else {
                self.me_mut().miss = -1;
                return Answer::NOTHING;
            };
            self.me_mut().miss = miss;
            if miss != 0 && !is_lobbed(plan.weapon) {
                return Answer::Impossible;
            }
            let me = self.me_mut();
            if !me.is_awake {
                return Answer::NOTHING;
            }
            me.has_aimed = true;
            if plan.weapon == TROTTER {
                me.rise = me.rise.max(HALF_UP);
            }
            if state == BUILDING {
                me.rise = me.rise.min(HALF_UP);
            }
        }
        if self.me().phase != 0 {
            return self.set_off(at, to);
        }
        self.note_try(true);
        self.fire(at)
    }

    /// Fires if a shot hits from where it stands. If none does it goes somewhere else once, and then this plan is over.
    pub fn shoot(&mut self, at: usize, target: ThingId) -> Answer {
        /// So near to the enemy soldiers do not trust a lobbed weapon.
        const CLOSE: i32 = 0x1000;
        let plan = self.plan(at);
        let Some(pig) = plan.pig else { return Answer::NOTHING };
        let state = self.pig(pig).state;
        // Soldiers fire from where they stand.
        let is_soldier = matches!(self.pig(pig).rank, 1..=3) && self.pig(pig).inside.is_none() && self.world.battle.sides == 1;
        let from = self.muzzle(pig);
        if self.is_aboard(pig) {
            if self.gun_is_useless(pig) {
                return if state == VEHICLE { self.leave_vehicle(at, target) } else { self.leave_building(at, target) };
            }
        } else if is_mounted(plan.weapon) {
            return self.replan(pig, deeds::SHOOT);
        }
        if self.me().closeness == Closeness::TooClose {
            return self.replan(pig, deeds::AGAIN);
        }
        let to = self.aim_of(at, target);
        if state != BUILDING && !self.me().has_walked && !is_soldier {
            let answer = self.approach(at, Some(target));
            if !matches!(answer, Answer::Arrived | Answer::Impossible) {
                return answer;
            }
            let me = self.me_mut();
            me.has_walked = true;
            if std::mem::take(&mut me.goes_home) {
                let deeds = if self.has_building_near(pig) { deeds::ENTER_BUILDING } else { deeds::AGAIN };
                return self.replan(pig, deeds);
            }
        }
        if !self.me().has_aimed && !self.try_to_aim(at, from, to) {
            return Answer::NOTHING;
        }
        let is_close = self.enemy().is_some_and(|enemy| self.distance(pig, enemy) < CLOSE);
        let steps_away = is_close && is_lobbed(plan.weapon) && is_soldier;
        if self.me().miss == 0 && !steps_away {
            self.me_mut().has_aimed = true;
        } else if is_soldier && !self.me().has_aimed {
            if !self.me().has_walked {
                self.me_mut().has_aimed = true;
                return self.approach(at, Some(target));
            }
            if !self.try_to_aim(at, from, to) || self.me().has_aimed {
                return Answer::NOTHING;
            }
            return Answer::Impossible;
        }
        if self.me().miss != 0 {
            self.me_mut().has_aimed = false;
            return Answer::Impossible;
        }
        if self.me().phase == 0 { self.fire(at) } else { self.set_off(at, to) }
    }

    /// Aims once. Whether the thoughts still hold.
    fn try_to_aim(&mut self, at: usize, from: [i16; 3], to: [i16; 3]) -> bool {
        let miss = match self.aim(at, from, to) {
            Aim::Misses(miss) => miss,
            Aim::NotNow => -1,
        };
        let me = self.me_mut();
        me.miss = miss;
        if me.is_awake && miss == 0 {
            me.has_aimed = true;
        }
        me.is_awake
    }

    /// The enemy is too close to the vehicle or building for its gun. This is found out once for each list of plans.
    fn gun_is_useless(&mut self, pig: ThingId) -> bool {
        match self.me().closeness {
            Closeness::Away => false,
            Closeness::TooClose => true,
            Closeness::Unknown => {
                crate::pig::shell(self.world, pig).is_some_and(|shell| self.enemy_is_beside(shell))
            }
        }
    }
}
