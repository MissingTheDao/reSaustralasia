//! Trial shots: the computer fires real ammunition that nobody sees, looks where it comes down, and aims better, until it
//! hits. The rest of the battle stands still meanwhile and never hears of it, but for what is told at [`try_shot`].

use crate::ammunition::{self, Launch, State, Trigger};
use crate::angles::STEPS;
use crate::computer::{Solution, Trial};
use crate::contact::Search;
use crate::math::{short, whole};
use crate::physics;
use crate::pig::{pig_mut, Pig};
use crate::thing::Kind;
use crate::world::{ThingId, World};

/// The whole strength of a shot.
const FULL: u16 = 0xfff;

/// So near to the target counts as a hit, squared.
const NEAR: i32 = 0x100 * 0x100;

/// Flies in a straight line, so that it is aimed at the target itself.
fn is_straight(sort: usize) -> bool {
    matches!(sort, 0xc..=0x14 | 0x17 | 0x22 | 0x24 | 0x2c..=0x2e | 0x36)
}

/// Is set off by hand and lets others fall from where it is: it has to come down well above the target.
fn bursts_above(sort: usize) -> bool {
    matches!(sort, 0 | 1 | 4 | 5 | 7 | 0x19 | 0x30)
}

/// What a trial looks for on its way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Eyes {
    /// Only the ground.
    Closed,
    /// Things, too, for some steps after the first ones, or on the whole way.
    ForSteps(i32),
}

impl Eyes {
    const FOR_A_WHILE: Eyes = Eyes::ForSteps(20);
    const ALWAYS: Eyes = Eyes::ForSteps(100_000);
}

/// How the weapon is held now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Aim {
    rise: i16,
    strength: u16,
}

/// What is made better from one shot to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    Rise,
    Strength,
}

struct Trials<'a> {
    world: &'a mut World,
    sort: usize,
    from: [i16; 3],
    to: [i16; 3],
    heading: i16,
    /// How far the target is over the ground, squared.
    wanted: i32,
    aim: Aim,
    /// Where the last shot came down.
    lands: [i16; 3],
    /// The best shot so far, and by how much it missed.
    best: (i32, Aim),
}

/// Looks for the rise and strength that hit, or come nearest.
///
/// Two traces stay, as in the original: the row of the moving bodies is turned round and all of them begin anew to come to
/// rest; and after a straight shot that gets far enough, the last trial runs while they are in motion again, so that they go
/// on through whatever is in their way for as long as it flies.
pub fn try_shot(world: &mut World, Trial { ammunition: sort, from, mut to }: Trial) -> Solution {
    const ABOVE: i16 = 1000;
    let [x, z] = [0, 2].map(|i| i32::from(to[i]) - i32::from(from[i]));
    let heading = short(1024.0 - (f64::from(x).atan2(f64::from(z)) * STEPS) as f32);
    if bursts_above(sort) {
        to[1] = to[1].wrapping_add(ABOVE);
    }
    let movers = hold_all(world);
    let aim = Aim { rise: 0, strength: FULL };
    let mut trials = Trials { world, sort, from, to, heading, wanted: square(x, z), aim, lands: [0; 3], best: (i32::MAX, aim) };
    let hits = if is_straight(sort) { trials.straight(movers) } else { trials.lobbed(movers) };
    let Trials { aim: Aim { rise, strength }, lands, .. } = trials;
    Solution { hits, heading, rise, strength, lands }
}

fn square(x: i32, z: i32) -> i32 {
    x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z))
}

/// How far apart two places are over the ground, squared.
fn apart(a: [i16; 3], b: [i16; 3]) -> i32 {
    let [x, z] = [0, 2].map(|i| i32::from(a[i]) - i32::from(b[i]));
    square(x, z)
}

/// Everything in motion stops where it is.
fn hold_all(world: &mut World) -> Vec<ThingId> {
    world.clouds.are_off = true;
    let movers = std::mem::take(&mut world.moving);
    for &id in &movers {
        world.thing_mut(id).body.moving = false;
    }
    movers
}

/// And goes on. The first of them is the last now.
fn release_all(world: &mut World, movers: Vec<ThingId>) {
    world.clouds.are_off = false;
    for id in movers {
        let body = &mut world.thing_mut(id).body;
        (body.moving, body.slow_steps) = (true, 0);
        world.moving.insert(0, id);
    }
}

impl Trials<'_> {
    /// At the target itself. The shot has to get that far when only the ground stops it, and nearly so with all that is there.
    fn straight(&mut self, movers: Vec<ThingId>) -> bool {
        let [flat, up] = [f64::from(self.wanted).sqrt() as f32, f32::from(self.to[1]) - f32::from(self.from[1])];
        let flat = whole(flat) as i32;
        self.aim.rise = short((f64::from(up).atan2(f64::from(flat)) * STEPS) as f32);
        self.fly(Eyes::Closed);
        let reached = apart(self.lands, self.from);
        // Where it came down is told as seen from the start, though whoever asks takes it for a place on the map.
        let seen = [self.lands[0].wrapping_sub(self.from[0]), self.lands[1], self.lands[2].wrapping_sub(self.from[2])];
        release_all(self.world, movers);
        let mut hits = false;
        if reached >= self.wanted {
            self.fly(Eyes::ALWAYS);
            hits = apart(self.lands, self.from) + NEAR >= self.wanted;
        }
        self.lands = seen;
        hits
    }

    /// In an arc: first with all strength, and when that is too much, with ever smaller changes.
    fn lobbed(&mut self, movers: Vec<ThingId>) -> bool {
        const TROTTER: usize = 0x2a;
        const HIGH: i32 = 0x800;
        const LOW_ARC: i16 = 0x1e0;
        const USUAL_ARC: i16 = 0x200;
        const HIGH_ARC: i16 = 0x300;
        self.best = (0x3fff_0001, Aim { rise: 0, strength: 0 });
        self.aim = Aim { rise: USUAL_ARC, strength: FULL };
        self.improve(By::Strength, &mut 0x7ff);
        if self.aim.strength != FULL {
            if self.sort == TROTTER {
                self.aim = Aim { rise: HIGH_ARC, strength: FULL };
                self.improve_to_the_end(By::Rise, 0x80);
            } else {
                let is_high = i32::from(self.to[1]) - i32::from(self.from[1]) > HIGH;
                if is_high && !self.is_in_building() {
                    self.aim = Aim { rise: HIGH_ARC, strength: 0xff0 };
                    self.improve_to_the_end(By::Rise, 0x80);
                } else {
                    self.aim = Aim { rise: LOW_ARC, strength: 0x870 };
                    self.improve_to_the_end(By::Strength, 0x438);
                }
                self.refine();
            }
        }
        let mut hits = false;
        if self.is_near() {
            self.fly(Eyes::FOR_A_WHILE);
            hits = self.is_near();
        }
        release_all(self.world, movers);
        hits
    }

    fn is_in_building(&mut self) -> bool {
        let pig = self.world.stage.pig();
        pig_mut(self.world, pig).state == Pig::ABOARD[1]
    }

    /// Two more small steps in strength, and if that does not do it, some in rise.
    fn refine(&mut self) {
        for _ in 0..2 {
            if self.is_near() {
                break;
            }
            self.improve(By::Strength, &mut 0x50);
        }
        let (mut step, mut last) = (0, 0);
        if !self.is_near() {
            step = 0x10;
            let mut goes_on = self.improve(By::Rise, &mut step);
            while goes_on {
                last = step;
                goes_on = self.improve(By::Rise, &mut step);
            }
        }
        if !self.is_near() {
            self.aim.rise = self.aim.rise.wrapping_add(last as i16);
            self.improve(By::Rise, &mut step);
        }
    }

    fn improve_to_the_end(&mut self, by: By, mut step: i32) {
        while self.improve(by, &mut step) {}
    }

    fn is_near(&self) -> bool {
        apart(self.lands, self.to) <= NEAR
    }

    /// Fires once and changes the aim by a step in the direction that promises more, from the best shot so far on. Then the
    /// step becomes half as large. Whether there is a smaller one.
    fn improve(&mut self, by: By, step: &mut i32) -> bool {
        /// Strength is only chosen in steps of this.
        const NOTCH: u16 = 0x50;
        /// Half of the way up: above it, more rise means less far.
        const FARTHEST: i16 = 0x200;
        self.fly(Eyes::Closed);
        let reached = apart(self.lands, self.from);
        let miss = apart(self.lands, self.to);
        if miss > self.best.0 {
            self.aim = self.best.1;
        } else {
            self.best = (miss, self.aim);
        }
        let is_too_far = reached > self.wanted;
        let Aim { rise, strength } = &mut self.aim;
        match by {
            By::Rise => {
                let is_steep = *rise > FARTHEST;
                *rise = if is_steep == is_too_far { rise.wrapping_add(*step as i16) } else { rise.wrapping_sub(*step as i16) };
            }
            By::Strength if is_too_far => *strength = strength.wrapping_sub(*step as u16) / NOTCH * NOTCH,
            By::Strength => *strength = (strength.wrapping_add(*step as u16) / NOTCH * NOTCH).min(FULL),
        }
        if *step < 2 {
            return false;
        }
        *step /= 2;
        if by == By::Strength {
            *step = *step / i32::from(NOTCH) * i32::from(NOTCH);
            return *step >= i32::from(NOTCH);
        }
        true
    }

    /// One shot, until it comes down, leaves the map, or gets below the target. Real ammunition in every respect, but it
    /// touches nothing and nobody is told of it.
    fn fly(&mut self, eyes: Eyes) {
        /// Steps in which it cannot hit anything yet: the one who fires stands in the way.
        const BLIND: i32 = 5;
        let world = &mut *self.world;
        let wishes = world.wishes.len();
        let Aim { rise, strength } = self.aim;
        let launch = Launch { sort: self.sort, owner: None, life: 0, place: self.from, rise: rise.into(), heading: self.heading.into(), strength: strength.into() };
        let shot = ammunition::create(world, launch);
        let thing = world.thing_mut(shot);
        thing.active = false;
        thing.body.hollow = true;
        let radius = whole(thing.body.shape.radius()) as i32;
        let Kind::Ammunition(ammunition) = &mut thing.kind else { unreachable!("made as ammunition") };
        (ammunition.done, ammunition.state) = (true, State::Waits(Trigger::Touch));
        let driven = (ammunition.burns + ammunition.flies_for) as u32;

        let (mut step, mut was_above) = (0, false);
        loop {
            world.is_lifting = true;
            physics::drift(world);
            step += 1;
            let looks = matches!(eyes, Eyes::ForSteps(steps) if step > BLIND && step - BLIND <= steps);
            if looks && touches(world, shot) {
                break;
            }
            if step as u32 > driven {
                world.thing_mut(shot).fall();
            }
            // Nobody has seen a shot stay up for ever. If one did, the battle would stand still here.
            const LONGEST: i32 = 0x1_0000;
            if step > LONGEST {
                break;
            }
            let [x, y, z] = world.thing(shot).place();
            if y >= self.to[1] {
                was_above = true;
            } else if was_above {
                break;
            }
            if [x, y, z].into_iter().any(|at| !(-0x4000..0x4000).contains(&at)) || is_down(world, [x, y, z], radius) {
                break;
            }
        }
        self.lands = world.thing(shot).place();
        world.remove(shot);
        world.wishes.truncate(wishes);
    }
}

/// Whether it is so near to the ground that it counts as down.
fn is_down(world: &World, [x, y, z]: [i16; 3], radius: i32) -> bool {
    const SLACK: i32 = 0x20;
    i32::from(y) < i32::from(world.ground.height(x, z) as i16) + SLACK + radius
}

/// Whether it touches anything where it is now. What lies in the ground is lifted out of it by the question.
fn touches(world: &mut World, shot: ThingId) -> bool {
    let mut body = world.thing(shot).body.clone();
    body.hollow = false;
    let found = Search { world, me: shot, is_burst: false, before: None, lifts: true }.all(&mut body);
    world.thing_mut(shot).body.place = body.place;
    if let Some(surface) = found.surface {
        world.underfoot = surface;
    }
    !found.meetings.is_empty()
}
