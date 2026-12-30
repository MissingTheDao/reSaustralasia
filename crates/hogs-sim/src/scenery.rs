//! Trees, rocks, bridges, wrecks and parachutes, and pigs that look like one of them.

use crate::body::{Body, Pull, Shape};
use crate::math::{short, Vector};
use crate::pig::{pig_mut, Pig};
use crate::thing::{enter_cell, set_resting, Kind, Thing};
use crate::world::{ThingId, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Scenery {
    /// Is falling to pieces.
    pub breaks: bool,
    /// Stands firmly. What does not may fall when something below it goes.
    pub rests: bool,
    /// Lies like a ramp. Such a piece doesn't stay where it falls.
    pub ramp: bool,
    /// Can fall. Others vanish as soon as they move.
    pub can_fall: bool,
    /// Steps it has been falling for.
    pub falls_for: i16,
    /// The pig that hides in it.
    pub hides: Option<ThingId>,
    /// Keeps a burst away from what is behind it.
    pub shields: bool,
    /// Goes without a sign of it: nobody hides there any more.
    pub is_empty_disguise: bool,
    /// What lies on it falls when it goes, even if it rests there.
    pub holds: bool,
    /// Loses that as soon as it breaks.
    pub is_loose: bool,
    /// Health when it is whole.
    pub whole: i32,
    pub course: Course,
}

/// What moves by itself: sails, doors, swings. Angles in the game's steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Course {
    /// Where it looked when it was made.
    pub heading: i32,
    /// How far it has turned or swung, and by how much it goes on in a step.
    pub at: i32,
    pub by: i32,
    /// Turns about itself by this.
    pub turns: i32,
    /// The height a lift comes back to.
    pub home: i32,
    pub steps: i32,
}

/// Numbers of the kinds, counted from the first scenery on.
pub mod sort {
    /// The number of the first one among all things.
    pub const FIRST: i32 = 0x1c;
    pub const HELMET: i32 = 1;
    pub const PARACHUTE: i32 = 0x1d;
    pub const SMOKING: i32 = 0x1f;
    pub const SAILS: [i32; 2] = [0x33, 0x34];
    pub const WHEELS: [i32; 2] = [0x37, 0x38];
    pub const WIND_SIGNS: [i32; 2] = [0x33, 0x37];
    pub const LIFT: i32 = 0x3d;
    pub const SWINGS: [i32; 2] = [0x3a, 0x3c];
    pub const CHIMNEYS: [i32; 2] = [0x35, 0x40];
    pub const RADAR: i32 = 0x41;
    /// Pieces with a slope or of a building from here on.
    pub const PIECES: i32 = 0x6e;
}

/// Kinds a pig can look like: trees and bushes.
fn is_plant(sort: i32) -> bool {
    matches!(sort, 0xe | 0x4c..=0x4e | 0x51..=0x57)
}

/// In 128ths of what the player sees.
fn health(sort: i32) -> i32 {
    let health = match sort {
        0 => 20,
        1 => 200,
        0xc | 0xe => 40,
        0xd | 0x11..=0x14 => 60,
        0xf | 0x10 | 0x16 | 0x1d => 10,
        0x15 | 0x17 | 0x1c | 0x1e..=0x42 => 100,
        0x1b => 150,
        0x43..=0x4b => 1,
        0x51..=0x57 => 80,
        2..=0xb | 0x18..=0x1a | 0x4c..=0x50 | 0x58..=0x6d => 50,
        _ => 60,
    };
    health << 7
}

fn sides(sort: i32) -> [i32; 3] {
    match sort {
        1 => [0x40, 0x40, 0x80],
        0xe => [0xc0, 0xc0, 0x100],
        0x4c | 0x4e => [0xc0, 0x140, 0xc0],
        0x4d => [0x1c0; 3],
        0x4f | 0x50 => [0x80, 0x40, 0x80],
        0x51 => [0xc0, 0x200, 0xc0],
        0x52 => [0xc0, 0x2c0, 0xc0],
        0x53 => [0xc0, 0x5c0, 0xc0],
        0x54 | 0x63 => [0x80, 0x580, 0x80],
        0x55 => [0x100, 0x380, 0x100],
        0x56 => [0x80, 0x140, 0x80],
        0x57 => [0x40, 0xc0, 0x80],
        0x58 | 0x5a => [0x100, 0x140, 0x100],
        0x59 => [0x200, 0x1c0, 0x200],
        0x5b | 0x5d | 0x66 => [0x80, 0x380, 0x80],
        0x5c | 0x64 => [0x80, 0x480, 0x80],
        0x5e | 0x67 => [0x80, 0x400, 0x80],
        0x5f => [0x80, 0x280, 0x80],
        0x60..=0x62 | 0x65 => [0x80, 0x500, 0x80],
        0x68..=0x6d => [0x40, 0x80, 0x40],
        _ => [0x40; 3],
    }
}

/// One by its number among all things.
pub fn create(world: &mut World, number: i32, place: [i16; 3], heading: i32) -> ThingId {
    use sort::*;
    let sort = number - FIRST;
    let mut course = Course { heading, ..Course::default() };
    let mut steps = true;
    match sort {
        0x33 | 0x34 | 0x3f => course.by = 0x10,
        0x37 | 0x38 => course.by = 0x60,
        LIFT => {
            course.by = -0x10 - (world.random.draw() & 7);
            course.home = i32::from(place[1]);
        }
        0x3a | 0x3c => course.by = (world.random.draw() & 3) + 2,
        0x35 | 0x39 | 0x40 => course.by = -1,
        0x3b => course.by = world.random.below(6) * -25,
        RADAR => course.turns = 0x80,
        _ => steps = false,
    }
    if WIND_SIGNS.contains(&sort) {
        // They all show the same wind, more or less.
        world.wind = Some(world.wind.map_or(heading, |wind| (wind + heading) / 2));
    }
    let mut body = Body::upright(30.0, Shape::of_sides(Vector::new(64.0, 64.0, 64.0)));
    body.resize(sides(sort));
    body.pull(Pull::Gravity);
    body.clear = sort == HELMET;
    body.hollow = matches!(sort, 0x68..=0x6d | PARACHUTE);
    (body.grip, body.bounce) = (0.6, 0.4);
    let [x, _, z] = place;
    let mut place = place;
    if matches!(sort, 2 | 4 | 6 | 7 | 9..=0xb) {
        // Parts of bridges stand in the middle of a tile.
        for axis in [0, 2] {
            place[axis] = (place[axis] as u16 & 0xfe00).wrapping_add(0x100) as i16;
        }
    }
    body.place = Vector::of(place);
    let moves = matches!(sort, 0x4c..=0x6b | SMOKING | 0x33 | 0x34 | 0x37 | 0x38 | 0x3f | LIFT | 0x3a | 0x3c | 0x35 | 0x40 | RADAR);
    let scenery = Scenery {
        breaks: sort >= PIECES,
        rests: true,
        can_fall: !moves,
        shields: !matches!(sort, 0x33 | 0x34 | 0x37..=0x39 | 0x3b | LIFT | 0x42),
        holds: true,
        whole: health(sort),
        course,
        ..Scenery::default()
    };
    let mut thing = Thing::new(number, Kind::Scenery(scenery), body);
    thing.active = true;
    thing.last_seen = [x, z];
    thing.health = health(sort);
    thing.steps = steps;
    thing.set_angles([0, heading.wrapping_sub(0x400) & 0xfff, 0]);
    let id = world.add(thing);
    enter_cell(world, id);
    id
}

pub fn scenery_mut(world: &mut World, id: ThingId) -> &mut Scenery {
    match &mut world.thing_mut(id).kind {
        Kind::Scenery(scenery) => scenery,
        other => panic!("no scenery: {other:?}"),
    }
}

/// Hurts it. A pig that hides in it gets what is left over.
pub fn hurt(world: &mut World, id: ThingId, damage: i32) {
    let thing = world.thing_mut(id);
    if thing.fixed || damage == 0 {
        return;
    }
    thing.health -= damage;
    let (health, place, number, is_moving) = (thing.health, thing.place(), thing.number - sort::FIRST, thing.body.moving);
    let scenery = *scenery_mut(world, id);
    if damage > 0x7f {
        let shows = [(0x43..0x4c).contains(&number), scenery.hides.is_some()];
        for _ in shows.into_iter().filter(|&shows| shows) {
            world.wish(crate::world::Wish::HealthNumber { place, side: 0, health: damage >> 7, is_gain: false });
        }
    }
    crate::hurt::record(world).broken += damage;
    if health < 0x80 {
        if let Some(pig) = scenery.hides {
            let rest = health / 0x80 * -0x80;
            if rest > 0 {
                world.hurt(pig, rest);
                undisguise(world, pig);
                scenery_mut(world, id).hides = None;
            }
        }
        let thing = world.thing_mut(id);
        thing.health = 0;
        thing.gone = true;
        if is_moving || scenery.is_loose {
            scenery_mut(world, id).holds = false;
        }
    } else if scenery.can_fall && scenery.rests && health < (crate::scenery::health(number) << 1) / 3 {
        // It comes off, and bears a quarter more than it did.
        scenery_mut(world, id).rests = false;
        world.thing_mut(id).health = scenery.whole / 4 + health;
    }
}

/// The pig turns into the kind of plant that is nearest, or into the usual one if a crate is nearer than that.
pub fn disguise(world: &mut World, id: ThingId) {
    const FAR: i32 = 0x2000;
    const USUAL: i32 = 0x2a;
    let pig = pig_mut(world, id);
    if pig.state != 0 || pig.is_disguised {
        return;
    }
    let (place, heading) = (world.thing(id).place(), world.thing(id).angles()[1]);
    let away = |other: ThingId| crate::angles::distance(place, world.thing(other).place()) as u32;
    let (mut number, mut nearest) = (None, FAR as u32);
    for &other in &world.order {
        let thing = world.thing(other);
        if matches!(thing.kind, Kind::Scenery(_)) && is_plant(thing.number - sort::FIRST) && away(other) < nearest {
            (number, nearest) = (Some(thing.number), away(other));
        }
    }
    if number.is_some() && world.pickups.iter().any(|&other| away(other) < nearest) {
        number = None;
    }
    let plant = create(world, number.unwrap_or(USUAL), place, heading);
    scenery_mut(world, plant).hides = Some(id);
    let half = |thing: &Thing| if let Shape::Box { half, .. } = thing.body.shape { short(half.y) } else { 0 };
    let up = half(world.thing(plant)).wrapping_sub(half(world.thing(id)));
    let thing = world.thing_mut(plant);
    thing.raise(up);
    thing.health = 20 << 7;
    let thing = world.thing_mut(id);
    thing.active = false;
    thing.body.hollow = true;
    thing.body.stop();
    set_resting(world, id);
    let pig = pig_mut(world, id);
    (pig.is_disguised, pig.disguise) = (true, Some(plant));
}

pub fn undisguise(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    if pig.state != 0 || !pig.is_disguised {
        return;
    }
    pig.is_disguised = false;
    if let Some(plant) = pig.disguise.take().filter(|&plant| world.exists(plant) && !world.thing(plant).gone) {
        scenery_mut(world, plant).is_empty_disguise = true;
        world.thing_mut(plant).gone = true;
    }
    let thing = world.thing_mut(id);
    thing.active = true;
    thing.body.hollow = false;
    world.hold_turn();
}

/// So that nobody has to know which state hides a pig.
pub fn is_hidden(pig: &Pig) -> bool {
    pig.is_disguised || pig.inside.is_some()
}
