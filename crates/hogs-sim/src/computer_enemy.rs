//! Whom the computer turns against, or whom a medic helps.

use crate::computer::{after, Computer, Plan, Thinker};
use crate::pig::{Ailments, Pig};
use crate::thing::Kind;
use crate::world::{ThingId, World};

/// The distance of two things, as the original keeps it: in 16 bits.
pub fn distance(world: &World, a: ThingId, b: ThingId) -> i32 {
    let (a, b) = (world.thing(a).place(), world.thing(b).place());
    let squares = [0, 1, 2].map(|i| i32::from(a[i].wrapping_sub(b[i])).wrapping_pow(2));
    let sum = squares[0].wrapping_add(squares[1]).wrapping_add(squares[2]);
    i32::from(crate::math::whole(f64::from(sum).sqrt() as f32) as u16)
}

/// Farther than anything.
const FAR: i32 = 0xffff;

impl Thinker<'_> {
    pub fn distance(&self, a: ThingId, b: ThingId) -> i32 {
        distance(self.world, a, b)
    }

    fn enemies(&self) -> std::vec::IntoIter<ThingId> {
        self.world.pigs.iter().copied().filter(move |&id| self.is_enemy(id)).collect::<Vec<_>>().into_iter()
    }

    fn friends(&self) -> std::vec::IntoIter<ThingId> {
        self.world.pigs.iter().copied().filter(move |&id| self.is_friend(id)).collect::<Vec<_>>().into_iter()
    }

    pub fn count_enemies(&self) -> usize {
        self.enemies().count()
    }

    /// The first of those with the smallest distance.
    fn nearest(&self, from: ThingId, of: impl Iterator<Item = ThingId>) -> Option<ThingId> {
        let all = of.map(|id| (self.distance(from, id), id)).filter(|&(distance, _)| distance < FAR);
        all.min_by_key(|&(distance, _)| distance).map(|(_, id)| id)
    }

    /// Makes the list of enemies, the nearest to its pig first.
    pub fn list_enemies(&mut self) {
        let mut found: Vec<ThingId> = self.enemies().take(Computer::MOST_ENEMIES).collect();
        let [x, z] = self.spot_of(self.own_pig());
        let square = |id: ThingId| {
            let [at_x, at_z] = self.spot_of(id);
            (at_z - z).wrapping_pow(2).wrapping_add((at_x - x).wrapping_pow(2))
        };
        crate::sorting::sort(&mut found, |&a, &b| square(a).wrapping_sub(square(b)));
        let me = self.me_mut();
        me.enemies = [None; Computer::MOST_ENEMIES];
        for (place, &id) in me.enemies.iter_mut().zip(&found) {
            *place = Some(id);
        }
        (me.next_enemy, me.enemy_count) = (0, found.len() as i32);
    }

    /// The next one of the list. While the list is gone through for an enemy that one is left out, and then the last place
    /// of a full list never gets its turn.
    pub fn take_next_enemy(&mut self) -> Option<ThingId> {
        const LAST: i32 = Computer::MOST_ENEMIES as i32;
        let passed_over = self.world.computers.passed_over;
        let me = self.me_mut();
        if me.next_enemy >= LAST {
            return None;
        }
        let mut take = || {
            let enemy = me.enemies[me.next_enemy as usize];
            me.next_enemy += 1;
            (enemy, me.next_enemy)
        };
        let (mut enemy, mut next) = take();
        if passed_over.is_none() {
            return enemy;
        }
        while enemy == passed_over && next < LAST {
            (enemy, next) = take();
        }
        if next >= LAST {
            return None;
        }
        let enemy = enemy.filter(|&enemy| self.world.exists(enemy))?;
        self.me_mut().enemy_place = self.place(enemy);
        Some(enemy)
    }

    /// Goes on in the list until a pig of this rank comes. It does not begin at the front again, so that whoever is asked
    /// for second is only found behind the first.
    pub fn next_of_rank(&mut self, rank: i32) -> Option<ThingId> {
        loop {
            let enemy = self.take_next_enemy()?;
            if self.pig(enemy).rank == rank {
                return Some(enemy);
            }
        }
    }

    /// Chooses the enemy for a pig. Close enemies come first, or all of them if `is_nearest`; then those in a shelter, then
    /// where several stand together, and then each rank has its own idea.
    pub fn find_enemy(&mut self, id: ThingId, is_nearest: bool) {
        const CLOSE: i32 = 0x1030;
        /// The kind of building whose crew only wants to be healed or saved.
        const SHELTER: i32 = 3;
        if !self.rest(true) {
            return;
        }
        let is_sheltered = self.pig(id).state == Pig::ABOARD[1] && self.shelter_sort(id) == Some(SHELTER);
        if is_nearest || is_sheltered || self.enemies().any(|enemy| self.distance(id, enemy) < CLOSE) {
            let nearest = self.me().enemies[0].filter(|&enemy| self.world.exists(enemy));
            return self.turn_against(nearest);
        }
        if !self.rest(true) {
            return;
        }
        self.me_mut().enemy = None;
        let is_thrown = |weapon: i32| matches!(weapon, 0x13..=0x20 | 0x23..=0x2c | 0x2f..=0x31);
        let throws = self.pig(id).load.0.iter().any(|item| item.count != 0 && is_thrown(item.weapon));
        if !self.rest(true) {
            return;
        }
        if let Some(enemy) = self.nearest_aboard(id) {
            return self.turn_against(Some(enemy));
        }
        if !self.rest(true) {
            return;
        }
        if throws {
            let Ok(crowd) = self.largest_crowd() else { return };
            if crowd.is_some() {
                return self.turn_against(crowd);
            }
        }
        if !self.rest(true) {
            return;
        }
        let enemy = match self.pig(id).rank {
            0 | 8 => self.me().enemies[0],
            1..=3 => self.strongest(id),
            4 => self.worst_killer(id),
            5..=7 => self.a_medic(),
            9 | 10 => self.a_weak_one(id),
            11..=13 => self.a_patient(id),
            // Heroes look which enemy is nearest to a hurt friend, and do nothing with what they find.
            14..=16 => self.cruellest(id),
            _ => None,
        };
        self.turn_against(enemy.filter(|&enemy| self.world.exists(enemy)));
        self.rest(true);
    }

    fn turn_against(&mut self, enemy: Option<ThingId>) {
        let place = enemy.map_or(Computer::NO_PLACE, |enemy| self.place(enemy));
        let me = self.me_mut();
        (me.enemy, me.enemy_place) = (enemy, place);
    }

    /// The kind of building a pig sits in.
    pub fn shelter_sort(&self, id: ThingId) -> Option<i32> {
        match &self.world.thing(crate::pig::shell(self.world, id)?).kind {
            Kind::Building(building) => Some(building.sort),
            _ => None,
        }
    }

    /// The nearest enemy in a vehicle, or in a building that has something to fire with.
    fn nearest_aboard(&self, id: ThingId) -> Option<ThingId> {
        const TOWER: i32 = 4;
        let is_aboard = |&enemy: &ThingId| match self.pig(enemy).state {
            3 => true,
            4 => self.shelter_sort(enemy) != Some(TOWER),
            _ => false,
        };
        self.nearest(id, self.enemies().filter(is_aboard))
    }

    /// The enemy in the middle of the largest group. `Err`: it was disturbed, and then the best one so far is its enemy.
    fn largest_crowd(&mut self) -> Result<Option<ThingId>, ()> {
        let (mut found, mut most) = (None, 0);
        let mut next = self.world.pigs.first().copied();
        while let Some(enemy) = next {
            if self.is_enemy(enemy) {
                let count = self.count_around(enemy, &mut 0, &mut { Plan::NONE }, true).ok_or(())?;
                if count > 1 && most < count * 10 {
                    (found, most) = (Some(enemy), count * 10);
                    self.me_mut().enemy = found;
                }
            }
            next = after(&self.world.pigs, enemy);
        }
        Ok(found)
    }

    /// Soldiers want the one with the most health, and in a battle of several sides the nearest.
    pub fn strongest(&self, id: ThingId) -> Option<ThingId> {
        if self.world.battle.sides > 1 {
            return self.me().enemies[0];
        }
        let (mut found, mut most, mut near) = (None, 0, FAR);
        for enemy in self.enemies() {
            let health = self.world.thing(enemy).health;
            if health > most {
                (found, most) = (Some(enemy), health);
            } else if health != most {
                continue;
            }
            // Not begun anew for a stronger one.
            let distance = self.distance(id, enemy);
            if distance < near {
                (found, near) = (Some(enemy), distance);
            }
        }
        found
    }

    /// The nearest that is hurt a little, or else the first there is. It should have been the farthest.
    pub fn a_weak_one(&self, id: ThingId) -> Option<ThingId> {
        const WEAK: i32 = 0xf00;
        let weak = self.enemies().filter(|&enemy| self.world.thing(enemy).health < WEAK);
        self.nearest(id, weak).or_else(|| self.enemies().next())
    }

    /// Medics, from the highest rank down.
    pub fn a_medic(&mut self) -> Option<ThingId> {
        [13, 12, 11].into_iter().find_map(|rank| self.next_of_rank(rank)).or(self.me().enemies[0])
    }

    /// A medic looks for a friend: first the poisoned, then those with little health; and then for weak enemies.
    pub fn a_patient(&self, id: ThingId) -> Option<ThingId> {
        let part_left = |id: ThingId| (self.world.thing(id).health >> 7) * 100 / (self.pig(id).most_health >> 7).max(1);
        let poisoned = self.friends().filter(|&friend| self.pig(friend).ailments.sorts & Ailments::POISONED != 0);
        self.nearest(id, poisoned)
            .or_else(|| self.nearest(id, self.friends().filter(|&friend| part_left(friend) < 61)))
            .or_else(|| self.nearest(id, self.enemies().filter(|&enemy| part_left(enemy) < 51)))
            .or(self.me().enemies[0])
    }

    /// Spies want the one that has killed most.
    pub fn worst_killer(&self, id: ThingId) -> Option<ThingId> {
        let (mut found, mut most) = (None, 0);
        for enemy in self.enemies() {
            let killed = self.pig(enemy).record.killed as i8;
            if killed > most {
                (found, most) = (Some(enemy), killed);
            }
        }
        found.or_else(|| self.cruellest(id))
    }

    /// The one that has done most damage to pigs.
    pub fn cruellest(&self, id: ThingId) -> Option<ThingId> {
        let (mut found, mut most, mut near) = (None, 0, FAR);
        for enemy in self.enemies() {
            let hurt = self.pig(enemy).record.hurt;
            if hurt > most {
                (found, most) = (Some(enemy), hurt);
            } else if hurt == most {
                let distance = self.distance(id, enemy);
                if distance < near {
                    (found, near) = (Some(enemy), distance);
                }
            }
        }
        found
    }
}
