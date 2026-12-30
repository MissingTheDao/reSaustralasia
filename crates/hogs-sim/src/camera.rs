//! The camera of the battle: what it looks at, which way it moves, and what a player can do to it by hand. The battle asks
//! where it is and how it moves, and its shaking draws from the battle's random numbers, so it belongs to the battle.
//! How it moves in each way is in [`crate::camera_ways`].

use crate::angles::{along, distance};
use crate::camera_ways::{self, free_rise};
use crate::contact::{first_on_line, way_and_ground};
use crate::math::{Vector, FULL_TURN};
use crate::stage::State;
use crate::thing::Kind;
use crate::use_weapon::place_below_camera;
use crate::walking::aims_at;
use crate::world::{Dive, ThingId, World};

/// The ways to move, by the original's numbers. 5, 8 and 12 stand still.
pub mod way {
    /// Goes to its target and stays behind it.
    pub const TARGET: i32 = 0;
    /// Stays where it is and turns after its target.
    pub const WATCHES: i32 = 1;
    /// Keeps near the pig that moves most.
    pub const PIG: i32 = 2;
    /// Before a pig, looking into its face.
    pub const PORTRAIT: i32 = 3;
    /// Close behind the pig, or behind the gun it sits at.
    pub const READY: i32 = 4;
    /// Stands still but for a player who moves it up and down. Nothing in the battle asks for it.
    pub const BY_HAND: i32 = 5;
    pub const CIRCLES: i32 = 6;
    /// Goes round the whole battlefield and looks at one pig after the other.
    pub const OVERVIEW: i32 = 7;
    pub const ABOVE: i32 = 9;
    pub const HOMING: i32 = 10;
    /// Asked for with the first number, kept as the second: beside a way through the air, from the thrower's side.
    pub const THROW: i32 = 11;
    pub const STILL: i32 = 12;
    pub const BESIDE: i32 = 13;
    /// Through the sight of what the pig holds, and of the gun it sits at.
    pub const SIGHT: i32 = 14;
    /// Before the target and a little to its side. Nothing in the battle asks for it.
    pub const BEFORE: i32 = 15;
    pub const SHOT: i32 = 16;
    pub const GUN_SIGHT: i32 = 17;
    /// Behind the pig, turned by hand to look around.
    pub const AROUND: i32 = 18;
    pub const BLOW: i32 = 19;
}

/// How far from its target the camera keeps in a way to move, and from where.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Reach {
    pub distance: i16,
    /// It never looks flatter than this, counted from straight down: 1024 is level, and with less it always looks down a little.
    pub flattest: i16,
    /// From which side it looks.
    pub side: i16,
}

const fn reach(distance: i16, flattest: i16, side: i16) -> Reach {
    Reach { distance, flattest, side }
}

/// For every way to move, in the order of their numbers. The camera changes some of them.
const REACHES: [Reach; 20] = [
    reach(3072, 768, 0), reach(3072, 1024, 0), reach(7500, 1024, 0), reach(1000, 1024, 0), USUAL_READY,
    reach(3072, 1024, 0), reach(3072, 1024, 0), reach(11000, 1024, 0), reach(2048, 1024, 0), reach(15000, 50, 3072),
    reach(5000, 512, 3584), reach(3000, 1024, 0), reach(3000, 1024, 0), reach(3000, 824, 0), reach(2048, 1024, 0),
    reach(1000, 1024, 0), reach(1500, 1024, 0), reach(2048, 924, 0), reach(1600, 1024, 0), reach(1700, 924, 652),
];
/// Behind the pig: usually, and with the narrow view of a gun that is aimed.
const USUAL_READY: Reach = reach(1500, 800, 0);
const NARROW_READY: Reach = reach(3500, 692, 0);

/// Angles of rise run from straight down on, and this much of them is level.
pub(crate) const LEVEL: i32 = FULL_TURN / 4;

/// How far out the middle of the picture may go by hand.
const USUAL_BOUNDS: [i16; 2] = [-0x3000, 0x3000];
const NARROWER_BOUNDS: [i16; 2] = [-11000, 11000];
const MAP_EDGE: i32 = 0x3dff;

/// How much higher than its target's middle the camera points, in the game's steps.
const LIFT: i16 = 0x46;
const HIGH_LIFT: i16 = 0xac;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Camera {
    pub place: [i16; 3],
    /// Up and down, the direction, and lying on its side. The last one is always 0 in the battle and nobody draws it.
    pub rise: i32,
    pub heading: i32,
    pub roll: i32,
    /// How it moves, by the numbers of [`way`], and whether that is the way that stays with the pig. -1 before the first.
    pub mode: i32,
    pub follows_pig: bool,
    /// What it looks at, and what it looked at last that was no shot. The original does not notice when the second one goes,
    /// nor the first while it follows a pig: it then reads what lies there now. Ours sees nothing in that place.
    pub target: Option<ThingId>,
    pub last_target: Option<ThingId>,
    /// The pig it keeps near, where its way is to follow the pig.
    pub pig: Option<ThingId>,
    /// It is where its way wants it, and goes on more calmly from there.
    pub settled: bool,
    /// It jumps to its first place in this way instead of gliding there.
    pub at_once: bool,
    /// What it goes round: it glides after the target.
    pub centre: [i16; 3],
    /// How much higher than the target it points now. `dive.lift` is where that glides to.
    pub lift_now: i16,
    pub dive: Dive,
    /// What a player adds to the rise and the side by hand, and what the battle adds to the distance.
    /// In the overview `extra` is the direction in which it goes round.
    pub pitch: i16,
    pub side: i16,
    pub extra: i16,
    /// The smallest and the largest place along both axes.
    pub bounds: [i16; 2],
    /// The view is the narrow one, for aiming.
    pub is_narrow: bool,
    /// The clock when a player last moved it. The overview counts its own steps in here.
    pub touched_at: i32,
    pub by_hand: bool,
    /// It has seen its target since it began to follow the pig.
    pub has_met: bool,
    /// How flat it looks when a player raises it behind a target, from straight down on. Only kept, not used for the picture.
    pub tilt: i16,
    /// Beside a throw: the side it began at, and where it flies.
    pub first_side: i16,
    pub orbit: [i16; 2],
    /// How much it shakes, and how much less with every picture.
    pub shake: i32,
    pub shake_fades: i32,
    /// Neither place nor direction differs from the picture before, or it is a view from high above.
    pub is_still: bool,
    pub before: Look,
    /// What it comes back to from the overview.
    pub saved: Saved,
    pub reaches: [Reach; 20],
    /// The clock when the pig to follow was last looked for.
    pub chosen_at: i32,
    /// How far it reached when it last looked whether the ground is in between.
    pub looked_far: i16,
    /// The pig the overview shows.
    pub shown: Option<ThingId>,
    /// The picture through a telescope: 0 as it is, up to [`Camera::NEAREST`].
    pub zoom: i32,
}

/// Where the last picture was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    pub place: [i16; 3],
    pub rise: i32,
    pub heading: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Saved {
    pub place: [i16; 3],
    pub rise: i32,
    pub heading: i32,
    pub roll: i32,
    pub extra: i16,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera {
            place: [0; 3],
            rise: 0,
            heading: 0,
            roll: 0,
            mode: -1,
            follows_pig: false,
            target: None,
            last_target: None,
            pig: None,
            settled: false,
            at_once: false,
            centre: [0; 3],
            lift_now: 0,
            dive: Dive::default(),
            pitch: 0,
            side: 0,
            extra: 0,
            bounds: USUAL_BOUNDS,
            is_narrow: false,
            touched_at: 0,
            by_hand: false,
            has_met: false,
            tilt: LEVEL as i16,
            first_side: 0,
            orbit: [0; 2],
            shake: 0,
            shake_fades: 0,
            is_still: true,
            before: Look::default(),
            saved: Saved::default(),
            reaches: REACHES,
            chosen_at: 0,
            looked_far: 0,
            shown: None,
            zoom: 0,
        }
    }
}

impl Camera {
    /// The zoom that shows things as large as it can.
    pub const NEAREST: i32 = 0x1000;

    /// Goes down to a pig that swims, and up again.
    pub fn dive(&mut self, on: bool) {
        if self.dive.is_on == on {
            return;
        }
        self.dive.is_on = on;
        if on {
            self.dive.lift_before = std::mem::take(&mut self.dive.lift);
        } else {
            self.dive.lift = self.dive.lift_before;
        }
    }

    pub fn looks_at(&self) -> Option<ThingId> {
        if self.follows_pig { self.pig } else { self.target }
    }

    pub(crate) fn reach(&self) -> Reach {
        usize::try_from(self.mode).ok().and_then(|mode| self.reaches.get(mode)).copied().unwrap_or_default()
    }

    /// How far away it keeps from its target in the way it moves now.
    pub fn set_distance(&mut self, distance: i16) {
        self.extra = distance.wrapping_sub(self.reach().distance);
    }

    /// The view narrows for a gun that is aimed, or goes back to the usual one.
    pub fn narrow(&mut self, on: bool) {
        if self.is_narrow != on {
            self.is_narrow = on;
            self.reaches[way::READY as usize] = if on { NARROW_READY } else { USUAL_READY };
        }
    }

    /// Sets how near the telescope shows things.
    pub fn set_zoom(&mut self, zoom: i32) {
        self.zoom = zoom.clamp(0, Camera::NEAREST);
    }

    /// Moves what it goes round along one axis, for the computer that looks for its target.
    pub fn move_centre(&mut self, axis: usize, by: i16) {
        self.centre[axis] = self.centre[axis].wrapping_add(by);
    }
}

/// The camera a battle begins with: in the middle of the map, going round nothing yet. The original keeps some numbers in its
/// program and not in the camera; they last from one battle to the next.
pub fn create(world: &mut World) {
    let Camera { mut reaches, looked_far, .. } = world.camera;
    reaches[way::READY as usize] = USUAL_READY;
    world.camera = Camera { reaches, looked_far, ..Camera::default() };
    take_view(world, way::CIRCLES, false);
}

/// A burst makes the picture shake; the stronger the nearer it was. Not in the game for beginners.
pub fn shake(world: &mut World, strength: i32, fades: i32) {
    if !world.battle.simple_weapons {
        (world.camera.shake, world.camera.shake_fades) = (strength.wrapping_mul(2), fades);
    }
}

/// The telescope shows things nearer by so much, but nothing nearer than what stands in its way.
pub fn zoom_in(world: &mut World, by: i32) {
    let most = distance_ahead(world).unwrap_or(Camera::NEAREST);
    world.camera.zoom = world.camera.zoom.wrapping_add(by).min(most);
}

/// How far it is to the first thing in the middle of the picture. The ground counts only when there is also a thing on the way.
pub fn distance_ahead(world: &World) -> Option<i32> {
    const FAR: f32 = 8192.0;
    if world.battle.simple_weapons {
        return None;
    }
    let camera = &world.camera;
    let (cos_rise, sin_rise) = crate::angles::cos_sin(camera.rise);
    let (cos, sin) = crate::angles::cos_sin(camera.heading);
    let from = Vector::of(camera.place);
    let way = Vector::new((cos_rise * cos) as f32 * FAR, sin_rise as f32 * FAR, (cos_rise * sin) as f32 * FAR);
    let to = way + from;
    let ground = way_and_ground(&world.ground, Some(from), to, false).map(|touch| touch.place);
    let thing = first_on_line(world, from, to)?;
    let nearest = ground.filter(|&ground| (ground - from).square() < (thing - from).square()).unwrap_or(thing);
    Some(distance(camera.place, nearest.whole()))
}

fn is_shot(world: &World, id: ThingId) -> bool {
    matches!(world.thing(id).kind, Kind::Ammunition(_))
}

/// Tells a marker whether it is looked at.
fn watch(world: &mut World, thing: Option<ThingId>, on: bool) {
    if let Some(thing) = thing.filter(|&id| world.exists(id) && matches!(world.thing(id).kind, Kind::Marker(_))) {
        let clock = world.battle.clock;
        let Kind::Marker(marker) = &mut world.thing_mut(thing).kind else { return };
        marker.is_seen = on;
        if on {
            marker.seen_since = clock;
        }
    }
}

/// Looks at something else, or at nothing. While it follows the pig only another pig can take its eye.
pub fn look_at(world: &mut World, thing: Option<ThingId>) {
    if world.camera.follows_pig {
        if thing.is_some_and(|id| !matches!(world.thing(id).kind, Kind::Pig(_))) {
            return;
        }
        (world.camera.pig, world.camera.target) = (thing, thing);
    }
    let before = world.camera.target;
    if thing == before {
        return;
    }
    let clock = world.battle.clock;
    if thing.is_some() {
        if before.is_none() {
            world.camera.touched_at = clock;
        }
        watch(world, before, false);
    }
    let camera = &mut world.camera;
    (camera.target, camera.settled, camera.chosen_at, camera.extra) = (thing, false, clock, 0);
    watch(world, thing, true);
    match thing {
        Some(id) if is_shot(world, id) => {
            if world.camera.mode == way::READY {
                world.camera.dive.lift = LIFT;
            }
        }
        _ => take_centre(world),
    }
}

/// What it looks at becomes what it goes round, at once. Shots do not.
fn take_centre(world: &mut World) {
    if let Some(target) = camera_ways::target(world).filter(|&id| !is_shot(world, id)) {
        world.camera.last_target = Some(target);
        world.camera.centre = world.thing(target).place();
    }
}

/// Moves in another way from now on, and makes the first step of it. `at_once`: jumps there instead of gliding.
pub fn take_view(world: &mut World, mode: i32, at_once: bool) {
    let before = world.camera.mode;
    if mode == before || before == way::ABOVE && mode == way::OVERVIEW {
        return;
    }
    let mode = if mode == way::THROW { way::BESIDE } else { mode };
    let camera = &mut world.camera;
    camera.at_once = at_once;
    camera.bounds = USUAL_BOUNDS;
    camera.lift_now = std::mem::take(&mut camera.dive.lift);
    camera.settled = false;
    if before == way::OVERVIEW {
        come_back(camera);
    } else if mode == way::PORTRAIT {
        camera.extra = 0;
    }
    begin(world, mode);
    let camera = &mut world.camera;
    if mode != way::BESIDE {
        (camera.pitch, camera.side) = (0, 0);
    }
    (camera.mode, camera.follows_pig) = (mode, mode == way::PIG);
    camera.by_hand = false;
    camera_ways::go(world);
}

/// Back to where it was before the overview.
fn come_back(camera: &mut Camera) {
    let Saved { place, rise, heading, roll, extra } = camera.saved;
    (camera.place, camera.rise, camera.heading, camera.roll, camera.extra) = (place, rise, heading, roll, extra);
    camera.saved.extra = 0;
    camera.target = camera.last_target;
}

/// What a way to move needs when it begins.
fn begin(world: &mut World, mode: i32) {
    /// The weapon whose target may not lie near the edge of the map.
    const AIR_RAID: i32 = 0x39;
    match mode {
        way::PIG => {
            world.camera.has_met = false;
            world.camera.chosen_at = world.battle.clock;
            camera_ways::choose_pig(world);
        }
        way::READY | way::CIRCLES => world.camera.dive.lift = HIGH_LIFT,
        way::OVERVIEW => save(&mut world.camera),
        way::ABOVE => {
            take_centre(world);
            if world.stage.weapon == AIR_RAID {
                world.camera.bounds = NARROWER_BOUNDS;
            }
            world.camera.is_still = true;
        }
        way::THROW | way::STILL | way::BESIDE => begin_beside(world),
        way::SIGHT | way::GUN_SIGHT => {}
        way::AROUND => {
            if let Some(target) = camera_ways::target(world) {
                world.camera.centre = world.thing(target).place();
            }
        }
        _ => {
            if mode == way::TARGET {
                world.camera.dive.lift = LIFT;
            }
            take_centre(world);
        }
    }
}

fn save(camera: &mut Camera) {
    let Camera { place, rise, heading, roll, extra, .. } = *camera;
    camera.last_target = camera.target;
    camera.saved = Saved { place, rise, heading, roll, extra };
    // Meant to be the nearest of four sides, it seems. Nothing uses the result.
    let side = (heading + 0x200) & 0xfff;
    let over = side & 0x3ff;
    let side = if over < 0x200 { side - over - 0x200 } else { over - 0x200 + side };
    camera.reaches[way::OVERVIEW as usize].side = (side & 0xfff) as i16;
}

/// It stays as far from the thrower as it is, on the side the thrower does not look to.
fn begin_beside(world: &mut World) {
    world.camera.dive.lift = LIFT;
    let Some(pig) = world.battle.player.pig else { return };
    let tilt = ((i32::from(aims_at(world, pig)) + LEVEL) & 0xfff) - LEVEL;
    let (from, looks) = (world.thing(pig).place(), world.thing(pig).angles()[1]);
    let camera = &mut world.camera;
    camera.tilt = tilt.abs() as i16;
    camera.extra = distance(camera.place, from) as i16;
    camera.side = ((looks - FULL_TURN / 2) & 0xfff) as i16;
    camera.first_side = camera.side;
    camera.orbit = [camera.place[0], camera.place[2]];
}

/// The camera's step. The original makes it once for every picture, not for every step of the battle.
pub fn step(world: &mut World) {
    camera_ways::go(world);
    if world.camera.shake == 0 {
        return;
    }
    for axis in 0..3 {
        let is_odd = world.random.draw() % 2 != 0;
        let by = (world.random.draw() % world.camera.shake) as i16;
        let place = &mut world.camera.place[axis];
        *place = if is_odd { place.wrapping_add(by) } else { place.wrapping_sub(by) };
    }
    let camera = &mut world.camera;
    camera.shake = camera.shake.wrapping_sub(camera.shake_fades).max(0);
}

/// Whether the battle stands still, and some of the camera's ways with it.
pub(crate) fn is_frozen(world: &World) -> bool {
    matches!(world.stage.state, State::Resumes | State::Paused | State::FreeCamera)
}

/// Flies forward by hand, backwards for less than 0.
pub fn fly(world: &mut World, by: i32) {
    if by != 0 {
        let heading = world.camera.heading;
        fly_along(&mut world.camera, along(by.wrapping_mul(2), heading));
    }
}

/// Flies backwards by hand. Not quite [`fly`] the other way round where the map ends in the middle of a step.
pub fn fly_back(world: &mut World, by: i32) {
    if by != 0 {
        let heading = world.camera.heading;
        fly_along(&mut world.camera, along(by.wrapping_mul(2), heading).map(|way| -way));
    }
}

/// Flies to the side by hand, half as fast.
pub fn fly_aside(world: &mut World, by: i32) {
    if by != 0 {
        let heading = world.camera.heading + LEVEL;
        fly_along(&mut world.camera, along(by, heading));
    }
}

/// Only the way along `x` minds the camera's own bounds; `z` goes on to the edge of the map.
fn fly_along(camera: &mut Camera, [x, z]: [i32; 2]) {
    let [low, high] = camera.bounds.map(i32::from);
    let x = i32::from(camera.place[0]) + x;
    let z = i32::from(camera.place[2]) + z;
    if low < x && x < high {
        camera.place[0] = x as i16;
    }
    if -MAP_EDGE < z && z < MAP_EDGE {
        camera.place[2] = z as i16;
    }
}

/// Up and down by hand, where it stands still otherwise.
pub fn rise_by(world: &mut World, by: i32) {
    let camera = &mut world.camera;
    if by != 0 && camera.mode == way::BY_HAND {
        camera.place[1] = camera.place[1].wrapping_add((by as i16).wrapping_mul(2));
    }
}

/// Moves what it looks down at by hand, forward or to the side, as long as that stays on the map.
pub fn pan(world: &mut World, by: i32, aside: bool) {
    if by == 0 || !world.camera.settled {
        return;
    }
    let below = place_below_camera(world);
    let camera = &mut world.camera;
    let way = along(by, camera.heading - if aside { LEVEL } else { 0 });
    let [low, high] = camera.bounds;
    for (way, axis) in way.into_iter().zip([0, 2]) {
        let gap = i32::from(below[axis]) - i32::from(camera.place[axis]);
        let goal = gap + way + i32::from(camera.centre[axis]);
        let (edge, fits) = if way < 1 { (low, i32::from(low) < goal) } else { (high, goal < i32::from(high)) };
        camera.centre[axis] = if fits { camera.centre[axis].wrapping_add(way as i16) } else { edge.wrapping_sub(gap as i16) };
    }
}

/// It is a player who moves the camera now, and it looks at nothing of its own.
fn take_in_hand(world: &mut World) {
    world.camera.touched_at = world.battle.clock;
    world.camera.by_hand = true;
    world.camera.target = None;
}

/// Looks further up or down by hand.
pub fn nod(world: &mut World, by: i32) {
    /// Between these it stays: from steeply down to level.
    const STEEP: i32 = 0x100;
    if by == 0 {
        return;
    }
    let camera = &mut world.camera;
    if camera.mode != way::OVERVIEW {
        let rise = ((camera.rise + LEVEL) & 0xfff).wrapping_sub(by);
        let rise = if camera.mode == way::BY_HAND { rise } else { rise.clamp(STEEP, LEVEL) };
        camera.rise = rise.wrapping_sub(LEVEL) & 0xfff;
    }
    take_in_hand(world);
}

/// Looks to the side by hand.
pub fn turn(world: &mut World, by: i32) {
    world.camera.heading = world.camera.heading.wrapping_sub(by) & 0xfff;
    take_in_hand(world);
}

/// Raises or lowers the camera around its target by hand.
pub fn raise(world: &mut World, by: i32) {
    const TILTS: std::ops::RangeInclusive<i32> = 300..=0x700;
    const RISES: std::ops::RangeInclusive<i32> = 0x100..=0x700;
    const PITCHES: std::ops::RangeInclusive<i32> = -700..=700;
    if by == 0 {
        return;
    }
    let by = by.wrapping_neg();
    // Out of its range it can only come back.
    let may_go = |at: i32, range: std::ops::RangeInclusive<i32>| !(at < *range.start() && by < 0 || at > *range.end() && by > 0);
    let camera = &mut world.camera;
    if camera.mode != way::TARGET {
        let (at, range) = match camera.mode {
            way::AROUND => (i32::from(camera.pitch), PITCHES),
            _ => (((camera.rise + LEVEL) & 0xfff) + i32::from(camera.pitch), RISES),
        };
        if may_go(at, range) {
            camera.pitch = camera.pitch.wrapping_add(by as i16);
        }
        return;
    }
    let tilt = by.wrapping_add(i32::from(camera.tilt));
    if !may_go(tilt, TILTS) {
        return;
    }
    camera.tilt = tilt as i16;
    if let Some(target) = camera_ways::target(world) {
        let (from, to) = (world.camera.place, world.thing(target).place());
        let most = (i32::from(free_rise(world, from, to)) + LEVEL) & 0xfff;
        let camera = &mut world.camera;
        camera.tilt = camera.tilt.min(most as i16);
    }
}

/// Goes round its target by hand.
pub fn swing(world: &mut World, by: i32) {
    /// Behind something that finds its own way there are only a few sides to look from.
    const NOTCH: i16 = 0x200;
    const NOTCHES: std::ops::Range<i16> = -0x200..0x600;
    const AROUND: std::ops::RangeInclusive<i16> = -0x400..=0x400;
    if by == 0 {
        return;
    }
    let camera = &mut world.camera;
    let side = camera.side;
    camera.side = match camera.mode {
        way::HOMING if by > 0 && side < NOTCHES.end => side + NOTCH,
        way::HOMING if by < 0 && side > NOTCHES.start => side.wrapping_sub(NOTCH),
        way::HOMING => side,
        way::AROUND if side < *AROUND.start() && by < 0 || side > *AROUND.end() && by > 0 => side,
        way::AROUND => side.wrapping_add(by as i16),
        _ => side.wrapping_add(by as i16) & 0xfff,
    };
}
