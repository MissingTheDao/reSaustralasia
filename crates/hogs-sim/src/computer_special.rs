//! The computer's special deeds: it lays mines, picks pockets, flies with a rocket pack and calls planes.

use crate::angles::{distance, heading_and_rise};
use crate::computer::{deeds, moves, Answer, Plan, Thinker};
use crate::stage::State;
use crate::world::ThingId;

/// How near it goes for something it does with its hands.
const AT_HAND: i32 = 340;
const ROCKET_PACK: i32 = 0x32;
/// A rocket that is sent over the map, and a machine that is steered down to the ground.
const GUIDED_ROCKET: i32 = 0x22;
const STEERED_FALL: i32 = 0x39;
const LAST_DEED: i32 = 0x33;

/// The square of the distance of two places on the map.
fn square([x, _, z]: [i16; 3], [to_x, _, to_z]: [i16; 3]) -> i32 {
    let (x, z) = (i32::from(to_x) - i32::from(x), i32::from(to_z) - i32::from(z));
    x.wrapping_pow(2).wrapping_add(z.wrapping_pow(2))
}

/// The way a plane has to come so that it flies the longest way over the map, as an angle.
fn approach_of([x, _, z]: [i16; 3]) -> i32 {
    const HALF: i32 = 0x4000;
    let (x, z) = (i32::from(x) + HALF, i32::from(z) + HALF);
    match (x < HALF, z < HALF) {
        (true, true) => if z <= x { 0x800 } else { 0xc00 },
        (true, false) => if 2 * HALF - z <= x { 0 } else { 0xc00 },
        (false, true) => if z <= 2 * HALF - x { 0x800 } else { 0x400 },
        (false, false) => if x <= z { 0 } else { 0x400 },
    }
}

impl Thinker<'_> {
    pub fn act_specially(&mut self, at: usize, target: ThingId) -> Answer {
        match self.plan(at).weapon {
            GUIDED_ROCKET | STEERED_FALL..=0x3b => self.call_from_above(at, target),
            0x23..=0x26 => self.use_hands(at, target),
            ROCKET_PACK => self.fly(at, target),
            LAST_DEED => self.do_last_deed(at, target),
            _ => Answer::NOTHING,
        }
    }

    /// The place a plan is about, on the ground if it is not a thing.
    fn spot_or_target(&self, at: usize, target: ThingId) -> [i16; 3] {
        let plan = self.plan(at);
        if plan.has(Plan::AT_SPOT) { self.on_ground(plan) } else { self.place(target) }
    }

    fn on_ground(&self, plan: Plan) -> [i16; 3] {
        let [x, z] = plan.spot().map(|v| v as i16);
        [x, self.world.ground.height(x, z) as i16, z]
    }

    /// Goes into the middle of the enemies and blows itself up.
    pub fn do_last_deed(&mut self, at: usize, target: ThingId) -> Answer {
        let plan = self.plan(at);
        let Some(pig) = plan.pig else { return Answer::NOTHING };
        self.me_mut().goal = Some(target);
        let to = if plan.has(Plan::AT_SPOT) { plan.spot() } else { self.spot_of(target) };
        let answer = self.walk_to(pig, to, AT_HAND);
        if answer != Answer::Arrived || self.me().stick != 0 {
            return answer;
        }
        self.use_and_end(plan.weapon).unwrap_or(Answer::NOTHING)
    }

    /// Lays something at the enemy's feet or robs it, and then gets away from there.
    pub fn use_hands(&mut self, at: usize, target: ThingId) -> Answer {
        const MINE: i32 = 0x23;
        let plan = self.plan(at);
        let Some(pig) = plan.pig else { return Answer::NOTHING };
        self.me_mut().goal = Some(target);
        let to = self.spot_or_target(at, target);
        let spot = [to[0], to[2]].map(i32::from);
        if plan.has(Plan::DETOUR) {
            return self.walk_around(at, pig, spot, AT_HAND);
        }
        let answer = if plan.has(Plan::RETREAT) { self.retreat(pig, to) } else { self.walk_to(pig, spot, AT_HAND) };
        if answer != Answer::Arrived || self.me().stick != 0 {
            return answer;
        }
        if self.me().phase != 0 {
            if plan.weapon != MINE {
                return answer;
            }
            // Two mines: it lets the key go in between.
            if self.me().phase == 1 {
                self.me_mut().phase = 2;
                return Answer::NOTHING;
            }
            if self.me().phase > 1 {
                self.plan_mut(at).flags = Plan::RETREAT;
            }
            return Answer::Keys(moves::ACTION);
        }
        if self.swims(self.own_pig()) {
            return self.get_out_of_water();
        }
        if self.me().leaves_water {
            let key = self.turn_to(at, None);
            if key == 0 {
                let me = self.me_mut();
                (me.leaves_water, me.has_aimed) = (false, false);
            }
            return Answer::Keys(key);
        }
        if let Some(answer) = self.change_weapon(plan.weapon) {
            return answer;
        }
        if !self.is_ready() || self.world.stage.state == State::Waits {
            return answer;
        }
        self.me_mut().phase += 1;
        self.plan_mut(at).flags = Plan::RETREAT;
        Answer::Keys(moves::ACTION)
    }

    /// Steps back until it is far enough away, and looks for another enemy.
    fn retreat(&mut self, pig: ThingId, from: [i16; 3]) -> Answer {
        const FAR: i32 = 0xc00;
        if distance(self.place(pig), from) < FAR {
            return self.step_back(true);
        }
        if self.world.stage.is_held {
            return Answer::NOTHING;
        }
        let own = self.own_pig();
        self.me_mut().spared = self.me().enemy;
        self.find_enemy(own, true);
        self.replan(own, deeds::AGAIN);
        // The original gives back the address of the plan as if it were keys. No key is the only answer that means something.
        Answer::NOTHING
    }

    /// Moves the view from above over the target and lets something come down there.
    pub fn call_from_above(&mut self, at: usize, target: ThingId) -> Answer {
        const NEAR: i32 = 0x200;
        const WAITS_FOR: u32 = 0x65;
        let plan = self.plan(at);
        let Some(pig) = plan.pig else { return Answer::NOTHING };
        let to = self.spot_or_target(at, target);
        if self.me().is_charging {
            return match plan.weapon {
                GUIDED_ROCKET => self.launch_rocket(pig, to),
                STEERED_FALL => Answer::Keys(self.steer_to(pig, to)),
                _ => Answer::NOTHING,
            };
        }
        if let Some(answer) = self.change_weapon(plan.weapon) {
            return answer;
        }
        let seen = self.outside.viewed_place(self.world);
        if square(seen, to) <= NEAR {
            if plan.weapon != GUIDED_ROCKET {
                if let Some(key) = self.turn_plane(approach_of(to)) {
                    return Answer::Keys(key);
                }
            }
            let Some(since) = self.me().aimed_since else {
                self.me_mut().aimed_since = Some(self.clock());
                self.move_view_to(seen, to);
                return Answer::NOTHING;
            };
            if !self.has_passed(since, WAITS_FOR) {
                return Answer::NOTHING;
            }
            let me = self.me_mut();
            (me.aimed_since, me.is_charging) = (None, true);
            return Answer::Keys(moves::ACTION);
        }
        self.move_view_to(seen, to);
        Answer::NOTHING
    }

    /// The key that turns the way the plane comes, the shorter way round.
    fn turn_plane(&self, wanted: i32) -> Option<u32> {
        match i32::from(self.world.stage.climb as u16) - wanted {
            0 => None,
            ..-0x800 | 1..=0x800 => Some(moves::AIM_DOWN),
            _ => Some(moves::AIM_UP),
        }
    }

    /// Half a tile in a step at most.
    fn move_view_to(&mut self, seen: [i16; 3], to: [i16; 3]) {
        const STEP: i32 = 0x100;
        let by = [0, 2].map(|i| (i32::from(to[i]) - i32::from(seen[i])).clamp(-STEP, STEP) as i16);
        if by != [0, 0] {
            self.outside.move_view(self.world, by);
        }
    }

    /// Always at the same height; how far it flies is a matter of its strength.
    fn launch_rocket(&mut self, pig: ThingId, to: [i16; 3]) -> Answer {
        const RISE: i16 = 0x6d6;
        const WAITS_FOR: u32 = 100;
        self.me_mut().rise = RISE;
        let off = ((self.rise_of(pig) & 0xffff) + 0x400 & 0xfff) - i32::from(RISE);
        if let Some(key) = Self::raise_key(off) {
            return Answer::Keys(key);
        }
        let clock = self.clock();
        let since = *self.me_mut().aimed_since.get_or_insert(clock);
        if !self.has_passed(since, WAITS_FOR) {
            return Answer::NOTHING;
        }
        self.me_mut().strength = ((distance(self.place(pig), to) >> 1) as u16).min(0xfff);
        if self.is_strong_enough() || !self.is_ready() { Answer::NOTHING } else { Answer::Keys(moves::ACTION) }
    }

    /// The keys that steer something that falls: it goes where it is pushed, whichever way it looks.
    pub fn steer_to(&self, pig: ThingId, to: [i16; 3]) -> u32 {
        const THERE: i32 = 0x1000;
        let from = self.place(pig);
        if square(from, to) <= THERE {
            return 0;
        }
        let [heading, _] = heading_and_rise(from, to);
        match heading - self.world.thing(pig).angles()[1] & 0xfff {
            0..=0x200 => moves::FORWARD,
            0x201..=0x600 => moves::TURN_UP,
            0x601..=0xa00 => moves::BACK,
            0xa01..=0xe00 => moves::TURN_DOWN,
            _ => moves::FORWARD,
        }
    }

    /// With the rocket pack: starts, goes down when it is over the place, and looks at what is there.
    pub fn fly(&mut self, at: usize, target: ThingId) -> Answer {
        const NEAR: i32 = 20;
        const HALF_UP: i16 = 0x200;
        /// The way the camera follows a flight, by the original's number.
        const FLIGHT: i32 = 10;
        let plan = self.plan(at);
        let Some(pig) = plan.pig else { return Answer::NOTHING };
        if !self.me().is_at_start && !self.me().goal_is_gone {
            self.me_mut().goal = Some(target);
            match self.walk_to(pig, plan.spot(), NEAR) {
                Answer::Impossible => {}
                Answer::Arrived => {
                    self.me_mut().is_at_start = true;
                    return Answer::Impossible;
                }
                keys => return keys,
            }
        }
        self.me_mut().is_at_start = true;
        let (from, to) = (self.place(pig), self.on_ground(plan));
        if self.me().phase == 0 {
            let [heading, _] = heading_and_rise(from, to);
            let me = self.me_mut();
            (me.height, me.heading, me.rise) = (i32::from(from[1]), heading as u16, HALF_UP);
            (me.strength, me.mistake) = (0, 1);
            if me.has_flown {
                return Answer::Impossible;
            }
            let answer = self.fire(at);
            if answer == Answer::Keys(moves::ACTION) {
                let me = self.me_mut();
                (me.phase, me.has_flown) = (1, true);
            }
            return answer;
        }
        if self.me().flies_since.is_none() && self.world.camera.mode == FLIGHT {
            self.me_mut().flies_since = Some(self.clock());
        }
        if self.me().phase < 2 {
            return self.cut_engine(from, to);
        }
        if self.pig(pig).state != 0 {
            return Answer::Keys(self.steer_to(pig, to));
        }
        if self.world.stage.weapon == ROCKET_PACK {
            self.me_mut().phase = 0;
            return Answer::NOTHING;
        }
        let new = self.new_weapon(pig);
        let me = self.me_mut();
        (me.way, me.new_weapon) = (None, new);
        self.replan(pig, deeds::SHOOT | deeds::STRIKE | deeds::FETCH_CRATE | deeds::ENTER_BUILDING)
    }

    /// Goes down when it is near, or gets farther away, or sinks to the ground, but not in the first second.
    fn cut_engine(&mut self, from: [i16; 3], to: [i16; 3]) -> Answer {
        const NEAR: i32 = 0x4_0000;
        const LOW: i32 = 0x600;
        let square = square(from, to);
        let height = i32::from(from[1]);
        let ground = i32::from(self.world.ground.height(from[0], from[2]) as i16);
        let since = self.me().flies_since.unwrap_or(-1);
        let has_time = self.clock().wrapping_sub(since) > 100;
        let me = self.me_mut();
        let is_over = square > me.distance || square <= NEAR;
        let sinks = height < ground + LOW && height < me.height;
        me.distance = square;
        if (is_over || sinks) && has_time {
            me.phase += 1;
            return Answer::Keys(moves::ACTION);
        }
        me.height = height;
        Answer::NOTHING
    }
}
