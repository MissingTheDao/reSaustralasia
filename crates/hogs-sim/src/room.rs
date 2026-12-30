//! Where a pig fits in: how high it stands at a place, whether something is in its way there, what happens when it takes a
//! step into something.

use crate::angles::along;
use crate::body::Shape;
use crate::contact::{Found, Search};
use crate::math::{short, Vector};
use crate::physics;
use crate::pig::pig_mut;
use crate::stage::State;
use crate::world::{ThingId, World};

/// The pig at play does not leave this part of the map on foot.
const FIELD: i16 = 0x3000;

/// Half the height of a pig's box.
pub(crate) fn half_height(world: &World, id: ThingId) -> i16 {
    match world.thing(id).body.shape {
        Shape::Box { half, .. } => short(half.y),
        other => panic!("a pig without a box: {other:?}"),
    }
}

/// The height of a pig's middle when it stands on the ground at a place.
pub fn standing_height(world: &World, id: ThingId, x: i16, z: i16) -> i16 {
    (world.ground.height(x, z) as i16).wrapping_add(half_height(world, id))
}

/// Puts a pig on top of the ground below it.
pub fn stand_on_ground(world: &mut World, id: ThingId) {
    let [x, _, z] = world.thing(id).place();
    let height = standing_height(world, id, x, z);
    world.thing_mut(id).set_height(height);
}

/// Notes whether the pig has the ground below its feet, or as good as that.
pub fn feel_ground(world: &mut World, id: ThingId) {
    const NEARLY: i32 = 0x20;
    let [x, y, z] = world.thing(id).place();
    let stands = i32::from(standing_height(world, id, x, z));
    pig_mut(world, id).on_ground = i32::from(y) < stands + NEARLY;
}

/// All that the pig touches where it is now. What the ground is like there is remembered, as after every such question.
fn touched(world: &mut World, id: ThingId) -> Found {
    let mut body = world.thing(id).body.clone();
    let found = Search { world, me: id, is_burst: false, before: None, lifts: false }.all(&mut body);
    world.thing_mut(id).body.place = body.place;
    remember_surface(world, &found);
    found
}

fn remember_surface(world: &mut World, found: &Found) {
    if let Some(surface) = found.surface {
        world.underfoot = surface;
    }
}

fn is_only_ground(found: &Found) -> bool {
    matches!(found.meetings.as_slice(), [meeting] if meeting.with.is_none())
}

fn is_free(found: &Found) -> bool {
    found.meetings.is_empty() || is_only_ground(found)
}

/// Whether nothing but the ground touches the pig if it stands at another place.
pub fn has_room(world: &mut World, id: ThingId, x: i16, z: i16) -> bool {
    let place = world.thing(id).body.place;
    let height = standing_height(world, id, x, z);
    world.thing_mut(id).body.place = Vector::of([x, height, z]);
    let is_free = is_free(&touched(world, id));
    world.thing_mut(id).body.place = place;
    is_free
}

/// How high the pig would stand at a place, on the ground or on top of what is there. It is tried in large steps upwards.
/// The original then meant to try from there in small ones, but the first of them is free already.
pub fn free_height(world: &mut World, id: ThingId, x: i16, z: i16) -> i16 {
    const STEP: i16 = 0x80;
    let place = world.thing(id).body.place;
    let mut height = standing_height(world, id, x, z);
    loop {
        world.thing_mut(id).body.place = Vector::of([x, height, z]);
        if touched(world, id).meetings.iter().all(|meeting| meeting.with.is_none()) {
            break;
        }
        height = height.wrapping_add(STEP);
    }
    world.thing_mut(id).body.place = place;
    height
}

/// Lifts a pig that is inside of something, in steps, until it touches nothing or has gone far enough. Whether it is free.
pub fn lift_out(world: &mut World, id: ThingId) -> bool {
    const STEP: f32 = 32.0;
    const FAR: f32 = 128.0;
    if touched(world, id).meetings.is_empty() {
        return true;
    }
    let taller = |shape: Shape, by: f32| match shape {
        Shape::Box { half, .. } => {
            let up = half.y + by;
            Shape::of_sides(Vector::new(half.x + half.x, up + up, half.z + half.z))
        }
        other => other,
    };
    // Everything it may reach on the way up is looked for once.
    let mut body = world.thing(id).body.clone();
    body.shape = taller(body.shape, FAR);
    let near = Search { world, me: id, is_burst: false, before: None, lifts: false }.near(&body);
    // Back again. The last bits of the sides are lost.
    body.shape = taller(body.shape, -FAR);
    world.thing_mut(id).body.shape = body.shape;
    let start = body.place.y;
    let mut up = STEP;
    loop {
        body.place.y = up + start;
        world.thing_mut(id).body.place.y = body.place.y;
        let found = Search { world, me: id, is_burst: false, before: None, lifts: false }.among(&mut body, &near);
        world.thing_mut(id).body.place = body.place;
        remember_surface(world, &found);
        up += STEP;
        let is_free = found.meetings.is_empty();
        if is_free || up > FAR {
            return is_free;
        }
    }
}

/// To which side a pig slips past something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// What came of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tread {
    /// It is at the edge of the field and goes no further.
    AtEdge,
    /// Something is in the way. It stays where it was.
    Blocked,
    /// It is at the new place, and there is nothing below it.
    OverEdge,
    /// It has got on, straight ahead or a little to the side.
    Moved,
}

/// The pig at play must not leave the field while its turn is on.
fn is_kept_in(world: &World, id: ThingId) -> bool {
    world.battle.player.pig == Some(id) && world.stage.state != State::Settles
}

/// Keeps a place inside of the field, for the pig at play.
pub(crate) fn kept_in(world: &World, id: ThingId, at: [i32; 2]) -> [i32; 2] {
    let edge = i32::from(FIELD);
    if is_kept_in(world, id) { at.map(|v| v.clamp(-edge, edge)) } else { at }
}

/// Where the pig comes to on a way in the direction `angle`.
fn from_here(world: &World, id: ThingId, way: i32, angle: i32) -> [i16; 2] {
    let [x, _, z] = world.thing(id).place();
    let [dx, dz] = along(way, angle);
    [x.wrapping_add(dx as i16), z.wrapping_add(dz as i16)]
}

fn put(world: &mut World, id: ThingId, [x, z]: [i16; 2]) {
    let place = &mut world.thing_mut(id).body.place;
    (place.x, place.z) = (f32::from(x), f32::from(z));
}

/// Goes `by` ahead, or back, where the way was not found free before. What the pig walks into is noted, to be told later. It
/// climbs on what is low enough, and slips past what it only touches with one side.
pub fn step_into(world: &mut World, id: ThingId, by: i16) -> Tread {
    /// So far down there has to be something.
    const SLACK: f32 = 32.0;
    let looks = pig_mut(world, id).looks;
    let goal = from_here(world, id, i32::from(by), looks);
    let goal = kept_in(world, id, goal.map(i32::from)).map(|v| v as i16);
    let [x, _, z] = world.thing(id).place();
    if is_kept_in(world, id) && goal == [x, z] {
        pig_mut(world, id).dodges = None;
        return Tread::AtEdge;
    }
    let start = world.thing(id).body.place;
    put(world, id, goal);
    let found = touched(world, id);
    physics::note(world, id, &found);
    if is_only_ground(&found) {
        stand_on_ground(world, id);
    } else if !found.meetings.is_empty() {
        match climb(world, id, start) {
            Climb::NotNow => {
                world.thing_mut(id).body.place = start;
                return Tread::Blocked;
            }
            Climb::TooHigh => return slip_past(world, id, by, start),
            Climb::OnTop => {}
        }
    } else {
        world.thing_mut(id).body.place.y = start.y - SLACK;
        let below = touched(world, id);
        world.thing_mut(id).body.place.y = start.y;
        if below.meetings.is_empty() {
            pig_mut(world, id).dodges = None;
            return Tread::OverEdge;
        }
        if is_only_ground(&below) {
            stand_on_ground(world, id);
        }
    }
    pig_mut(world, id).dodges = None;
    Tread::Moved
}

enum Climb {
    OnTop,
    TooHigh,
    /// Once in a step is enough.
    NotNow,
}

/// Tries to stand on what is in the way at the new place: from above down to where the pig came from.
fn climb(world: &mut World, id: ThingId, start: Vector) -> Climb {
    const HIGHEST: f32 = 128.0;
    const STEP: f32 = 32.0;
    let pig = pig_mut(world, id);
    if pig.climbed_ago == 0 {
        return Climb::NotNow;
    }
    pig.climbed_ago = 0;
    let top = start.y + HIGHEST;
    let mut down = 0.0f32;
    let mut free_steps = 0;
    let last = loop {
        world.thing_mut(id).body.place.y = top - down;
        let found = touched(world, id);
        down += STEP;
        if !found.meetings.is_empty() {
            break Some(found);
        }
        free_steps += 1;
        if down > HIGHEST {
            break None;
        }
    };
    if free_steps > 0 {
        // The one before was still free. Also where nothing was in the way down to the old height, it goes up by one.
        world.thing_mut(id).body.place.y += STEP;
        return Climb::OnTop;
    }
    if last.is_some_and(|found| is_only_ground(&found)) {
        stand_on_ground(world, id);
        return Climb::OnTop;
    }
    Climb::TooHigh
}

/// Looks whether there is room beside the pig, and goes a little to that side. Once it has chosen a side it keeps to it, until it
/// has got past or has tried in vain for a while.
fn slip_past(world: &mut World, id: ThingId, by: i16, start: Vector) -> Tread {
    const ASIDE: i32 = 8;
    const PATIENCE: u8 = 25;
    const QUARTER: i32 = 0x400;
    let looks = pig_mut(world, id).looks;
    let angle = |side: Side| match side {
        Side::Left => (looks + QUARTER) & 0xfff,
        Side::Right => (looks - QUARTER) & 0xfff,
    };
    let way = (i32::from(by) * 2).abs();
    let is_blocked = [Side::Left, Side::Right].map(|side| {
        world.thing_mut(id).body.place = start;
        let goal = from_here(world, id, way, angle(side));
        let is_outside = is_kept_in(world, id) && goal.iter().any(|v| !(-FIELD..=FIELD).contains(v));
        put(world, id, goal);
        !is_free(&touched(world, id)) || is_outside
    });
    world.thing_mut(id).body.place = start;
    let pig = pig_mut(world, id);
    let side = match (is_blocked, pig.dodges) {
        ([false, _], None | Some(Side::Left)) => Side::Left,
        ([_, false], None | Some(Side::Right)) => Side::Right,
        _ => {
            if is_blocked != [true, true] {
                pig.dodged_in_vain = pig.dodged_in_vain.wrapping_add(1);
                if pig.dodged_in_vain > PATIENCE {
                    pig.dodges = None;
                }
            }
            return Tread::Blocked;
        }
    };
    (pig.dodges, pig.dodged_in_vain) = (Some(side), 0);
    let goal = from_here(world, id, ASIDE, angle(side));
    put(world, id, goal);
    Tread::Moved
}
