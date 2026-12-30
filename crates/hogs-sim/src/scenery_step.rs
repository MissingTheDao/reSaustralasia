//! What scenery does by itself, what happens to it when it hits something, and how it goes: a part of [`crate::scenery`].

use crate::ammunition::Contact;
use crate::angles::{along, heading_and_rise};
use crate::body::Shape;
use crate::math::{radians_in_one, short, Matrix, Vector};
use crate::pig::{pig_mut, Pig};
use crate::scenery::{scenery_mut, sort, undisguise};
use crate::thing::{loosen_above, set_moving, set_resting, Kind};
use crate::world::{ThingId, Wish, World};

/// Smokes beside its post, and the usual kind of chimney; see [`sort::CHIMNEYS`].
const TORCH: i32 = 0x39;
const HOUSE_CHIMNEY: i32 = 0x35;

/// The wind before anything showed it.
const NO_WIND: i32 = -0x200;

/// A piece that is knocked off turns over about its own axis by this much in a step.
const TUMBLE: Vector = Vector::new(0.0, 0.0, 0.09);

/// Damage of every knock, in 128ths. It only counts how often something was knocked.
const KNOCK: i32 = 0x10;

/// Falls for so many steps, and the next knock is the last.
const LONG_FALL: i16 = 100;

fn sort_of(world: &World, id: ThingId) -> i32 {
    world.thing(id).number - sort::FIRST
}

/// Sends a body off with a speed and a turn. Angles in the game's steps.
fn throw_turning(world: &mut World, id: ThingId, speed: u32, rise: i32, heading: i32, turn: Vector) {
    if speed == 0 {
        return;
    }
    let way = Matrix::about_y(-radians_in_one(heading)) * Matrix::about_z(radians_in_one(rise));
    let body = &mut world.thing_mut(id).body;
    body.speed = way * Vector::new(speed as f32, 0.0, 0.0);
    if let Some(spin) = &mut body.spin {
        spin.speed = turn;
    }
}

/// One step of a piece of scenery.
pub fn step(world: &mut World, id: ThingId) {
    let scenery = scenery_mut(world, id);
    scenery.course.steps = scenery.course.steps.wrapping_add(1);
    if scenery.rests {
        move_by_itself(world, id);
    }
    wait_to_fall(world, id);
    if world.thing(id).body.moving {
        fall_on(world, id);
    } else {
        scenery_mut(world, id).falls_for = 0;
    }
}

fn move_by_itself(world: &mut World, id: ThingId) {
    match sort_of(world, id) {
        number @ (0x33 | 0x34 | 0x37 | 0x38 | 0x3f) => turn_on(world, id, number),
        sort::RADAR => look_around(world, id),
        sort::LIFT => go_up_and_down(world, id),
        0x3a | 0x3c => swing(world, id),
        number @ (TORCH | HOUSE_CHIMNEY | 0x40) => begin_to_smoke(world, id, number),
        sort::SMOKING => cough(world, id),
        _ => {}
    }
}

/// Lets a piece with an axis stand at an angle about it.
fn show_turn(world: &mut World, id: ThingId, heading: i32, at: i32) {
    let rotation = Matrix::of_angles_y_last([heading.wrapping_sub(0x400) & 0xfff, 0x1000 - at, 0]);
    world.thing_mut(id).body.set_rotation(rotation);
}

/// Sails and wheels.
fn turn_on(world: &mut World, id: ThingId, number: i32) {
    const CREAKS: i32 = 0x34;
    const QUARTER: i32 = 0x400;
    let place = world.thing(id).place();
    let course = &mut scenery_mut(world, id).course;
    course.at += course.by;
    if course.at & (QUARTER - 1) == 0 && number == CREAKS {
        let pitch = (world.random.draw() & 0x1f) as u8 + 0x5f;
        world.sound_at(0x36, 0x1e, pitch, place);
    }
    let course = &mut scenery_mut(world, id).course;
    if course.at > 0xfff {
        course.at -= 0x1000;
    }
    let (heading, at) = (course.heading, course.at);
    show_turn(world, id, heading, at);
}

fn look_around(world: &mut World, id: ThingId) {
    let course = &mut scenery_mut(world, id).course;
    course.heading = course.heading.wrapping_add(course.turns);
    if course.at > 0xfff {
        course.at -= 0x1000;
    }
    let heading = course.heading;
    world.thing_mut(id).set_angles([0, heading.wrapping_sub(0x400) & 0xfff, 0]);
}

fn go_up_and_down(world: &mut World, id: ThingId) {
    const DEPTH: i32 = 0xe0;
    let course = scenery_mut(world, id).course;
    let thing = world.thing_mut(id);
    thing.raise(course.by as i16);
    let height = i32::from(short(thing.body.place.y));
    let end = if course.by < 1 {
        (height < course.home - DEPTH).then_some(course.home - DEPTH)
    } else {
        (height >= course.home).then_some(course.home)
    };
    if let Some(end) = end {
        thing.set_height(end as i16);
        scenery_mut(world, id).course.by = -course.by;
    }
}

/// Goes faster and faster to one side until it is stopped there.
fn swing(world: &mut World, id: ThingId) {
    const FAR: i32 = 0x180;
    const FASTEST: i32 = 0x40;
    let place = world.thing(id).place();
    let mut course = scenery_mut(world, id).course;
    course.at += course.by;
    let goes_up = course.by > 0;
    course.by = if goes_up { (course.by + 4).min(FASTEST) } else { (course.by - 4).max(-FASTEST) };
    let pitch = if goes_up && course.at > FAR {
        course.at = FAR;
        course.by = -2 - (world.random.draw() & 3);
        Some(100)
    } else if !goes_up && course.at < -FAR {
        course.at = -FAR;
        course.by = (world.random.draw() & 3) + 2;
        Some(95)
    } else {
        None
    };
    scenery_mut(world, id).course = course;
    if let Some(pitch) = pitch {
        world.sound_at(0x1e, 0x14, pitch, place);
    }
    show_turn(world, id, course.heading, course.at & 0xfff);
}

/// Smoke once, which goes on by itself from then on. The chimney needs no more steps.
fn begin_to_smoke(world: &mut World, id: ThingId, number: i32) {
    const WAITS: i32 = -1;
    const WISP: i32 = 0x3b;
    const PLUME: i32 = 0x3a;
    let course = &mut scenery_mut(world, id).course;
    if course.by != WAITS {
        return;
    }
    course.by = 0;
    let heading = course.heading;
    let thing = world.thing(id);
    let [mut x, mut y, mut z] = thing.place();
    if number == TORCH {
        let beside = along(0x140, 0x6a0_i32.wrapping_sub(heading) & 0xfff);
        x = x.wrapping_add(beside[0] as i16);
        y = y.wrapping_add(0x200);
        z = z.wrapping_add(beside[1] as i16);
    } else if let Shape::Box { half, .. } = thing.body.shape {
        y = y.wrapping_add(short(half.y));
    }
    let wind = world.wind.unwrap_or(NO_WIND);
    let heading = (-i32::from(wind as i16) - 0x400) & 0xfff;
    let effect = if number == 0x40 { PLUME } else { WISP };
    world.wish(Wish::Smoke { number: effect, from: id, place: [x, y, z], rise: 0, heading: heading as i16 });
    world.thing_mut(id).steps = false;
}

/// Now and then a little fire, and mostly a sound with it.
fn cough(world: &mut World, id: ThingId) {
    if world.random.draw() & 0x7f != 0 {
        return;
    }
    let place = world.thing(id).place();
    world.burst(0x5e, place, 0x200, 0, 0);
    let number = match world.random.draw() & 3 {
        0 => 0x3e,
        1 => 0x3f,
        2 => 0x40,
        _ => return,
    };
    let pitch = (world.random.draw() & 0x1f) as u8 + 90;
    let volume = (world.random.draw() & 0xf) as i16 + 50;
    world.sound_at(number, volume, pitch, place);
}

/// Something below it has gone: after some steps it begins to fall, and larger pieces fly off.
fn wait_to_fall(world: &mut World, id: ThingId) {
    /// The pieces of buildings, but for the last ones.
    const FLIES_OFF: std::ops::Range<i32> = sort::PIECES..0x160;
    if world.thing(id).countdown <= 0 {
        return;
    }
    world.busy = true;
    let thing = world.thing_mut(id);
    thing.countdown -= 1;
    if thing.countdown != 0 {
        return;
    }
    set_moving(world, id);
    if FLIES_OFF.contains(&sort_of(world, id)) {
        let thing = world.thing(id);
        let (turn, heading) = (thing.body.rotation * TUMBLE, thing.angles()[1] & 0xfff);
        let speed = (world.random.draw() & 0x1f) as u32 + 0x46;
        throw_turning(world, id, speed, 0, heading, turn);
    }
}

/// A step of the fall. Whoever hides in it falls, too, and beyond the edge of the map it is over.
fn fall_on(world: &mut World, id: ThingId) {
    let scenery = scenery_mut(world, id);
    if scenery.can_fall {
        scenery.holds = false;
        let hides = scenery.hides;
        if let Some(pig) = hides {
            set_moving(world, pig);
            world.thing_mut(id).gone = true;
        }
        if scenery_mut(world, id).falls_for == 0 {
            world.thing_mut(id).body.settles = false;
        }
        let scenery = scenery_mut(world, id);
        scenery.falls_for = scenery.falls_for.wrapping_add(1);
    } else {
        world.thing_mut(id).gone = true;
    }
    let thing = world.thing_mut(id);
    if is_outside(thing.place()) {
        let [x, z] = thing.last_seen.map(f32::from);
        (thing.body.place.x, thing.body.place.z) = (x, z);
        thing.gone = true;
    }
}

fn is_outside([x, y, z]: [i16; 3]) -> bool {
    const INSIDE: std::ops::RangeInclusive<i16> = -0x3dff..=0x3dff;
    const HEIGHTS: std::ops::RangeInclusive<i16> = -0x7ffe..=0x7ffe;
    !INSIDE.contains(&x) || !HEIGHTS.contains(&y) || !INSIDE.contains(&z)
}

/// It has come down on the ground, or slides over it.
pub fn hit_ground(world: &mut World, id: ThingId, contact: Contact) {
    let place = world.thing(id).place();
    let scenery = *scenery_mut(world, id);
    if scenery.ramp {
        world.thing_mut(id).gone = true;
    }
    if !scenery.rests {
        world.hurt(id, KNOCK);
    }
    thud(world, id, contact, place);
    if sort_of(world, id) == sort::HELMET {
        // A helmet lies where it falls.
        world.thing_mut(id).body.stop();
        set_resting(world, id);
    }
    end_long_fall(world, id);
}

/// It meets another thing, whichever of the two moved.
pub fn hit_thing(world: &mut World, id: ThingId, other: ThingId, contact: Contact) {
    let place = world.thing(id).place();
    match &world.thing(other).kind {
        Kind::Vehicle(vehicle) => {
            // A tank that stands still, or goes on without its driver doing anything, pushes nothing over.
            let is_steered = vehicle.gun.told != 0;
            if is_steered && drives(world, other) {
                run_over(world, id, other, place);
            }
        }
        Kind::Effect(effect) => {
            /// Bursts, but for some that only look like one.
            const BURSTS: std::ops::RangeInclusive<i32> = 0x41..=0x63;
            const HARMLESS: std::ops::RangeInclusive<i32> = 0x5c..=0x61;
            if BURSTS.contains(&effect.number) && !HARMLESS.contains(&effect.number) {
                let damage = crate::pickup::damage_from(world, other, id);
                world.hurt(id, damage);
            }
            return;
        }
        _ => {}
    }
    if world.thing(id).body.moving && !scenery_mut(world, id).rests {
        thud(world, id, contact, place);
        world.hurt(id, KNOCK);
        end_long_fall(world, id);
    }
}

/// Whether the pig at play sits in it.
fn drives(world: &mut World, vehicle: ThingId) -> bool {
    let at_play = world.battle.player.pig.expect("nobody's turn");
    let pig = pig_mut(world, at_play);
    pig.state == Pig::ABOARD[0] && pig.inside == Some(vehicle)
}

fn run_over(world: &mut World, id: ThingId, vehicle: ThingId, place: [i16; 3]) {
    const SPEED: u32 = 0x40;
    if sort_of(world, id) == sort::HELMET {
        world.thing_mut(id).gone = true;
        return;
    }
    if world.thing(id).body.moving || scenery_mut(world, id).rests {
        return;
    }
    set_moving(world, id);
    let [heading, rise] = heading_and_rise(world.thing(vehicle).place(), place);
    let turn = world.thing(id).body.rotation * TUMBLE;
    throw_turning(world, id, SPEED, rise, heading, turn);
}

/// The sound of a hard knock, not more often than every fourth step.
fn thud(world: &mut World, id: ThingId, contact: Contact, place: [i16; 3]) {
    const LOUDEST: i32 = 60;
    const THUD: i32 = 0x1e;
    /// Meant for plants, it seems. A test that can never fail gives it to everything from this kind on, and to no plant before.
    const RUSTLE: i32 = 0x34;
    const FIRST_TO_RUSTLE: i32 = 0x4e;
    let strength = contact.strength();
    if strength <= 10 || scenery_mut(world, id).course.steps <= 3 {
        return;
    }
    let number = if sort_of(world, id) < FIRST_TO_RUSTLE { THUD } else { RUSTLE };
    let pitch = (world.random.draw() & 0x3f) as u8 + 100;
    world.sound_at(number, (strength / 10).min(LOUDEST) as i16, pitch, place);
    scenery_mut(world, id).course.steps = 0;
}

fn end_long_fall(world: &mut World, id: ThingId) {
    if scenery_mut(world, id).falls_for > LONG_FALL {
        let left = world.thing(id).health;
        world.hurt(id, left);
    }
}

/// It goes, with a cloud. What it was to do in the mission is over with it.
pub fn goes(world: &mut World, id: ThingId) {
    let hidden = scenery_mut(world, id).hides;
    if let Some(pig) = hidden {
        // The pig comes to light. Scenery that rests on the disguise stays where it is.
        undisguise(world, pig);
        scenery_mut(world, id).hides = None;
    }
    let holds = hidden.is_none() && scenery_mut(world, id).holds;
    loosen_above(world, id, holds);
    let place = world.thing(id).place().map(|v| v.wrapping_add((world.random.draw() & 0x3f) as i16 - 0x20));
    let scenery = *scenery_mut(world, id);
    if sort_of(world, id) == sort::SMOKING {
        world.burst(0x4b, place, 0x800, 0x2580, 0x1900);
        world.sound_at(0xc, 100, 100, place);
        world.sound_at(0x59, 100, 100, place);
    } else if scenery.is_empty_disguise {
        world.burst(6, place, 1000, 1, 2);
    } else {
        world.burst(0x3e, place, 1000, 1, 2);
    }
    crate::mission::gone(world, id);
}

/// Its smoke ends with it. To be asked just before it is taken out of the world.
pub fn ends(world: &mut World, id: ThingId) {
    let smokes = matches!(sort_of(world, id), HOUSE_CHIMNEY | 0x40 | TORCH);
    if smokes && scenery_mut(world, id).course.by == 0 {
        world.wish(Wish::EndSmoke(id));
    }
}
