//! Where a pig of the computer walks, and how it gets there. As no way is ever found ([`crate::paths`]), nearly every walk of
//! the original ends before its first step, and the pig fires from where it stands.

use crate::angles::{along, distance, heading_and_rise};
use crate::computer::{deeds, is_lobbed, moves, Answer, Computer, Thinker, SIDES};
use crate::computer_plan::{is_free, is_inside, tile_of};
use crate::ground::Ground;
use crate::math::{short, whole};
use crate::paths::{Wanted, Way};
use crate::thing::Kind;
use crate::world::ThingId;

/// Nobody is sent beyond this.
const BORDER: i32 = 0x2dff;
/// Nearer than this there is no need to walk.
const CLOSE: i32 = 0x1000;
/// Turns of a way that is looked for first, and of a simpler one if there is none.
const TURNS: i32 = 4;
const FEWER_TURNS: i32 = 3;

/// The height of the corner of a tile, in half units.
fn corner_height(ground: &Ground, [x, z]: [i32; 2]) -> i32 {
    i32::from(ground.heights[((0x3f - z) * 0x40 + x) as usize])
}

/// In which direction the highest tile lies one can stand on, two tiles away and up to `reach` more, and how far.
pub fn highest_side(ground: &Ground, from: [i32; 2], reach: i32) -> Option<(usize, i32)> {
    let [x, z] = tile_of(from);
    let (mut found, mut highest) = (None, 0);
    for (side, by) in SIDES.iter().enumerate() {
        for far in 2..reach + 2 {
            let tile = [x + by[0] * far, z + by[1] * far];
            if is_inside(tile) && is_free(ground, tile) && corner_height(ground, tile) > highest {
                highest = corner_height(ground, tile);
                found = Some((side, far));
            }
        }
    }
    found
}

/// Goes uphill tile by tile. The top, or nothing when it is more than so many tiles away.
pub fn climb(ground: &Ground, from: [i32; 2], most: i32) -> Option<[i32; 2]> {
    let ([mut x, mut z], mut highest) = (tile_of(from), 0);
    for _ in 0..most {
        let mut higher = None;
        for by in SIDES.iter().step_by(2) {
            let tile = [x + by[0], z + by[1]];
            if is_inside(tile) && is_free(ground, tile) && corner_height(ground, tile) > highest {
                highest = corner_height(ground, tile);
                higher = Some(tile);
            }
        }
        let Some(tile) = higher else { return Some([x, z].map(|v| (v - 0x20) * 0x200)) };
        [x, z] = tile;
    }
    None
}

/// The key that turns a pig the shorter way, if it is off by so much.
pub fn turn_key(off: i32) -> u32 {
    match off {
        ..-0x800 => moves::TURN_DOWN,
        -0x800..0 => moves::TURN_UP,
        0..=0x800 => moves::TURN_DOWN,
        _ => moves::TURN_UP,
    }
}

impl Thinker<'_> {
    /// How far a pig looks past a place: angles grow with [`moves::TURN_UP`].
    fn off_course(&self, pig: ThingId, place: [i16; 3]) -> i32 {
        let [heading, _] = heading_and_rise(self.place(pig), place);
        self.world.thing(pig).angles()[1] - heading
    }

    /// The key that turns the pig of a plan to a thing, or to the enemy; 0 when it looks there.
    pub fn turn_to(&self, at: usize, thing: Option<ThingId>) -> u32 {
        const GOOD: i32 = 0x20;
        let (Some(pig), Some(thing)) = (self.plan(at).pig, thing.or(self.enemy())) else { return 0 };
        let off = self.off_course(pig, self.place(thing));
        if off.abs() <= GOOD { 0 } else { turn_key(off) }
    }

    fn make_way(&mut self) {
        if self.me().way.is_none() {
            let pig = self.own_pig();
            let from = crate::paths::start(self.world, pig);
            let way = Way::new(self.world, pig, from);
            self.me_mut().way = Some(way);
        }
    }

    /// Looks for a way to a place, drawn in from the borders of the map.
    pub fn seek(&mut self, to: [i32; 2], except: Option<ThingId>, most_turns: i32, is_reachable: bool) -> bool {
        self.make_way();
        let Some(mut way) = self.me_mut().way.take() else { return false };
        let to = to.map(|v| v.clamp(-BORDER, BORDER) + 0x4000);
        let outside = &mut *self.outside;
        let is_found = way.seek(self.world, Wanted { to, except, most_turns, is_reachable }, &mut |world| outside.time_passes(world));
        self.me_mut().way = Some(way);
        is_found
    }

    /// First with more turns, to a place that is known to be open; then with fewer to any place.
    fn seek_twice(&mut self, to: [i32; 2], except: Option<ThingId>) -> bool {
        self.seek(to, except, TURNS, true) || self.seek(to, except, FEWER_TURNS, false)
    }

    /// The place the search got nearest from. Nobody sees that it is the corner of the map when there was no search.
    fn put_place_to_nearest(&mut self) {
        let me = self.me_mut();
        if let Some(way) = &me.way {
            let [x, z] = way.nearest.map(|v| (v as i16).wrapping_sub(0x4000));
            (me.place[0], me.place[2]) = (x, z);
        }
    }

    fn lose_way(&mut self) {
        if let Some(way) = &mut self.me_mut().way {
            way.is_found = false;
        }
    }

    /// Moves the stick for one step on the way to a place. `tolerance`: that near is near enough.
    pub fn walk_to(&mut self, pig: ThingId, to: [i32; 2], tolerance: i32) -> Answer {
        if self.me().way_turn < 0 {
            return Answer::Arrived;
        }
        self.make_way();
        if !self.me().way.is_some_and(|way| way.is_found) {
            if !self.seek(to, self.me().goal, TURNS, true) {
                return if self.rest(true) { Answer::Impossible } else { Answer::NOTHING };
            }
            let me = self.me_mut();
            me.way_turn = me.way.map_or(0, |way| way.turns);
            me.way_left = i32::MAX;
            self.world.computers.stalls = 0;
        }
        if self.me().was_moved {
            let me = self.me_mut();
            (me.enemy_place, me.was_moved) = (Computer::NO_PLACE, false);
            return self.replan(pig, deeds::AGAIN);
        }
        let own = self.own_pig();
        if self.world.thing(own).body.moving {
            self.me_mut().was_moved = true;
            return Answer::NOTHING;
        }
        self.steer(own, tolerance)
    }

    /// To the next turn of the way.
    fn steer(&mut self, own: ThingId, tolerance: i32) -> Answer {
        const THERE: i32 = 0x10;
        const MOST_STALLS: i32 = 5;
        let level = |[x, z]: [i16; 2]| [x, 0, z];
        let [x, _, z] = self.place(own);
        let from = level([x, z]);
        let next = level(self.world.computers.ways.turn(self.me().way_turn));
        let far = distance(from, next);
        let left = far - tolerance;
        if left < THERE {
            self.world.computers.stalls = 0;
            let me = self.me_mut();
            (me.way_left, me.stick) = (i32::MAX, 0);
            me.way_turn -= 1;
            if me.way_turn < 0 {
                return Answer::Arrived;
            }
        }
        let [heading, _] = heading_and_rise(from, next);
        let off = self.world.thing(own).angles()[1] - heading;
        let me = self.me_mut();
        if off.abs() > 0x80 {
            // All the way to the side.
            me.stick = if (-0x800..0).contains(&off) || off > 0x800 { 0x80 } else { 0x7f };
            return Answer::NOTHING;
        }
        if off.abs() > 4 {
            me.stick = off as u32 & 0xff;
        }
        if off.abs() > 0x40 || left < 0x40 && off.abs() > 0x20 {
            return Answer::NOTHING;
        }
        let speed = i32::from(me.speed);
        me.stick |= ((0xff - left.min(speed) * 0x7f / speed) << 8) as u32;
        if far < me.way_left {
            me.way_left = far;
            return Answer::NOTHING;
        }
        let stalls = &mut self.world.computers.stalls;
        if *stalls >= MOST_STALLS {
            *stalls = 0;
            return Answer::Arrived;
        }
        *stalls += 1;
        self.me_mut().way_left = i32::MAX;
        Answer::NOTHING
    }

    /// Gets nearer, away or higher, whatever suits the pig, and then looks at a thing or the enemy. This is done once for
    /// each list of plans.
    pub fn approach(&mut self, at: usize, thing: Option<ThingId>) -> Answer {
        let Some(pig) = self.plan(at).pig else { return Answer::Arrived };
        if !self.pig(pig).on_ground && self.me().failed.deed == deeds::LEAVE_BUILDING {
            return Answer::Keys(moves::FORWARD);
        }
        if self.pig(pig).state == 4 {
            self.me_mut().has_walked = true;
            return Answer::Arrived;
        }
        self.make_way();
        if !self.me().has_place {
            self.choose_place(at, pig);
            if !self.me().has_place {
                return Answer::Arrived;
            }
        }
        let [x, _, z] = self.me().place;
        let key = match self.walk_to(pig, [x, z].map(i32::from), 1) {
            Answer::Arrived => self.turn_to(at, thing),
            Answer::Impossible => 0,
            keys => return keys,
        };
        if key != 0 {
            return Answer::Keys(key);
        }
        let me = self.me_mut();
        (me.has_place, me.has_walked) = (false, true);
        self.restart_way();
        Answer::Arrived
    }

    fn choose_place(&mut self, at: usize, pig: ThingId) {
        let plan = self.plan(at);
        let has_place = self.wander(pig);
        let goes_home = self.goes_home(pig);
        let me = self.me_mut();
        (me.has_place, me.goes_home) = (has_place || goes_home, goes_home);
        let Some(enemy) = self.enemy().filter(|_| !self.me().has_place) else { return };
        let found = if self.distance(pig, enemy) < CLOSE {
            if plan.deed != deeds::SHOOT || !is_lobbed(plan.weapon) {
                return;
            }
            self.step_away(at, enemy)
        } else {
            self.choose_by_rank(at, pig, enemy)
        };
        self.me_mut().has_place = found;
    }

    /// The first times each rank does what suits it; against an enemy it has tried before it changes between wandering and
    /// going straight there.
    fn choose_by_rank(&mut self, at: usize, pig: ThingId, enemy: ThingId) -> bool {
        const HEALTHY: i32 = 50;
        let own = self.own_pig();
        let (tries, tried) = (self.pig(own).tries, self.pig(own).tried);
        let (rank, state) = (self.pig(pig).rank, self.pig(pig).state);
        let is_new = tries == 0 || tried != Some(enemy) || matches!(rank, 11..=13);
        if !is_new || state == 3 {
            let found = if tries & 1 == 0 { self.wander(pig) } else { self.go_near(at, pig) };
            crate::pig::pig_mut(self.world, own).tries += 1;
            return found;
        }
        if self.me().rethinks & 1 != 0 {
            return self.wander(pig);
        }
        let heals = matches!(self.plan(at).weapon, 0x34 | 0x11 | 0x21);
        match rank {
            0..=7 => self.go_near(at, pig),
            8..=10 => self.go_up(pig),
            11..=13 if heals => self.go_near(at, pig),
            14..=16 if self.world.thing(pig).health / 128 >= HEALTHY => self.go_near(at, pig),
            11..=16 => self.wander(pig),
            _ => false,
        }
    }

    /// Two thirds of the way to a place, on the way that was found.
    fn put_place_on_way(&mut self, to: [i32; 2], from: [i32; 2]) {
        let Some(way) = self.me().way else { return };
        if !way.is_found {
            return self.put_place_to_nearest();
        }
        let [x, z] = if way.turns == 1 {
            self.me_mut().way_turn = 1;
            [0, 1].map(|i| (to[i] as i16).wrapping_sub(short(((to[i] - from[i]) * 2) as f32 * 0.333_333_34)))
        } else {
            let turn = way.turns * 2 / 3;
            self.me_mut().way_turn = turn;
            self.world.computers.ways.turn(turn)
        };
        let me = self.me_mut();
        (me.place[0], me.place[2]) = (x, z);
    }

    /// Nearer to the target.
    pub fn go_near(&mut self, at: usize, pig: ThingId) -> bool {
        let Some(target) = self.plan(at).target.filter(|&target| self.world.exists(target)) else { return false };
        let (from, to) = (self.spot_of(pig), self.spot_of(target));
        if self.distance(pig, target) < CLOSE {
            return false;
        }
        self.me_mut().goal = Some(target);
        self.seek_twice(to, Some(target));
        self.put_place_on_way(to, from);
        self.lose_way();
        true
    }

    /// Far enough from the enemy to throw something at it.
    pub fn step_away(&mut self, at: usize, enemy: ThingId) -> bool {
        const REACH: i32 = 0xe00;
        const LONG_REACH: i32 = 0x1400;
        let plan = self.plan(at);
        let (Some(pig), Some(target)) = (plan.pig, plan.target) else { return false };
        let reach = if plan.weapon == 0x1f || self.pig(pig).state == 3 { LONG_REACH } else { REACH };
        let Some(side) = self.free_side(target, reach) else { return false };
        let ([x, z], from) = (self.spot_of(enemy), self.spot_of(pig));
        let to = [(x, side[0]), (z, side[1])].map(|(v, by)| i32::from((v + by * 0x1000) as i16).clamp(-BORDER, BORDER));
        self.seek_twice(to, None);
        self.put_place_on_way(to, from);
        self.lose_way();
        true
    }

    /// One of the sides of a thing where there is free ground at a distance, by chance.
    pub fn free_side(&mut self, thing: ThingId, reach: i32) -> Option<[i32; 2]> {
        let [x, z] = self.spot_of(thing);
        let ground = &self.world.ground;
        let is_open = |side: &[i32; 2]| {
            let tile = tile_of([side[0] * reach + x, side[1] * reach + z]);
            is_inside(tile) && is_free(ground, tile)
        };
        let sides: Vec<[i32; 2]> = SIDES.into_iter().filter(is_open).collect();
        if sides.is_empty() {
            return None;
        }
        Some(sides[self.world.random.below(sides.len() as i32) as usize])
    }

    /// To a high place, where scouts and snipers like to be.
    pub fn go_up(&mut self, pig: ThingId) -> bool {
        const REACH: i32 = 5;
        const MOST: i32 = 8;
        const NEAR: i32 = 0x600;
        let place = self.place(pig);
        self.me_mut().place = place;
        let ground = &self.world.ground;
        let mut high = place;
        let spot = |[x, _, z]: [i16; 3]| [x, z].map(i32::from);
        if let Some((side, far)) = highest_side(ground, spot(place), REACH) {
            // One tile farther than where it is highest.
            let by = SIDES[side].map(|v| (v * (far + 1) * 0x200) as i16);
            (high[0], high[2]) = (high[0].wrapping_add(by[0]), high[2].wrapping_add(by[1]));
            high[1] = ground.height(high[0], high[2]) as i16;
        }
        if let Some([x, z]) = climb(ground, spot(high), MOST) {
            let [x, z] = [x, z].map(|v| v as i16);
            self.me_mut().place = [x, self.world.ground.height(x, z) as i16, z];
        }
        if distance(high, self.me().place) < NEAR {
            self.me_mut().place = high;
            return true;
        }
        let (to, goal) = (spot(self.me().place), self.me().goal);
        if !self.seek_twice(to, goal) {
            self.put_place_to_nearest();
        }
        true
    }

    /// Somewhere to the side of where it aimed last, the farther to the side the more often it has thought anew.
    pub fn wander(&mut self, pig: ThingId) -> bool {
        let round = self.me().rethinks % 7;
        let mut aside = ((round + 2) * 0x80).min(0x400);
        if self.world.random.draw() & 1 == 0 {
            aside = -aside;
        }
        let length = ((8 - round) * 3).max(5) << 9;
        let heading = i32::from(self.me().heading as i16) + aside;
        // It goes on by two thirds of that until it stands on free ground, or at the border.
        let step = along(length, heading & 0xfff).map(|v| short((f64::from(v) * -0.666_666_666_666_666_6) as f32));
        let mut spot = self.spot_of(pig).map(|v| v as i16);
        loop {
            let mut is_at_border = false;
            for (v, by) in spot.iter_mut().zip(step) {
                *v = v.wrapping_sub(by);
                if i32::from(*v).abs() > BORDER {
                    *v = i32::from(*v).clamp(-BORDER, BORDER) as i16;
                    is_at_border = true;
                }
            }
            if is_at_border || is_free(&self.world.ground, tile_of(spot.map(i32::from))) {
                break;
            }
        }
        let me = self.me_mut();
        (me.place[0], me.place[2]) = (spot[0], spot[1]);
        let goal = me.goal;
        let is_found = self.seek_twice(spot.map(i32::from), goal);
        if !is_found {
            self.put_place_to_nearest();
        }
        self.lose_way();
        let own = self.own_pig();
        crate::pig::pig_mut(self.world, own).tries = 1;
        is_found
    }

    /// A pig with a post goes back to it when it is weak. Only between two sides.
    pub fn goes_home(&mut self, id: ThingId) -> bool {
        if self.world.battle.sides > 1 {
            return false;
        }
        let turn = self.world.battle.turn;
        let health = self.world.thing(id).health;
        let pig = self.pig(id);
        let part = (health / 128) as f32 / (pig.most_health / 128) as f32;
        let post = pig.guards.map(|guard| guard.tile);
        let from_turn = i32::from(pig.goes_home_from);
        let goes = match from_turn {
            0 => pig.turns == 0,
            _ if f64::from(part) < 0.3 => true,
            _ => from_turn > 0 && turn >= from_turn && part < 0.5,
        };
        if let Some([x, z]) = post {
            let [x, z] = [x, z].map(|v| ((i32::from(v) - 0x20) * 0x200) as i16);
            let me = self.me_mut();
            (me.place[0], me.place[2]) = (x, z);
        }
        if !goes {
            return false;
        }
        let pig = crate::pig::pig_mut(self.world, id);
        (pig.goes_home_from, pig.turns) = (0, -1);
        let [x, _, z] = self.me().place;
        self.seek([x, z].map(i32::from), None, TURNS, true)
    }

    /// A building is not far away.
    pub fn has_building_near(&self, pig: ThingId) -> bool {
        const NEAR: i32 = 0x600;
        let is_building = |id: ThingId| matches!(self.world.thing(id).kind, Kind::Building(_));
        self.world.order.iter().any(|&id| is_building(id) && self.distance(pig, id) <= NEAR)
    }

    /// Away from what it stands in front of, to the side if there is something behind it. `anyway`: also from a tile it
    /// should not be on; otherwise it thinks of something to strike with there.
    pub fn step_back(&mut self, anyway: bool) -> Answer {
        const BEHIND: i32 = 0x300;
        let own = self.own_pig();
        let [x, z] = self.spot_of(own);
        if !anyway && !is_free(&self.world.ground, tile_of([x, z])) {
            return self.replan(own, deeds::STRIKE);
        }
        let looks = self.world.thing(own).angles()[1];
        let [by_x, by_z] = along(BEHIND, looks - 0x800);
        let is_free = is_free(&self.world.ground, tile_of([x + by_x, z + by_z]));
        Answer::Keys(if is_free { moves::BACK } else { moves::BACK | self.me().sidestep })
    }

    pub fn whole_radius(&self, id: ThingId) -> i32 {
        i32::from(whole(self.world.thing(id).body.shape.radius()) as u16)
    }
}
