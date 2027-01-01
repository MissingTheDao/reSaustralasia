//! How the camera moves, step by step, in each of its ways: beside, behind and above what it looks at, over the ground, and
//! only gradually after it. Places and angles are whole numbers all along; what a step loses by that is part of the picture.

use crate::angles::{along, cos_sin, distance, heading_and_rise, rolled, turned, Axis};
use crate::camera::{is_frozen, look_at, way, Camera, Look, Reach, LEVEL};
use crate::faults::Fault;
use crate::ground::Ground;
use crate::math::{whole, FULL_TURN};
use crate::pig::Pig;
use crate::thing::Kind;
use crate::walking::aims_at;
use crate::waves::Waves;
use crate::world::{ThingId, World};

/// Parts of a way that one step takes, as the original writes them.
const THIRD: f64 = 0.333;
const FIFTH: f64 = 0.2;
const SIXTH: f64 = 0.166667;
const NINTH: f64 = 0.111111;
/// The same in single precision, where the original multiplies with that.
const THIRD_SHORT: f32 = 0.333;
const SIXTH_SHORT: f32 = 0.166667;
const THIRTEENTH_SHORT: f32 = 0.076923;

/// How far above the ground the camera stays.
const CLEARANCE: i32 = 0x300;
/// Only inside of this the ground is asked for its height.
const INSIDE: std::ops::Range<i16> = -14999..15000;
/// How much higher than its target it stands where it jumps to a place.
const HIGHER: i16 = 300;

/// A part of a whole number, cut to a whole number.
pub(crate) fn share(of: i32, part: f64) -> i32 {
    whole((f64::from(of) * part) as f32) as i32
}

/// The same with a part in single precision.
fn share_short(of: i32, part: f32) -> i32 {
    whole(of as f32 * part) as i32
}

/// An angle of rise counted from straight down.
fn from_below(rise: i32) -> i32 {
    rise.wrapping_add(LEVEL) & 0xfff
}

/// Which way round an angle comes to another, as what has to be added. Over the zero the original is one step short.
pub fn turn_to(from: i32, to: i32) -> i32 {
    const HALF: i32 = FULL_TURN / 2;
    let over = from.wrapping_sub(to);
    if over < -HALF {
        -(over + FULL_TURN - 1)
    } else if over > HALF {
        FULL_TURN - 1 - over
    } else {
        -over
    }
}

/// What it looks at, if that is still there. The original does not ask, see [`Camera::target`].
pub(crate) fn target(world: &World) -> Option<ThingId> {
    world.camera.target.filter(|&id| world.exists(id))
}

/// One step in the way the camera moves.
pub(crate) fn go(world: &mut World) {
    let mode = world.camera.mode;
    if mode == way::PIG {
        return near_pig(world);
    }
    if mode == way::OVERVIEW {
        return overview(world);
    }
    let Some(target) = target(world) else { return };
    match mode {
        way::TARGET => behind_target(world, target),
        way::WATCHES => watch(world, target),
        way::PORTRAIT => portrait(world, target),
        way::READY => ready(world, target),
        way::CIRCLES => circle(world, target),
        way::ABOVE => above(world, target),
        way::HOMING => homing(world, target),
        way::BESIDE => beside(world, target),
        way::SIGHT => through_sight(world, target),
        way::BEFORE => before(world, target),
        way::SHOT => across(world, target, [0x600, -0x300]),
        way::GUN_SIGHT => through_gun_sight(world, target),
        way::AROUND => around(world, target),
        way::BLOW => across(world, target, [0x200, -0x264]),
        _ => {}
    }
}

// What the ways have in common.

/// Keeps a place so far above the ground.
pub(crate) fn above_ground(ground: &Ground, [x, y, z]: [i16; 3], clearance: i32) -> [i16; 3] {
    if !INSIDE.contains(&x) || !INSIDE.contains(&z) {
        return [x, y, z];
    }
    let lowest = i32::from(ground.height(x, z) as i16) + clearance;
    [x, if i32::from(y) < lowest { lowest as i16 } else { y }, z]
}

/// The flattest look at which the ground does not stand between the camera and its target, looking from `from` to `to`.
/// It is probed in eight steps, only where it is above height 0.
pub fn free_rise(world: &mut World, from: [i16; 3], to: [i16; 3]) -> i16 {
    /// Smaller changes of the length do not count, so that the picture stays calm.
    const HARDLY: i32 = 50;
    let camera = &mut world.camera;
    let reach = i32::from(camera.reach().distance) + i32::from(camera.extra);
    let mut length = share(reach, cos_sin(camera.rise).0) as i16;
    if (i32::from(length) - i32::from(camera.looked_far)).abs() < HARDLY {
        length = camera.looked_far;
    } else {
        camera.looked_far = length;
    }
    let step = length >> 3;
    if step == 0 {
        return camera.rise as i16;
    }
    let [heading, _] = heading_and_rise(from, to);
    let [x, z] = along(step.into(), heading).map(|way| way as i16);
    let mut probe = to;
    let (mut rise, mut highest, mut gone) = (0, 0i16, 0i16);
    while gone < length {
        probe[0] = probe[0].wrapping_sub(x);
        probe[2] = probe[2].wrapping_sub(z);
        if !INSIDE.contains(&probe[0]) || !INSIDE.contains(&probe[2]) {
            break;
        }
        probe[1] = world.ground.height(probe[0], probe[2]) as i16;
        if highest < probe[1] {
            let [_, over_it] = heading_and_rise(probe, to);
            if from_below(over_it) < from_below(rise) {
                rise = over_it;
            }
            highest = probe[1];
        }
        gone = gone.wrapping_add(step);
    }
    rise as i16
}

/// How much too flat the camera looks: more than its way allows, or than the ground does. Less than 0 if it could look flatter.
pub fn too_flat(world: &mut World, from: [i16; 3], to: [i16; 3]) -> i32 {
    const LEAST: i32 = 0x100;
    let free = from_below(free_rise(world, from, to).into());
    let flattest = i32::from(world.camera.reach().flattest);
    let most = if free > flattest { flattest } else { free.max(LEAST) };
    from_below(world.camera.rise) - most
}

/// Brings `here` to the distance from `goal` that the way wants, or `part` of the way there. While the pig at play sits in
/// something, it is twice as far. Heights change by double: a fault, or meant so.
pub fn keep_distance(world: &World, here: &mut [i16; 3], goal: [i16; 3], extra: i16, part: f32) {
    const NEAR_ENOUGH: i32 = 5;
    let camera = &world.camera;
    let sits = world.battle.player.pig.is_some_and(|id| matches!(&world.thing(id).kind, Kind::Pig(pig) if pig.inside.is_some()));
    let factor = if sits && camera.mode != way::ABOVE { 2 } else { 1 };
    let wanted = i32::from(camera.reach().distance) * factor + i32::from(extra);
    let [heading, rise] = heading_and_rise(*here, goal);
    let over = i32::from(distance(*here, goal).wrapping_sub(wanted) as i16);
    if over.abs() <= NEAR_ENOUGH {
        return;
    }
    let way = share_short(over, part);
    let [x, z] = along(way, heading);
    let up = (f64::from(way) * cos_sin(rise).1) as f32;
    here[0] = here[0].wrapping_add(x as i16);
    here[1] = whole((up + up) + f32::from(here[1])) as i16;
    here[2] = here[2].wrapping_add(z as i16);
}

/// Lets what it goes round glide after the target, and gives back where that is now. With shots it goes along at once.
pub fn follow(world: &mut World, target: ThingId, goal: [i16; 3]) -> [i16; 3] {
    let is_shot = matches!(world.thing(target).kind, Kind::Ammunition(_));
    let camera = &mut world.camera;
    let part = if camera.mode == way::OVERVIEW { THIRTEENTH_SHORT } else { THIRD_SHORT };
    for (centre, goal) in camera.centre.iter_mut().zip(goal) {
        let over = i32::from(*centre) - i32::from(goal);
        *centre = if is_shot { goal } else { centre.wrapping_sub(share_short(over, part) as i16) };
    }
    camera.centre
}

fn follow_target(world: &mut World, target: ThingId) -> [i16; 3] {
    let goal = world.thing(target).place();
    follow(world, target, goal)
}

/// Goes round `goal` until the camera looks in the direction `wanted`, and on to the picture.
fn come_round(world: &mut World, mut here: [i16; 3], goal: [i16; 3], heading: i32, wanted: i32) {
    let turn = turn_to(heading, wanted);
    if turn != 0 {
        here = turned(here, goal, turn, Axis::Y);
    }
    finish(world, here, goal, heading);
}

/// The last part of most ways: as flat as it may look, and there.
fn finish(world: &mut World, mut here: [i16; 3], goal: [i16; 3], heading: i32) {
    let over = too_flat(world, here, goal);
    if over != 0 {
        here = rolled(here, goal, heading, -over);
    }
    move_to(world, here, goal);
}

/// Moves the camera to `there`, or glides nearer to it, and looks at `goal` with the lift of the way.
pub fn move_to(world: &mut World, there: [i16; 3], goal: [i16; 3]) {
    /// So near it stays where it is.
    const NEAR: i32 = 20;
    let camera = &world.camera;
    let there = if camera.mode == way::AROUND { there } else { above_ground(&world.ground, there, CLEARANCE) };
    let camera = &mut world.camera;
    let jumps = camera.at_once && !camera.settled;
    if jumps {
        camera.place = there;
    } else if distance(there, camera.place) > NEAR {
        let along = if camera.mode == way::BESIDE { THIRD } else { SIXTH };
        for (axis, part) in [along, FIFTH, along].into_iter().enumerate() {
            camera.place[axis] = glide(camera.place[axis], there[axis], part);
        }
    }
    let lift = i32::from(camera.dive.lift) - i32::from(camera.lift_now);
    if lift.abs() > 2 {
        let part = if jumps { 1.0 } else { THIRD_SHORT };
        camera.lift_now = camera.lift_now.wrapping_add(share_short(lift, part) as i16);
    }
    let [heading, rise] = heading_and_rise(camera.place, goal);
    (camera.rise, camera.heading) = ((rise + i32::from(camera.lift_now)) & 0xfff, heading);
    let now = Look { place: camera.place, rise: camera.rise, heading };
    camera.is_still = now == camera.before || matches!(camera.mode, way::ABOVE | way::OVERVIEW);
    camera.before = now;
}

/// A number that comes nearer to another by a part of what is between them.
fn glide(from: i16, to: i16, part: f64) -> i16 {
    from.wrapping_add(share(i32::from(to) - i32::from(from), part) as i16)
}

/// Looks from a place to another.
fn look_from(camera: &mut Camera, here: [i16; 3], goal: [i16; 3]) {
    camera.place = here;
    [camera.heading, camera.rise] = heading_and_rise(here, goal);
}

/// Jumps to a place so far from the target in the direction `heading`, and looks at it.
fn jump_beside(world: &mut World, target: ThingId, distance: i32, heading: i32) {
    let goal = world.thing(target).place();
    let here = above_ground(&world.ground, beside_place(goal, distance, heading), CLEARANCE);
    look_from(&mut world.camera, here, goal);
}

fn beside_place([x, y, z]: [i16; 3], distance: i32, heading: i32) -> [i16; 3] {
    let way = along(distance, heading).map(|way| way as i16);
    [x.wrapping_add(way[0]), y.wrapping_add(HIGHER), z.wrapping_add(way[1])]
}

fn looks(world: &World, thing: ThingId) -> i32 {
    world.thing(thing).angles()[1]
}

fn shot_heading(world: &World, thing: ThingId) -> Option<i32> {
    match &world.thing(thing).kind {
        Kind::Ammunition(shot) => Some(shot.heading),
        _ => None,
    }
}

// The ways themselves.

/// Goes to its target. It jumps only if it was told to, and then in every step until it is told something else.
fn behind_target(world: &mut World, target: ThingId) {
    let (mut here, heading) = (world.camera.place, world.camera.heading);
    let (goal, extra) = if world.camera.at_once {
        let goal = world.thing(target).place();
        world.camera.centre = goal;
        (goal, world.camera.extra)
    } else {
        (follow_target(world, target), 0)
    };
    keep_distance(world, &mut here, goal, extra, 1.0);
    let wanted = i32::from(world.camera.side) - i32::from(world.camera.reach().side);
    come_round(world, here, goal, heading, wanted);
}

fn watch(world: &mut World, target: ThingId) {
    let goal = world.thing(target).place();
    let here = world.camera.place;
    look_from(&mut world.camera, here, goal);
}

/// Which pig to follow: one that runs away at rest, else the one that got furthest in the last step.
pub fn choose_pig(world: &mut World) {
    let (mut fastest, mut most, mut flees) = (None, 0, None);
    for &id in &world.pigs {
        let thing = world.thing(id);
        let Kind::Pig(pig) = &thing.kind else { continue };
        if thing.body.moving {
            let went = whole(thing.body.went) as i32;
            if pig.state != Pig::GONE && went > most {
                (fastest, most) = (Some(id), went);
            }
        } else if pig.state == Pig::FLEES {
            flees = Some(id);
        }
    }
    world.camera.pig = flees.or(fastest);
}

/// The pig it follows is gone, or has been slow for long enough.
pub fn wants_another_pig(world: &mut World) -> bool {
    const SLOW: i32 = 50;
    const PATIENCE: u32 = 300;
    let Some(id) = world.camera.pig.filter(|&id| world.exists(id)) else { return true };
    let thing = world.thing(id);
    if !matches!(&thing.kind, Kind::Pig(pig) if pig.state != Pig::GONE) {
        return true;
    }
    let clock = world.battle.clock;
    let tired = thing.pace() < SLOW && clock.wrapping_sub(world.camera.chosen_at) as u32 > PATIENCE;
    if tired {
        world.camera.chosen_at = clock;
    }
    tired
}

/// Follows the pig that moves most, from where it is and only when that gets too far away. A player can look elsewhere for a
/// while.
fn near_pig(world: &mut World) {
    /// By hand it stays so long, in hundredths of a second.
    const HAND_COUNTS: u32 = 150;
    /// Looks so far past the pig that it has to turn, along and up.
    const FAR_ROUND: i32 = 300;
    const FAR_UP: i32 = 150;
    let mut here = world.camera.place;
    if !world.camera.has_met {
        let Some(target) = target(world) else { return };
        world.camera.has_met = true;
        if !matches!(world.thing(target).kind, Kind::Pig(_)) {
            look_at(world, None);
        }
    }
    let (mut goal, mut seen) = (None, None);
    if !world.camera.by_hand {
        if let Some(pig) = world.camera.pig.filter(|&id| world.exists(id)) {
            let place = world.thing(pig).place();
            goal = Some(place);
            (here, seen) = catch_up(here, place);
        }
    }
    if wants_another_pig(world) {
        choose_pig(world);
    }
    let clock = world.battle.clock;
    let camera = &mut world.camera;
    if camera.by_hand && clock.wrapping_sub(camera.touched_at) as u32 > HAND_COUNTS {
        camera.by_hand = false;
        camera.target = camera.pig;
    }
    if !camera.settled {
        // The original compares with what lies on its stack if the pig was not too far away, which is
        // nearly never close to its angles.
        let (looks, looks_up) = (camera.heading, camera.rise);
        camera.settled = seen.is_none_or(|[heading, rise]| (heading - looks).abs() > FAR_ROUND || (rise - looks_up).abs() > FAR_UP);
    } else {
        if camera.pig.is_none() {
            let Some(target) = target(world).filter(|&id| matches!(world.thing(id).kind, Kind::Pig(_))) else { return };
            world.camera.pig = Some(target);
        }
        if let Some(pig) = world.camera.pig.filter(|_| !world.camera.by_hand) {
            // Still the place of the pig before, if another one was chosen in this step.
            let place = goal.unwrap_or_else(|| world.thing(pig).place());
            goal = Some(place);
            turn_slowly(&mut world.camera, here, place);
        }
    }
    here = above_ground(&world.ground, here, CLEARANCE);
    if let Some(goal) = goal.filter(|_| world.camera.settled) {
        let most = from_below(free_rise(world, here, goal).into());
        let rise = from_below(world.camera.rise);
        let over = if most < rise { share(rise - most, SIXTH) } else { 0 };
        if over != 0 {
            here = rolled(here, goal, world.camera.heading, -over);
        }
    }
    world.camera.place = here;
}

/// Nearer to a pig that is too far away or too far above or below, and the angles under which it was seen in the first case.
fn catch_up(mut here: [i16; 3], pig: [i16; 3]) -> ([i16; 3], Option<[i32; 2]>) {
    const FAR: i32 = 7000;
    const FAR_ABOVE: i32 = 0xc00;
    let mut seen = None;
    let [x, z] = [0, 2].map(|axis| i32::from(here[axis]) - i32::from(pig[axis]));
    let squares = x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z)).wrapping_abs();
    let over = (whole(f64::from(squares).sqrt() as f32) as i32 - FAR) as i16;
    if over > 0 {
        let way = share(over.into(), NINTH);
        if way != 0 {
            let angles = heading_and_rise(here, pig);
            seen = Some(angles);
            let [x, z] = along(way, angles[0]);
            here[0] = here[0].wrapping_add(x as i16);
            here[2] = here[2].wrapping_add(z as i16);
        }
    }
    let above = i32::from(here[1]) - i32::from(pig[1]);
    let over = (above.abs() - FAR_ABOVE) as i16;
    if over > 0 {
        let way = share(over.into(), NINTH) as i16;
        here[1] = if above > 0 { here[1].wrapping_sub(way) } else { here[1].wrapping_add(way) };
    }
    (here, seen)
}

/// Turns a sixth of the way to look at a place.
fn turn_slowly(camera: &mut Camera, here: [i16; 3], goal: [i16; 3]) {
    const STEEPEST: i32 = 0x100;
    const HALF: i32 = FULL_TURN / 2;
    let [heading, rise] = heading_and_rise(here, goal);
    let up = share(from_below(rise) - from_below(camera.rise), SIXTH);
    camera.rise = camera.rise.wrapping_add(up) & 0xfff;
    if from_below(camera.rise) < STEEPEST {
        camera.rise = (STEEPEST - LEVEL) & 0xfff;
    }
    let turn = heading - camera.heading;
    if turn != 0 {
        let shortest = if turn < -HALF { turn + FULL_TURN } else if turn > HALF { turn - FULL_TURN } else { turn };
        camera.heading = camera.heading.wrapping_add(share(shortest, SIXTH)) & 0xfff;
    }
}

/// Looks a pig into the face. When the pig dies or leaves, the camera goes up and away.
fn portrait(world: &mut World, target: ThingId) {
    /// Behind a pig that hangs on its parachute or leaves it gets further away in every step, up to this.
    const FURTHEST: i16 = 0x2000;
    const WHILE_IT_HANGS: i16 = 25;
    const AS_IT_LEAVES: i16 = 20;
    if is_frozen(world) {
        return;
    }
    let (leaves, hangs) = match &world.thing(target).kind {
        Kind::Pig(pig) => (!(0..Pig::DIES).contains(&pig.state), pig.floats),
        _ => (false, false),
    };
    let mut here = world.camera.place;
    if !world.camera.settled {
        if world.camera.at_once {
            let distance = i32::from(world.camera.reach().distance) + i32::from(world.camera.extra);
            let heading = looks(world, target);
            jump_beside(world, target, distance, heading);
            if leaves {
                world.camera.settled = true;
            } else {
                world.camera.is_still = true;
            }
        } else {
            face(world, target, here);
        }
        if hangs && world.camera.extra < FURTHEST {
            world.camera.extra += WHILE_IT_HANGS;
        }
    } else if leaves {
        here[1] = here[1].wrapping_add(WHILE_IT_HANGS);
        let goal = follow_target(world, target);
        if world.camera.extra < FURTHEST {
            world.camera.extra += AS_IT_LEAVES;
        }
        face_from(world, target, here, goal);
    }
}

fn face(world: &mut World, target: ThingId, here: [i16; 3]) {
    let goal = follow_target(world, target);
    face_from(world, target, here, goal);
}

/// Comes round to where the target looks.
fn face_from(world: &mut World, target: ThingId, mut here: [i16; 3], goal: [i16; 3]) {
    let heading = world.camera.heading;
    keep_distance(world, &mut here, goal, world.camera.extra, 1.0);
    let wanted = (looks(world, target) - FULL_TURN / 2) & 0xfff;
    come_round(world, here, goal, heading, wanted);
}

/// Close behind the pig before and during its turn; with a tank's gun behind that, and behind a shot in its direction.
fn ready(world: &mut World, target: ThingId) {
    if world.camera.at_once && !world.camera.settled {
        let goal = world.thing(target).place();
        world.camera.centre = goal;
        let behind = (looks(world, target) - FULL_TURN / 2) & 0xfff;
        let distance = world.camera.reach().distance;
        move_to(world, beside_place(goal, distance.into(), behind), goal);
        world.camera.settled = true;
        return;
    }
    let mut here = world.camera.place;
    let goal = follow_target(world, target);
    keep_distance(world, &mut here, goal, 0, 1.0);
    let [heading, _] = heading_and_rise(here, goal);
    let wanted = shot_heading(world, target).or_else(|| turret_heading(world)).unwrap_or_else(|| looks(world, target));
    come_round(world, here, goal, heading, wanted);
}

/// Where the gun of the vehicle points that the pig at play sits in.
fn turret_heading(world: &World) -> Option<i32> {
    /// Steps in one radian, as the original has it for guns.
    const STEPS: f64 = 651.941_481_732_599_6;
    /// The length of the gun as the original writes it. Only its cut fractions matter.
    const LONG: f32 = 4096.0;
    let Kind::Pig(pig) = &world.thing(world.battle.player.pig?).kind else { return None };
    if pig.state != Pig::ABOARD[0] {
        return None;
    }
    let Kind::Vehicle(vehicle) = &world.thing(crate::pig::shell(world, world.battle.player.pig?)?).kind else { return None };
    let turret = vehicle.turret?;
    let rows = world.thing(turret).body.rotation.0;
    let [x, z] = [rows[0][0], rows[2][0]].map(|along| f64::from(whole(along * LONG) as i32));
    Some((LEVEL - (whole((x.angle_over(z) * STEPS) as f32) as i32 & 0xfff)) & 0xfff)
}

/// Goes round its target for ever. Before that it goes round once in thought, to find how flat it may look from everywhere.
fn circle(world: &mut World, target: ThingId) {
    const STEP: i32 = 0x40;
    if !world.camera.settled {
        let goal = world.thing(target).place();
        let reach = world.camera.reach().distance.wrapping_add(world.camera.extra);
        let mut here = [goal[0].wrapping_add(reach), goal[1], goal[2]];
        let mut flattest = LEVEL;
        for _ in 0..FULL_TURN / STEP {
            here = turned(here, goal, STEP, Axis::Y);
            flattest = flattest.min(from_below(free_rise(world, here, goal).into()));
        }
        world.camera.reaches[way::CIRCLES as usize].flattest = flattest as i16;
        world.camera.settled = true;
    }
    let (mut here, heading) = (world.camera.place, world.camera.heading);
    let goal = follow_target(world, target);
    keep_distance(world, &mut here, goal, 0, 1.0);
    here = turned(here, goal, STEP, Axis::Y);
    finish(world, here, goal, heading);
}

/// Round the battlefield in the shape of an eight, high above the highest hill, and from pig to pig.
fn overview(world: &mut World) {
    const WIDE: f32 = 11000.0;
    const STEP: i16 = 6;
    /// So many steps it looks at one pig at most, and it never looks at one that is nearer than this, squared.
    const LONG_ENOUGH: i32 = 125;
    const NEAR: i32 = 19_426_229;
    let is_there = |world: &World, id: ThingId| world.thing(id).active;
    if !world.camera.settled {
        let shown = world.pigs.iter().copied().find(|&id| is_there(world, id)).or(world.pigs.first().copied());
        let camera = &mut world.camera;
        camera.last_target = camera.target;
        (camera.extra, camera.dive.lift, camera.touched_at) = (0, 0, 0);
        (camera.shown, camera.target, camera.settled) = (shown, shown, true);
    }
    let Some(target) = target(world) else { return };
    let goal = follow_target(world, target);
    let round = world.camera.extra;
    world.camera.extra = (round.wrapping_add(STEP)) & 0xfff;
    let x = whole((cos_sin(round.into()).0 * f64::from(WIDE)) as f32) as i16;
    let z = whole(cos_sin(i32::from(round) * 2).1 as f32 * WIDE) as i16;
    let here = [x, highest(&world.ground), z];
    move_to(world, here, goal);
    let far = |world: &World, id: ThingId| {
        let place = world.thing(id).place();
        let [x, z] = [i32::from(place[0]) - i32::from(x), i32::from(place[2]) - i32::from(z)];
        x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z))
    };
    if world.camera.touched_at > LONG_ENOUGH || far(world, target) < NEAR {
        let first = world.camera.shown;
        let mut at = first.and_then(|id| world.pigs.iter().position(|&other| other == id));
        // Once round all pigs at most; then it stays with the one it has.
        for _ in 0..world.pigs.len() {
            at = Some(at.map_or(0, |at| (at + 1) % world.pigs.len()));
            world.camera.shown = at.map(|at| world.pigs[at]);
            let Some(shown) = world.camera.shown else { break };
            if world.camera.shown == first || is_there(world, shown) && far(world, shown) >= NEAR {
                break;
            }
        }
        world.camera.target = world.camera.shown;
        world.camera.touched_at = 0;
    }
    world.camera.touched_at += 1;
}

/// The height of the highest corner of the map.
fn highest(ground: &Ground) -> i16 {
    ground.heights.iter().map(|height| i32::from(*height) * 2).max().unwrap_or(0).max(0) as i16
}

/// Up over the target until it looks down nearly straight, then it glides over what it goes round. A player moves that.
fn above(world: &mut World, target: ThingId) {
    /// Close enough to straight down.
    const NEARLY: i32 = 5;
    let (mut here, camera) = (world.camera.place, world.camera);
    if camera.settled {
        for (axis, centre) in [(0, camera.centre[0]), (2, camera.centre[2])] {
            here[axis] = glide(here[axis], centre, THIRD);
        }
        world.camera.place = here;
        return;
    }
    let goal = world.thing(target).place();
    keep_distance(world, &mut here, goal, camera.extra, if camera.at_once { SIXTH_SHORT } else { THIRD_SHORT });
    let Reach { flattest, .. } = camera.reach();
    let over = from_below(camera.rise) - i32::from(flattest);
    let down = if camera.at_once { over } else { share(over, SIXTH) };
    if down != 0 {
        here = rolled(here, goal, camera.heading, -down);
    }
    if down.abs() < NEARLY {
        world.camera.settled = true;
        // From now on it goes round the place it is at itself.
        (world.camera.centre[0], world.camera.centre[2]) = (here[0], here[2]);
    }
    let lift = i32::from(camera.dive.lift) - i32::from(camera.lift_now);
    if lift.abs() > 3 {
        let by = if camera.at_once { lift } else { share(lift, THIRD) };
        world.camera.lift_now = camera.lift_now.wrapping_add(by as i16);
        // Here it is the target that moves up around the camera.
        let [heading, _] = heading_and_rise(here, goal);
        let lifted = rolled(goal, here, heading, world.camera.lift_now.into());
        look_from(&mut world.camera, here, lifted);
    } else {
        look_from(&mut world.camera, here, goal);
    }
    if camera.at_once {
        world.camera.settled = true;
    }
}

/// Looks past a rocket to where it flies, from the side that was chosen.
fn homing(world: &mut World, target: ThingId) {
    const AHEAD: i32 = 0x400;
    let (mut here, heading) = (world.camera.place, world.camera.heading);
    let flies = shot_heading(world, target).unwrap_or_else(|| looks(world, target));
    let [x, z] = along(AHEAD, flies).map(|way| way as i16);
    let place = world.thing(target).place();
    let goal = follow(world, target, [place[0].wrapping_add(x), place[1], place[2].wrapping_add(z)]);
    keep_distance(world, &mut here, goal, world.camera.extra, 1.0);
    let wanted = i32::from(world.camera.reach().side).wrapping_add(flies) & 0xfff;
    come_round(world, here, goal, heading, wanted);
}

/// Beside something that was thrown, so far away that both it and the thrower are in the picture, and slowly round it.
fn beside(world: &mut World, target: ThingId) {
    const FURTHEST: i32 = 10_000;
    /// Of twice the way from the thrower.
    const PART: f64 = 1.0 / 3.0;
    const STRAIGHT_ENOUGH: i32 = 0x10;
    if is_frozen(world) {
        return;
    }
    let Some(thrower) = world.battle.player.pig else { return };
    let (mut here, heading) = (world.camera.place, world.camera.heading);
    let goal = halfway_down(world, target);
    let between = distance(world.thing(thrower).place(), goal);
    let wanted = share(between * 2, PART);
    if !world.camera.settled {
        let turn = turn_to(heading, looks(world, thrower));
        if turn != 0 {
            here = turned(here, goal, turn, Axis::Y);
        }
        if turn.abs() <= STRAIGHT_ENOUGH {
            world.camera.extra = distance(here, goal) as i16;
            world.camera.settled = true;
        }
        return finish(world, here, goal, heading);
    }
    let camera = &mut world.camera;
    let nearest = i32::from(camera.extra);
    let far = if wanted < nearest { nearest } else { wanted.min(FURTHEST) };
    camera.side = next_side(camera.side, camera.first_side);
    let way = along(far, camera.side.into()).map(|way| way as i16);
    let [low, high] = camera.bounds;
    for (i, axis) in [0, 2].into_iter().enumerate() {
        let at = way[i].wrapping_add(goal[axis]);
        // As the original asks: the upper end first.
        here[axis] = if at > high { high } else { at.max(low) };
        camera.orbit[i] = here[axis];
    }
    finish(world, here, goal, heading);
}

/// Lets the centre glide after what was thrown, in height only to a place between it and the ground below.
fn halfway_down(world: &mut World, target: ThingId) -> [i16; 3] {
    let place = world.thing(target).place();
    let floor = i32::from(world.ground.height(place[0], place[2]) as i16);
    let height = floor + share(i32::from(place[1]) - floor, THIRD);
    let centre = &mut world.camera.centre;
    centre[1] = centre[1].wrapping_add(share(height - i32::from(centre[1]), SIXTH) as i16);
    centre[0] = glide(centre[0], place[0], THIRD);
    centre[2] = glide(centre[2], place[2], THIRD);
    *centre
}

/// A little further round, but not more than 300h steps from where it began.
fn next_side(side: i16, first: i16) -> i16 {
    const STEP: i16 = 10;
    const FURTHEST: i32 = 0x300;
    const HALF: i16 = 0x800;
    let side = side.wrapping_sub(STEP) & 0xfff;
    let last = i32::from(first) - FURTHEST;
    let gone = i32::from(first) - i32::from(side);
    if first < HALF && side > HALF {
        if gone + FULL_TURN > FURTHEST { (last & 0xfff) as i16 } else { side }
    } else if gone > FURTHEST {
        last as i16
    } else {
        side
    }
}

/// Before its target and to the side, as the portrait but without its distance changing.
fn before(world: &mut World, target: ThingId) {
    let (mut here, heading) = (world.camera.place, world.camera.heading);
    let goal = if world.camera.at_once {
        world.camera.centre = world.thing(target).place();
        world.camera.centre
    } else {
        follow_target(world, target)
    };
    keep_distance(world, &mut here, goal, 0, 1.0);
    let wanted = (looks(world, target) + 0x600) & 0xfff;
    come_round(world, here, goal, heading, wanted);
}

/// To the side of a pig that shoots or strikes: `sides` are the one it jumps to and the one it glides to, as angles to where
/// the pig looks. Once it has jumped it stays there.
fn across(world: &mut World, target: ThingId, sides: [i32; 2]) {
    if world.camera.at_once {
        if !world.camera.settled {
            let heading = (looks(world, target) + sides[0]) & 0xfff;
            let distance = world.camera.reach().distance;
            jump_beside(world, target, distance.into(), heading);
            world.camera.settled = true;
        }
        return;
    }
    let (mut here, heading) = (world.camera.place, world.camera.heading);
    let goal = follow_target(world, target);
    keep_distance(world, &mut here, goal, 0, 1.0);
    let wanted = (looks(world, target) + sides[1]) & 0xfff;
    come_round(world, here, goal, heading, wanted);
}

/// Where the eye is behind a sight, and what it looks along.
struct Sight {
    eye: [i16; 3],
    /// How high the gun points that the pig sits at.
    gun: Option<i32>,
}

/// Through the sight of what the pig holds. The eye hangs on a bone, so the picture sways with the pig.
fn through_sight(world: &mut World, target: ThingId) {
    /// The hand that holds the weapon, and the sight as seen from there.
    const HAND: usize = 5;
    const SIGHT: [i16; 3] = [44, 32, 0];
    let Some(id) = world.battle.player.pig else { return };
    let Kind::Pig(pig) = &world.thing(id).kind else { return };
    let eye = pig.stance.bones[HAND].point(SIGHT);
    look_along(world, target, &Sight { eye, gun: None });
}

/// Over the barrel of a tank or a bunker.
fn through_gun_sight(world: &mut World, target: ThingId) {
    let Some(id) = world.battle.player.pig else { return };
    let Some(shell) = crate::pig::seat(world, id) else { return };
    let (turret, gun) = match &world.thing(shell).kind {
        Kind::Vehicle(vehicle) => (vehicle.turret, vehicle.gun),
        Kind::Building(building) => (building.turret, building.gun),
        _ => return,
    };
    let Some(turret) = turret else {
        // Only a view that jumps there asks the gun where it points; one that glides goes on from a place nobody has written.
        if world.camera.at_once {
            world.stops_here(Fault::NoGunToSee);
        }
        return;
    };
    let eye = world.thing(turret).place();
    look_along(world, target, &Sight { eye, gun: Some(gun.rise.into()) });
}

/// Looks along a sight. The first picture may jump there, the others only follow.
fn look_along(world: &mut World, target: ThingId, sight: &Sight) {
    /// So far before a sight it stands.
    const BEFORE: i32 = 0xa0;
    let (eye, camera) = (sight.eye, world.camera);
    let looks = looks(world, target);
    let aims = if matches!(world.thing(target).kind, Kind::Pig(_)) { i32::from(aims_at(world, target)) } else { 0 };
    let turn = turn_to(camera.heading, looks);
    let [x, z] = along(BEFORE, looks);
    let mut here = camera.place;
    if camera.at_once {
        here = [eye[0].wrapping_add(x as i16), eye[1], eye[2].wrapping_add(z as i16)];
        let over = from_below(camera.rise) - from_below(sight.gun.unwrap_or(aims));
        if over != 0 {
            world.camera.rise = (camera.rise - over) & 0xfff;
        }
        world.camera.heading = (camera.heading + turn) & 0xfff;
    } else {
        // Behind a tank's gun it glides, with a weapon in the hands it is always at the eye, but for the height.
        let part = if sight.gun.is_some() { SIXTH } else { 1.0 };
        here[1] = glide(here[1], eye[1], THIRD);
        for (axis, before) in [(0, x), (2, z)] {
            let over = i32::from(eye[axis]) + before - i32::from(here[axis]);
            here[axis] = if sight.gun.is_some() { here[axis].wrapping_add(share(over, THIRD) as i16) } else { eye[axis] };
        }
        let over = from_below(camera.rise) - from_below(aims);
        world.camera.rise = come_nearer(camera.rise, -over, -over, part);
        world.camera.heading = come_nearer(camera.heading, looks - camera.heading, turn, part);
    }
    world.camera.place = above_ground(&world.ground, here, 0);
}

/// An angle that comes nearer to another by a part of `turn`, and by one step at least as long as they differ. `apart` is by how
/// much they do, whichever way round.
fn come_nearer(angle: i32, apart: i32, turn: i32, part: f64) -> i32 {
    if apart == 0 {
        return angle;
    }
    let by = match share(turn, part) {
        0 => apart.signum(),
        by => by,
    };
    angle.wrapping_add(by) & 0xfff
}

/// Behind the pig, looking wherever the player turns it. Looking up or down it goes a little back, and may go into the ground.
fn around(world: &mut World, target: ThingId) {
    const AHEAD: i32 = 200;
    const OVER_IT: i16 = 400;
    const UP: f64 = -0.125;
    const DOWN: f64 = -0.25;
    /// The distance where the ground does not leave room for the usual one.
    const ROOM: i32 = 1700;
    let mut here = world.camera.place;
    let looks = looks(world, target);
    let pitch = i32::from(world.camera.pitch);
    let back = share(pitch, if pitch < 0 { UP } else { DOWN });
    let ways = [along(AHEAD, looks), along(back, looks)];
    let mut goal = world.thing(target).place();
    goal[1] = goal[1].wrapping_add(OVER_IT);
    for [x, z] in ways {
        goal[0] = goal[0].wrapping_add(x as i16);
        goal[2] = goal[2].wrapping_add(z as i16);
    }
    let goal = follow(world, target, goal);
    let lowest = i32::from(world.ground.height(here[0], here[2]) as i16) + CLEARANCE;
    if i32::from(here[1]) < lowest {
        // Stays so from then on, wherever it goes: nothing sets it back.
        world.camera.reaches[way::AROUND as usize].distance = (ROOM - (lowest - i32::from(here[1]))) as i16;
    }
    keep_distance(world, &mut here, goal, 0, 1.0);
    let [heading, _] = heading_and_rise(here, goal);
    let turn = turn_to(heading, i32::from(world.camera.side) + looks);
    if turn != 0 {
        here = turned(here, goal, turn, Axis::Y);
    }
    let over = from_below(world.camera.rise) - i32::from(world.camera.reach().flattest) - pitch;
    if over != 0 {
        here = rolled(here, goal, heading, -over);
    }
    move_to(world, here, goal);
}
