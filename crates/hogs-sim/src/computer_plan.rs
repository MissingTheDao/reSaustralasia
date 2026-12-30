//! What a pig of the computer could do: every weapon against the enemy, every crate, building and vehicle becomes a plan.
//! How good each one is says [`crate::computer_judge`].

use crate::computer::{after, deeds, is_lobbed, Plan, Thinker, SIDES};
use crate::ground::Ground;
use crate::pig::{Item, Load, Pig};
use crate::thing::Kind;
use crate::world::{ThingId, World};

/// Weapons that can mend: the two that heal, and gas that does.
const MEDICINES: [i32; 3] = [0x34, 0x11, 0x21];
/// Running somebody over counts as a weapon.
pub use crate::weapons::RUN_OVER;

/// The plans stop here: something has happened and the thoughts are worth nothing.
pub struct Disturbed;

type Thought<T = ()> = Result<T, Disturbed>;

/// Whether one can stand on a tile without harm.
pub fn is_free(ground: &Ground, tile: [i32; 2]) -> bool {
    let [x, z] = tile.map(|v| ((v - 32) * 0x200) as i16);
    let tile = ground.tile(x, z);
    !matches!(tile.kind, 4 | 11) && tile.wall.is_none() && tile.mine.is_none()
}

/// The tile of a place that is counted from the corner of the map.
pub fn tile_from_corner(at: i32) -> i32 {
    at / 0x200
}

pub fn tile_of([x, z]: [i32; 2]) -> [i32; 2] {
    [x, z].map(|v| tile_from_corner(v + 0x4000))
}

/// Away from the edges.
pub fn is_inside([x, z]: [i32; 2]) -> bool {
    (9..0x38).contains(&x) && (9..0x38).contains(&z)
}

/// The nearest tile one cannot stand on around a place: in which of [`SIDES`], and how many tiles away, no more than three.
///
/// The original looks beside the middle of the map instead of beside the target: it is given the number of a tile where it
/// wants a place, and goes on by one step and not by a tile. So the answer is the same nearly everywhere.
pub fn nearest_danger(world: &World, target: ThingId) -> Option<(usize, i32)> {
    let [x, _, z] = world.thing(target).place();
    let start = [x, z].map(|v| (i32::from(v) + 0x4000) >> 9);
    let mut found = None;
    let mut reach = 4;
    for (side, by) in SIDES.iter().enumerate() {
        for far in 0..reach {
            let tile = tile_of([start[0] + by[0] * far, start[1] + by[1] * far]);
            if is_inside(tile) && !is_free(&world.ground, tile) {
                found = Some((side, far));
                reach = far;
                break;
            }
        }
    }
    found
}

impl Thinker<'_> {
    /// Lists all plans of the wanted kinds and gives their number, 0 if it was disturbed.
    pub fn collect(&mut self, pig: ThingId, deeds: u32) -> i16 {
        self.me_mut().count = 0;
        let is_fit = self.pig(pig).state != Pig::GONE && self.pig(pig).can_act(self.world.battle.crates_return);
        if is_fit {
            if self.enemy().is_none() {
                self.find_enemy(pig, false);
                if !self.me().is_awake || self.enemy().is_none() {
                    return 0;
                }
            }
            if self.collect_all(pig, deeds).is_err() {
                return 0;
            }
        }
        let clock = self.clock();
        let me = self.me_mut();
        me.thought_at = clock;
        me.count as i16
    }

    fn collect_all(&mut self, pig: ThingId, deeds: u32) -> Thought {
        let wants = |deed: u32| deeds & deed != 0;
        let inside = self.pig(pig).inside;
        if wants(deeds::RUN) {
            self.consider(pig, deeds::RUN, self.enemy(), Plan::NO_WEAPON, false)?;
        }
        let is_building = |kind: &Kind| matches!(kind, Kind::Building(_));
        if wants(deeds::ENTER_BUILDING) {
            self.consider_things(pig, deeds::ENTER_BUILDING, is_building, |id| Some(id) != inside, false)?;
        }
        if wants(deeds::LEAVE_BUILDING) && self.pig(pig).state == Pig::ABOARD[1] {
            let is_only_wish = deeds == deeds::LEAVE_BUILDING;
            self.consider_things(pig, deeds::LEAVE_BUILDING, is_building, |id| Some(id) == inside, is_only_wish)?;
        }
        if wants(deeds::BOARD_VEHICLE) {
            let is_whole = |kind: &Kind| matches!(kind, Kind::Vehicle(vehicle) if vehicle.sort < 5);
            self.consider_things(pig, deeds::BOARD_VEHICLE, is_whole, |id| Some(id) != inside, false)?;
        }
        if wants(deeds::LEAVE_VEHICLE) && self.pig(pig).state == Pig::ABOARD[0] {
            let is_only_wish = deeds == deeds::LEAVE_VEHICLE;
            let is_vehicle = |kind: &Kind| matches!(kind, Kind::Vehicle(_));
            self.consider_things(pig, deeds::LEAVE_VEHICLE, is_vehicle, |id| Some(id) == inside, is_only_wish)?;
        }
        if wants(deeds::FETCH_CRATE) && !self.is_aboard(pig) && self.pig(pig).load.0.len() < Load::ROOM {
            self.consider_crates(pig)?;
        }
        if wants(deeds::STRIKE) && !self.enemy_is_mine() {
            self.consider_strikes(pig)?;
        }
        if wants(deeds::LAST_SHOT) {
            self.consider_last_shots(pig)?;
        }
        if wants(deeds::SHOOT) && !self.enemy_is_mine() {
            self.consider_shots(pig)?;
        }
        if wants(deeds::HEAL) && matches!(self.pig(pig).rank, 11..=13) {
            self.consider_healing(pig)?;
        }
        if wants(deeds::CHASE) {
            for enemy in self.world.pigs.clone() {
                if !self.is_mine(enemy) {
                    self.consider(pig, deeds::CHASE, Some(enemy), Plan::NO_WEAPON, false)?;
                }
            }
        }
        if wants(deeds::SPECIAL) && !self.enemy_is_mine() {
            self.consider_specials(pig)?;
        }
        Ok(())
    }

    fn enemy_is_mine(&self) -> bool {
        self.enemy().is_some_and(|enemy| self.is_mine(enemy))
    }

    /// Puts one plan on the list if it is any good. The battle may go on meanwhile.
    fn consider(&mut self, pig: ThingId, deed: u32, target: Option<ThingId>, weapon: i32, is_only_wish: bool) -> Thought {
        let plan = Plan { deed, pig: Some(pig), target, weapon, ..Plan::NONE };
        self.judge(plan, is_only_wish);
        if self.me().is_awake { Ok(()) } else { Err(Disturbed) }
    }

    /// One plan for each thing of a kind, in the order they came.
    fn consider_things(
        &mut self,
        pig: ThingId,
        deed: u32,
        is_kind: impl Fn(&Kind) -> bool,
        is_wanted: impl Fn(ThingId) -> bool,
        is_only_wish: bool,
    ) -> Thought {
        let mut next = self.world.order.first().copied();
        while let Some(id) = next {
            if is_kind(&self.world.thing(id).kind) && is_wanted(id) {
                self.consider(pig, deed, Some(id), Plan::NO_WEAPON, is_only_wish)?;
            }
            next = after(&self.world.order, id);
        }
        Ok(())
    }

    fn consider_crates(&mut self, pig: ThingId) -> Thought {
        let mut next = self.world.pickups.first().copied();
        while let Some(id) = next {
            let thing = self.world.thing(id);
            let is_medal = matches!(&thing.kind, Kind::Pickup(pickup) if pickup.sort == crate::pickup::Sort::Medal);
            if thing.active && !is_medal {
                self.consider(pig, deeds::FETCH_CRATE, Some(id), Plan::NO_WEAPON, false)?;
            }
            next = after(&self.world.pickups, id);
        }
        Ok(())
    }

    /// The things a pig carries, or its vehicle or building. Each is looked up anew, as the load may change meanwhile.
    fn item(&self, holder: ThingId, number: usize) -> Option<Item> {
        self.load(holder).0.get(number).copied()
    }

    /// What a pig, vehicle or building carries. One that is gone meanwhile carries nothing.
    pub fn load(&self, holder: ThingId) -> &Load {
        static EMPTY: Load = Load(Vec::new());
        if !self.world.exists(holder) {
            return &EMPTY;
        }
        match &self.world.thing(holder).kind {
            Kind::Pig(pig) => &pig.load,
            Kind::Vehicle(vehicle) => &vehicle.load,
            Kind::Building(building) => &building.load,
            _ => &EMPTY,
        }
    }

    /// One plan for each weapon that fits, against the enemy. `has_any`: only weapons that are not used up.
    fn consider_weapons(&mut self, pig: ThingId, holder: ThingId, deed: u32, has_any: bool, fits: impl Fn(&Self, i32) -> bool) -> Thought {
        for number in 0..self.load(holder).0.len() {
            let Some(item) = self.item(holder, number) else { break };
            if (item.count != 0 || !has_any) && fits(self, item.weapon) {
                self.consider(pig, deed, self.enemy(), item.weapon, false)?;
            }
        }
        Ok(())
    }

    fn consider_strikes(&mut self, pig: ThingId) -> Thought {
        if self.pig(pig).state == Pig::ABOARD[0] {
            return self.consider(pig, deeds::STRIKE, self.enemy(), RUN_OVER, false);
        }
        if self.pig(pig).state == Pig::ABOARD[1] {
            return Ok(());
        }
        let is_in_the_open = |me: &Self| me.enemy().is_some_and(|enemy| !me.is_aboard(enemy));
        self.consider_weapons(pig, pig, deeds::STRIKE, true, |me, weapon| matches!(weapon, 1..=5) && is_in_the_open(me))
    }

    /// The shell a pig sits in, or the pig itself: who has the weapons it can fire.
    fn gunner(&self, pig: ThingId) -> ThingId {
        crate::pig::seat(self.world, pig).unwrap_or(pig)
    }

    fn consider_shots(&mut self, pig: ThingId) -> Thought {
        let holder = self.gunner(pig);
        self.consider_weapons(pig, holder, deeds::SHOOT, true, |_, weapon| holder != pig || matches!(weapon, 6..=0x20))
    }

    /// Even with weapons that are used up.
    fn consider_last_shots(&mut self, pig: ThingId) -> Thought {
        if self.enemy_is_mine() {
            return self.consider_weapons(pig, pig, deeds::LAST_SHOT, true, |_, weapon| MEDICINES.contains(&weapon));
        }
        let holder = self.gunner(pig);
        self.consider_weapons(pig, holder, deeds::LAST_SHOT, false, |_, weapon| holder != pig || matches!(weapon, 6..=0x20))
    }

    /// For a medic with a hurt friend. Itself it can only heal with gas.
    fn consider_healing(&mut self, pig: ThingId) -> Thought {
        self.consider_weapons(pig, pig, deeds::HEAL, true, |me, weapon| {
            let is_hurt = |friend: &ThingId| me.is_mine(*friend) && me.world.thing(*friend).health != me.pig(*friend).most_health;
            MEDICINES.contains(&weapon) && me.enemy().filter(is_hurt).is_some_and(|friend| friend != pig || weapon == 0x21)
        })
    }

    fn consider_specials(&mut self, pig: ThingId) -> Thought {
        let is_aboard = self.is_aboard(pig);
        self.consider_weapons(pig, pig, deeds::SPECIAL, true, |_, weapon| match weapon {
            0x39..=0x3b => true,
            0x22..=0x26 | 0x32 | 0x33 => !is_aboard,
            _ => false,
        })
    }

    /// How many more of the enemy's pigs than of its own stand near a pig, that one included, and 1000 points for each. A
    /// lobbed weapon is aimed at the middle of them. For other weapons the points do not count. `None`: it was disturbed.
    ///
    /// `is_against_them`: with `false` its own pigs are the good ones. The original asks that way nowhere, not even for
    /// healing.
    pub fn count_around(&mut self, centre: ThingId, score: &mut i32, plan: &mut Plan, is_against_them: bool) -> Option<i32> {
        const NEAR: i32 = 0x600;
        let before = *score;
        let ([mut x, mut z], mut good, mut bad) = (self.spot_of(centre), 1, 0);
        let mut next = self.world.pigs.first().copied();
        while let Some(id) = next {
            if id != centre && self.pig(id).state != Pig::GONE {
                if self.distance(centre, id) < NEAR {
                    if self.is_mine(id) == is_against_them {
                        bad += 1;
                        *score -= 1000;
                    } else {
                        let [at_x, at_z] = self.spot_of(id);
                        (x, z, good) = (x + at_x, z + at_z, good + 1);
                        *score += 1000;
                    }
                }
                if !self.rest(false) || !self.world.exists(centre) {
                    return None;
                }
            }
            next = after(&self.world.pigs, id);
        }
        if !is_lobbed(plan.weapon) {
            *score = before;
        } else if good > 1 {
            plan.put_spot([x / good, z / good]);
        }
        Some(good - bad)
    }

    /// Whether a target stands beside something it could be pushed into, with points for that. Spies and heroes swim.
    pub fn is_beside_danger(&self, target: ThingId, score: &mut i32, plan: &mut Plan) -> bool {
        let pig = self.pig(target);
        if !pig.on_ground || pig.rank == Pig::SPY || pig.rank >= 14 {
            return false;
        }
        let Some((side, far)) = nearest_danger(self.world, target) else { return false };
        *score += (4 - far) * if plan.weapon < 6 { 200 } else { 525 };
        plan.flags = Plan::BESIDE_DANGER;
        plan.spot = (side as u32) << 16 | far as u32;
        true
    }
}
