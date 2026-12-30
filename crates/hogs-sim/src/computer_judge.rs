//! How good a plan is, in points. A plan without points is not made.

use crate::computer::{deeds, is_lobbed, level, Closeness, Plan, Thinker};
use crate::computer_aim::damage_of;
use crate::computer_plan::{nearest_danger, RUN_OVER};
use crate::pickup::{Pickup, Sort};
use crate::pig::{Ailments, Pig};
use crate::thing::Kind;
use crate::world::ThingId;

/// The game counts health in 128ths, the points mostly in what the player sees.
fn seen(health: i32) -> i32 {
    health >> 7
}

/// Distances count by tiles.
fn tiles(distance: i32) -> i32 {
    distance / 0x200
}

/// Weapons with a gas inside, and rockets that find a target far away.
const GASES: std::ops::RangeInclusive<i32> = 0x17..=0x1a;
const LARGE_ROCKETS: std::ops::RangeInclusive<i32> = 0x1f..=0x20;
/// Weapons for one enemy in the line of sight.
const GUNS: std::ops::RangeInclusive<i32> = 6..=0x12;
/// A mortar and a heavy gun of buildings.
const LONG_MORTAR: i32 = 0x27;
const MACHINE_GUN: i32 = 0x2e;
const ROCKET_PACK: i32 = 0x32;

/// What a plan is judged by.
#[derive(Clone, Copy)]
struct View {
    pig: ThingId,
    target: ThingId,
    distance: i32,
    /// Of its own pig: what it has, and what it had at first.
    health: i32,
    whole: i32,
    /// It does nothing else but this if it is of any use at all.
    is_only_wish: bool,
}

impl View {
    /// Only when it is about to do what is asked for and finds no reason: then it does it nevertheless.
    fn or_anyway(self, score: i32) -> i32 {
        if self.is_only_wish && score == 0 { 10_000 } else { score }
    }
}

/// Places for pigs in the kinds of buildings and vehicles.
fn places(kind: &Kind) -> usize {
    let (places, sort): (&[usize], i32) = match kind {
        Kind::Building(building) => (&[1, 2, 4, 2, 3, 1], building.sort),
        Kind::Vehicle(vehicle) => (&[10, 1, 1, 1, 10, 1, 1], vehicle.sort),
        _ => return 0,
    };
    usize::try_from(sort).ok().and_then(|sort| places.get(sort)).copied().unwrap_or(0)
}

fn crew(kind: &Kind) -> &[ThingId] {
    match kind {
        Kind::Building(building) => &building.crew,
        Kind::Vehicle(vehicle) => &vehicle.crew,
        _ => &[],
    }
}

fn is_full(kind: &Kind) -> bool {
    crew(kind).len() == places(kind)
}

impl Thinker<'_> {
    /// Judges a plan and puts it on the list if it has points. The battle goes on before and after.
    pub fn judge(&mut self, mut plan: Plan, is_only_wish: bool) {
        const MOST: i32 = 15;
        if !self.me().is_awake || self.me().count > MOST || !self.rest(true) {
            return;
        }
        let (Some(pig), Some(target)) = (plan.pig, plan.target.or(self.enemy())) else { return };
        if !self.world.exists(target) {
            return;
        }
        let distance = self.distance(pig, target);
        let (health, whole) = (seen(self.world.thing(pig).health), seen(self.pig(pig).most_health));
        let view = View { pig, target, distance, health, whole, is_only_wish };
        let score = match plan.deed {
            deeds::SHOOT => self.weigh_shot(&mut plan, view),
            deeds::STRIKE => self.weigh_strike(&mut plan, view),
            deeds::HEAL => self.weigh_healing(&mut plan, view),
            deeds::FETCH_CRATE => Some(self.weigh_crate(view)),
            deeds::ENTER_BUILDING => Some(self.weigh_entering(view)),
            deeds::LEAVE_BUILDING => Some(self.weigh_leaving_building(view)),
            deeds::BOARD_VEHICLE => Some(self.weigh_boarding(view)),
            deeds::LEAVE_VEHICLE => self.weigh_leaving_vehicle(&mut plan, view),
            deeds::SPECIAL => self.weigh_special(&mut plan, view),
            deeds::RUN => Some(10_000),
            deeds::LAST_SHOT => self.weigh_last_shot(plan, view),
            _ => Some(0),
        };
        // Without an answer it was disturbed.
        let Some(score) = score else { return };
        if !self.rest(true) || score <= 0 {
            return;
        }
        let me = self.me_mut();
        if let Some(free) = me.current.and_then(|at| me.plans.get_mut(at)) {
            *free = Plan { score, is_set: true, ..plan };
        }
        me.current = me.current.map(|at| at + 1);
        me.count += 1;
    }

    /// Whether it has anything left to fire.
    fn is_armed(&self, holder: ThingId) -> bool {
        self.load(holder).0.iter().any(|item| item.count != 0)
    }

    fn weigh_healing(&mut self, plan: &mut Plan, view: View) -> Option<i32> {
        let View { pig, target, distance, health, whole, .. } = view;
        let patient = self.pig(target);
        if self.is_aboard(target) || patient.inside.is_some() {
            return Some(0);
        }
        // The worse it is and the higher its rank, the more.
        let (left, full) = (self.world.thing(target).health, patient.most_health);
        let need = [(8, 0x80), (4, 0x40), (2, 0x20)].into_iter().find(|&(part, _)| left <= full / part).map(|(_, need)| need);
        let need = need.unwrap_or(if 4 * left <= 3 * full { 10 } else { 0 });
        let mut score = patient.rank * need;
        match plan.weapon {
            0x11 => {
                score -= tiles(distance) * 25;
                if whole >> 1 < health && health < (whole >> 2) + (whole >> 1) {
                    score += 200;
                }
            }
            0x21 => {
                if target == pig {
                    score -= 200;
                }
                score -= tiles(distance) * 15;
                // Counts the enemies as the good ones, as if this were to hurt them.
                self.count_around(target, &mut score, plan, true)?;
                if health <= whole >> 1 {
                    score += 500;
                }
            }
            0x34 => score += if distance < 0x801 { 100 } else { tiles(distance) * -75 },
            _ => {}
        }
        Some(score)
    }

    fn weigh_strike(&mut self, plan: &mut Plan, view: View) -> Option<i32> {
        /// So far behind an enemy nobody can stand any more.
        const BORDER: i32 = 0x2dfe;
        let View { pig, target, distance, .. } = view;
        if self.swims(target) {
            return Some(0);
        }
        let mut score = 0;
        if self.is_beside_danger(target, &mut score, plan) {
            // It would have to stand on the other side.
            let ([x, z], [by_x, by_z]) = (self.spot_of(target), plan.side());
            if [x + by_x * 768, z + by_z * 768].iter().any(|v| !(-BORDER..=BORDER).contains(v)) {
                (plan.flags, plan.spot, score) = (0, 0, 0);
            }
        }
        let better = level(self.pig(pig).rank) - level(self.pig(target).rank);
        let damage;
        if plan.weapon == RUN_OVER {
            let count = self.count_or_rest(target, &mut score, plan)?;
            if count < 1 && distance < 1500 {
                score += 1500;
                damage = self.pig(target).most_health;
            } else {
                score -= better * 20;
                damage = 30;
            }
        } else {
            // 100 for the first weapon to 500 for the fifth. Health is counted in 128ths, so that this is far too little.
            damage = plan.weapon * 100;
            score += better * 20;
            if self.world.thing(pig).health & !0x7f < 0xf00 {
                score -= 500;
            }
        }
        if self.is_aboard(pig) {
            score -= 250;
        }
        if self.pig(pig).rank == Pig::SPY {
            score += 100;
        }
        score += damage + level(self.pig(target).rank) * 50;
        for (near, points) in [(0x600, 250), (0x1000, 100)] {
            if distance <= near {
                score += points;
            }
        }
        score -= tiles(distance) * 100;
        if self.world.thing(target).health <= damage {
            score += 750;
        }
        Some(score)
    }

    /// Who stands around. Disturbed in it, the original does not notice here and lets the battle go on for one more step.
    fn count_or_rest(&mut self, centre: ThingId, score: &mut i32, plan: &mut Plan) -> Option<i32> {
        let count = self.count_around(centre, score, plan, true);
        if count.is_none() {
            self.rest(true);
        }
        count
    }

    /// Large rockets are kept for the end when there are only two sides, unless one has just been found.
    fn saves_rocket(&self, weapon: i32) -> bool {
        LARGE_ROCKETS.contains(&weapon) && self.me().new_weapon != weapon && self.world.battle.round < 15 && self.world.battle.sides == 1
    }

    /// Points for the damage a weapon does.
    fn points_for(weapon: i32) -> i32 {
        damage_of(weapon) / if LARGE_ROCKETS.contains(&weapon) { 2 } else { 4 }
    }

    fn weigh_shot(&mut self, plan: &mut Plan, view: View) -> Option<i32> {
        /// Nearer than this a lobbed weapon hurts the one that throws it.
        const TOO_NEAR: i32 = 0xa00;
        let View { pig, target, distance, .. } = view;
        let weapon = plan.weapon;
        if !is_lobbed(weapon) && !self.is_aboard(pig) {
            // Steep down from something that is not the ground.
            let [_, rise] = crate::angles::heading_and_rise(self.place(pig), self.place(target));
            if (0xc00..=0xf00).contains(&rise) && !self.pig(pig).on_ground {
                return Some(0);
            }
        }
        if !self.rest(false) {
            return None;
        }
        if is_lobbed(weapon) && distance <= TOO_NEAR || self.saves_rocket(weapon) {
            return Some(0);
        }
        let mut score = self.points_from_building(pig, weapon, distance);
        if weapon == 0x12 && self.count_enemies() == 1 {
            score += 250;
        }
        let count = self.count_around(target, &mut score, plan, true)?;
        if count < 1 && weapon < 0x13 {
            score += 1000;
        }
        score += self.points_for_effect(plan, target);
        let enemy_is_aboard = self.enemy().is_some_and(|enemy| self.is_aboard(enemy));
        if GASES.contains(&weapon) && enemy_is_aboard {
            return Some(0);
        }
        if weapon == 0xb && matches!(self.pig(pig).rank, 8..=10) {
            score += 250;
        }
        if self.me().new_weapon != 0 && self.me().new_weapon == weapon {
            score += 500;
        }
        if self.world.thing(target).health <= damage_of(weapon) {
            score += if GUNS.contains(&weapon) { 2500 } else { 1500 };
        }
        score += level(self.pig(target).rank) * 60 + Self::points_for(weapon);
        if self.pig(pig).inside.is_some() {
            score += 400;
        }
        if GUNS.contains(&weapon) && weapon != 0xf {
            if distance <= 0x600 {
                score += if matches!(weapon, 8..=10 | 13 | 14) { 6000 } else { 5000 };
            }
            if distance <= 0x1000 {
                score += 1000;
            }
        }
        Some(score)
    }

    /// Guns of buildings have a distance they are made for.
    fn points_from_building(&self, pig: ThingId, weapon: i32, distance: i32) -> i32 {
        const FAR: i32 = 0x1e00;
        if self.pig(pig).state != Pig::ABOARD[1] {
            return 0;
        }
        match self.shelter_sort(pig) {
            Some(0) if weapon == LONG_MORTAR => if distance > FAR { 1500 } else { 0 },
            Some(0) if distance < FAR => 1500,
            Some(0) => 0,
            _ if weapon == MACHINE_GUN && distance < 0xe00 => 1000,
            _ => 0,
        }
    }

    /// What a weapon does besides the damage: gases that are not needed twice, and pushing pigs into the water.
    fn points_for_effect(&self, plan: &mut Plan, target: ThingId) -> i32 {
        /// Among the ailments. What it is called is not settled.
        const BLINDED: u8 = 4;
        let ailments = self.enemy().map_or(0, |enemy| self.pig(enemy).ailments.sorts);
        match plan.weapon {
            // For 0x18 the original compares a number that was never set and never finds its 450 points.
            0x17 | 0x18 | 0x2d | 0x2e => 0,
            0x19 if ailments & BLINDED == 0 && nearest_danger(self.world, target).is_some() => 350,
            0x1a if ailments & Ailments::POISONED == 0 && self.world.battle.round < 24 => (125 - self.world.battle.turn) * 2,
            0x19 | 0x1a => 0,
            0x14.. => {
                let mut score = 0;
                self.is_beside_danger(target, &mut score, plan);
                score
            }
            _ => 0,
        }
    }

    fn weigh_crate(&mut self, view: View) -> i32 {
        const MOST: i32 = 8;
        /// Weapons it is keen on.
        const TREASURES: [i32; 2] = [ROCKET_PACK, 0x3a];
        let View { target, distance, health, whole, .. } = view;
        if distance > 0x2000 || self.me().crates_seen >= MOST {
            return 0;
        }
        let Kind::Pickup(Pickup { sort, contents, .. }) = self.world.thing(target).kind else { return 0 };
        self.me_mut().crates_seen += 1;
        let score = (25 - tiles(distance)) * 200;
        match sort {
            Sort::Weapons | Sort::MoreWeapons if TREASURES.contains(&contents) => score + 1000,
            Sort::Weapons | Sort::MoreWeapons => score,
            Sort::Health if health >= whole => 0,
            Sort::Health if health < whole / 2 => score + 1000,
            Sort::Health => score,
            Sort::Medal | Sort::Drum | Sort::GasDrum => 0,
        }
    }

    fn weigh_entering(&mut self, view: View) -> i32 {
        let View { pig, target, distance, health, whole, .. } = view;
        let kind = &self.world.thing(target).kind;
        let Kind::Building(building) = kind else { return 0 };
        let sort = building.sort;
        let is_foreign = building.crew.first().is_some_and(|&other| self.pig(other).side != self.pig(pig).side);
        if is_full(kind) || is_foreign || self.enemy_is_beside(target) {
            return 0;
        }
        let strength = seen(self.world.thing(target).health);
        let mut score = (strength - health + whole) * 10;
        // For the weak, and for those on the way home.
        let is_well = health > whole / 4;
        let goes_home = self.me().goes_home;
        let mut is_armed = false;
        match sort {
            1 | 2 if is_well && (!goes_home || health > whole / 2) => score = -5000,
            1 | 2 => score += 5000,
            4 => score += if is_well && !goes_home { -1000 } else { 1000 },
            5 => score += if is_well && !goes_home { -250 } else { 250 },
            0 | 3 => {
                is_armed = self.is_armed(target);
                score += self.points_for_guns(pig, target);
            }
            _ => {}
        }
        score += (40 - tiles(distance)) * 5;
        score -= match strength {
            ..25 => 2000,
            25..50 => 1000,
            50..100 => 500,
            _ => 0,
        };
        if !is_armed {
            score -= 500;
        }
        self.when_sheltered(pig, score, health <= whole / 2)
    }

    /// The guns of a building and the enemies around it.
    fn points_for_guns(&self, pig: ThingId, building: ThingId) -> i32 {
        const REACH: i32 = 0x2000;
        let points = |item: &crate::pig::Item| match item.count {
            0 => 0,
            crate::pig::Item::ENDLESS => 2500,
            _ => damage_of(item.weapon),
        };
        let mut score = self.load(building).0.iter().map(points).sum();
        if self.is_armed(building) {
            score += (8 - level(self.pig(pig).rank)) * 150;
        }
        for &enemy in &self.world.pigs {
            let distance = self.distance(building, enemy);
            if self.is_enemy(enemy) && distance < REACH {
                score += (self.pig(enemy).rank + tiles(REACH - distance) * 2) * 50;
            }
        }
        score
    }

    /// A pig that sits somewhere already only changes if that has nothing to fire or falls to pieces. `is_weak`: from a
    /// building it does not go at all.
    fn when_sheltered(&self, pig: ThingId, score: i32, is_weak: bool) -> i32 {
        let Some(inside) = crate::pig::shell(self.world, pig) else { return score };
        let shell = self.world.thing(inside);
        let score = score - 250;
        if matches!(shell.kind, Kind::Building(_)) {
            if is_weak {
                return 0;
            }
            if !self.is_armed(inside) {
                return score;
            }
        }
        // In 128ths: everything else would be rubble.
        if shell.health < 26 { score } else { 0 }
    }

    fn weigh_leaving_building(&mut self, view: View) -> i32 {
        let View { target, health, whole, .. } = view;
        let mut score = 0;
        if self.world.thing(target).health / 128 < 25 {
            score += 1000;
        }
        let sort = if let Kind::Building(building) = &self.world.thing(target).kind { building.sort } else { -1 };
        score += match sort {
            0 | 3 if !self.is_armed(target) => 1000,
            // Healed.
            1 | 2 if 4 * health > whole => 1000,
            1 | 2 => -500,
            4 | 5 if health >= whole / 2 => health * 5,
            _ => 0,
        };
        view.or_anyway(score)
    }

    fn weigh_boarding(&mut self, view: View) -> i32 {
        let View { pig, target, distance, whole, .. } = view;
        let vehicle = self.world.thing(target);
        let sort = if let Kind::Vehicle(vehicle) = &vehicle.kind { vehicle.sort } else { 0 };
        let strength = vehicle.health / 128;
        if is_full(&vehicle.kind) || matches!(sort, 0 | 4) || self.enemy_is_beside(target) || strength < 25 {
            return 0;
        }
        let mut score = 0;
        if matches!(sort, 1 | 3) {
            for item in &self.load(target).0 {
                score += match item.count {
                    0 => 0,
                    crate::pig::Item::ENDLESS => 500,
                    _ => damage_of(item.weapon) / 4,
                };
            }
        }
        score += strength * 20 - tiles(distance) * 15;
        // Points for the weak. It compares 128ths with whole numbers, so that nobody ever is.
        let health = self.world.thing(pig).health;
        if 4 * health <= whole {
            score += 500;
        } else if 2 * health <= whole {
            score += 150;
        }
        self.when_sheltered(pig, score, false)
    }

    fn weigh_leaving_vehicle(&mut self, plan: &mut Plan, view: View) -> Option<i32> {
        plan.weapon = 0;
        let mut score = 0;
        let enemy = self.enemy()?;
        if self.count_or_rest(enemy, &mut score, plan)? < 1 {
            score += 2000;
        }
        if !self.is_armed(view.target) {
            score += 1000;
        }
        // In 128ths: it does not see that a vehicle falls to pieces before it does.
        if self.world.thing(view.target).health < 25 {
            score += 3000;
        }
        Some(view.or_anyway(score))
    }

    fn weigh_special(&mut self, plan: &mut Plan, view: View) -> Option<i32> {
        let View { target, distance, health, .. } = view;
        let weapon = plan.weapon;
        let round = self.world.battle.round;
        let mut score = 0;
        match weapon {
            0x22 => {
                let count = self.count_around(target, &mut score, plan, true)?;
                score += count * 7500;
            }
            0x23..=0x26 => {
                let danger = nearest_danger(self.world, target);
                let damage = damage_of(weapon);
                self.count_around(target, &mut score, plan, true)?;
                if let Some((_, far)) = danger {
                    score += (5 - far) * 1500;
                }
                if self.world.thing(target).health <= damage {
                    score += 1500;
                }
                score += damage / 4 - tiles(distance) * 15 + (self.pig(target).rank + 20) * 50;
            }
            ROCKET_PACK => score = self.weigh_flight(plan, view),
            0x39 if round > 20 => score = self.weigh_flight(plan, view),
            // Its last deed.
            0x33 if health < 20 => {
                let count = self.count_or_rest(target, &mut score, plan)?;
                score += match count {
                    2.. => 500,
                    _ if self.world.thing(target).health < 0x1900 => 250,
                    _ => 0,
                };
            }
            0x3a | 0x3b => {
                let count = self.count_around(target, &mut score, plan, true)?;
                let (late, points) = if weapon == 0x3a { (20, 5000) } else { (24, 5500) };
                if count > 1 || self.me().is_perfect || round > late || self.world.stage.planes_called {
                    score += count * points;
                }
            }
            _ => {}
        }
        if weapon == self.me().new_weapon && (weapon != ROCKET_PACK || score != 0) {
            score += 5000;
        }
        Some(score)
    }

    /// Something worth flying to: a crate, or a strong building to fire from. Writes the place into the plan.
    fn weigh_flight(&mut self, plan: &mut Plan, view: View) -> i32 {
        let stage = &self.world.stage;
        let seconds = (stage.turn_length - stage.turn_time) as u32 / 100;
        if seconds <= 10 || self.me().has_flown {
            return 0;
        }
        let reach = if plan.weapon == ROCKET_PACK { 0x4000 } else { 0x8000 };
        let found = if self.world.battle.sides < 2 {
            self.flight_to_crate(plan, view, reach)
        } else {
            self.flight_to_any_crate(plan, view, reach)
        };
        let mut score = found.unwrap_or(0);
        for &id in &self.world.order {
            let thing = self.world.thing(id);
            let is_strong = matches!(&thing.kind, Kind::Building(building) if building.sort == 0) && thing.health >= 0x3200;
            if !is_strong || is_full(&thing.kind) {
                continue;
            }
            let distance = self.distance(view.pig, id);
            if distance <= reach {
                if found.is_none() {
                    score += 4000 + (reach - distance) / 4;
                }
                // Flies there even if the points are for a crate.
                plan.put_spot(self.spot_of(id));
                break;
            }
        }
        score
    }

    /// The first crate it needs: health when it is weak, or a weapon that comes from the sky.
    fn flight_to_crate(&self, plan: &mut Plan, view: View, reach: i32) -> Option<i32> {
        for &id in &self.world.pickups {
            let thing = self.world.thing(id);
            let Kind::Pickup(Pickup { sort, contents, .. }) = thing.kind else { continue };
            let distance = self.distance(view.pig, id);
            if !thing.active || sort == Sort::Medal || distance > reach {
                continue;
            }
            let points = match sort {
                Sort::Health if view.health <= view.whole / 4 => 3500,
                Sort::Health => continue,
                _ if matches!(contents, 0x3a | 0x3b) => 3000,
                _ => continue,
            };
            plan.put_spot(self.spot_of(id));
            return Some(points + (reach - distance) / 4);
        }
        None
    }

    /// Between several sides: any crate with weapons that is not too close, every third by chance.
    fn flight_to_any_crate(&mut self, plan: &mut Plan, view: View, reach: i32) -> Option<i32> {
        const CLOSE: i32 = 0x3_ffff;
        let mut best = None;
        let [x, z] = self.spot_of(view.pig);
        for id in self.world.pickups.clone() {
            let thing = self.world.thing(id);
            let has_weapons = matches!(&thing.kind, Kind::Pickup(pickup) if matches!(pickup.sort, Sort::Weapons | Sort::MoreWeapons));
            if !thing.active || !has_weapons {
                continue;
            }
            let distance = self.distance(view.pig, id);
            let [at_x, at_z] = self.spot_of(id);
            let square = (at_z - z).wrapping_pow(2).wrapping_add((at_x - x).wrapping_pow(2));
            if square <= CLOSE || distance > reach || self.world.random.draw() % 3 != 0 {
                continue;
            }
            let score = (reach - distance) / 4 + 2000;
            if best.unwrap_or(0) < score {
                best = Some(score);
                plan.target = Some(id);
                plan.put_spot([at_x, at_z]);
            }
        }
        best
    }

    fn weigh_last_shot(&mut self, plan: Plan, view: View) -> Option<i32> {
        let weapon = plan.weapon;
        if !self.rest(false) {
            return None;
        }
        if self.saves_rocket(weapon) {
            return Some(0);
        }
        let mut score = 0;
        let is_in_building = self.pig(view.pig).state == Pig::ABOARD[1];
        if is_in_building && self.shelter_sort(view.pig) == Some(0) && weapon == LONG_MORTAR {
            score += 1500;
        }
        if is_lobbed(weapon) {
            score += 1000;
        }
        Some(score + Self::points_for(weapon) + (50 - tiles(view.distance)) * 100)
    }

    /// Whether the enemy stands so close to a shelter that its gun does not reach it. Remembered for the shot.
    pub fn enemy_is_beside(&mut self, shell: ThingId) -> bool {
        let Some(enemy) = self.enemy() else { return false };
        let ([x, y, z], [at_x, at_y, at_z]) = (self.place(shell).map(i32::from), self.place(enemy).map(i32::from));
        if at_y < y {
            return false;
        }
        let radius = self.whole_radius(shell);
        let square = (at_z - z).wrapping_pow(2).wrapping_add((at_x - x).wrapping_pow(2));
        let is_beside = square < radius.wrapping_pow(2).wrapping_add(100);
        self.me_mut().closeness = if is_beside { Closeness::TooClose } else { Closeness::Away };
        is_beside
    }
}
