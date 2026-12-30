//! Bursts and clouds of gas that reach out: whom they reach, how hard they throw it, and that both are told of it. What all
//! effects look like is in [`crate::clouds`].

use crate::body::{Body, Shape};
use crate::contact::{touch, touch_ground, Before, Meeting, Search};
use crate::math::{coarse_inverse_root, whole, Matrix, Vector};
use crate::physics::{Impact, Manner};
use crate::pig::pig_mut;
use crate::thing::{set_moving, Effect, Kind};
use crate::world::{ThingId, World};
use std::ops::RangeInclusive;

/// Numbers of those that reach out.
pub const REACHING: RangeInclusive<i32> = 0x42..=0x62;
/// Of these the clouds: they throw nobody and creep round whatever stands in their way.
const CLOUDS: RangeInclusive<i32> = 0x5d..=0x60;

/// Finds all that is near enough and not behind something, throws it and notes the meetings.
pub fn reach_out(world: &mut World, id: ThingId) {
    let Kind::Effect(effect) = world.thing(id).kind else { panic!("not an effect") };
    let is_cloud = CLOUDS.contains(&effect.number);
    let mut ball = world.thing(id).body.clone();
    ball.hollow = false;
    // As long as it reaches out it is as solid as any other: what is thrown away from under it shakes it, too.
    world.thing_mut(id).body.hollow = false;
    let centre = ball.place;
    let before = Some(Before { place: centre, rotation: Matrix::ONE });
    let found = Search { world, me: id, is_burst: true, before, lifts: false }.all(&mut ball);
    world.thing_mut(id).body.place = ball.place;
    if let Some(surface) = found.surface {
        world.underfoot = surface;
    }
    for (i, meeting) in found.meetings.iter().enumerate() {
        if !is_cloud && is_sheltered(world, centre, &found.meetings, i) {
            continue;
        }
        world.impacts.push(Impact {
            thing: id,
            with: meeting.with,
            normal: meeting.touch.normal,
            place: meeting.touch.place,
            force: 0.0,
            manner: Manner::Lands,
        });
        if let Some(other) = meeting.with.filter(|_| !is_cloud) {
            throw(world, other, centre, effect);
        }
    }
    world.thing_mut(id).body.hollow = true;
}

/// Whether something else that was met stands between the centre and this one: seen from the centre, and from a little above it.
fn is_sheltered(world: &mut World, centre: Vector, met: &[Meeting], i: usize) -> bool {
    const ABOVE: f32 = 128.0;
    hides(world, centre, met, i) && hides(world, Vector { y: centre.y + ABOVE, ..centre }, met, i)
}

/// A line of sight that ends in the ground counts as a touch of it: what falls next feels that tile.
fn hides(world: &mut World, from: Vector, met: &[Meeting], i: usize) -> bool {
    // The ground itself has no place that could be hidden: its body lies at the middle of the map.
    let target = met[i].with.map_or(Vector::ZERO, |id| world.thing(id).body.place);
    let mut line = Body::stiff(0.0, Shape::Line { length: 1.0 });
    line.place = target;
    let before = Before { place: from, rotation: Matrix::ONE };
    for (_, other) in met.iter().enumerate().filter(|(k, _)| *k != i) {
        let is_hidden = match other.with {
            None => match touch_ground(&world.ground, &mut line, Some(&before), false, false) {
                Some(landing) => {
                    world.underfoot = landing.surface.unwrap_or(world.underfoot);
                    true
                }
                None => false,
            },
            Some(other) => shelters(world, other) && touch(&world.thing(other).body, &line, Some(&before)).is_some(),
        };
        if is_hidden {
            return true;
        }
    }
    false
}

/// Of the boxes only those that are made to: trees and buildings do, and fish; pigs don't.
fn shelters(world: &World, id: ThingId) -> bool {
    let thing = world.thing(id);
    match &thing.kind {
        Kind::Effect(_) => false,
        Kind::Scenery(scenery) => scenery.shields,
        Kind::Vehicle(vehicle) => vehicle.shields,
        Kind::Pig(_) | Kind::Pickup(_) | Kind::Ammunition(_) => !matches!(thing.body.shape, Shape::Box { .. }),
        _ => true,
    }
}

/// Throws one thing. What stands firmly stays where it is.
fn throw(world: &mut World, id: ThingId, from: Vector, effect: Effect) {
    let stays = match &world.thing(id).kind {
        Kind::Vehicle(_) | Kind::Building(_) => true,
        Kind::Scenery(scenery) => scenery.rests,
        // The original looks at a part of the address of the parachute here.
        Kind::Pickup(pickup) => pickup.parachute.is_some(),
        Kind::Effect(_) | Kind::Marker(_) => true,
        _ => false,
    };
    if stays {
        return;
    }
    set_moving(world, id);
    let body = &world.thing(id).body;
    let way = push(from, body.place, effect) / body.mass;
    if matches!(world.thing(id).kind, Kind::Pig(_)) {
        let turn = (whole(way.length()) as i32).wrapping_mul(2);
        let turn = if world.random.draw() & 1 == 0 { -turn } else { turn };
        let pig = pig_mut(world, id);
        pig.spins = pig.spins.wrapping_add(turn);
    }
    let body = &mut world.thing_mut(id).body;
    body.speed = body.speed + way;
}

/// The push for one at this place: a quarter of the force is left at the edge, and upwards it counts double.
fn push(from: Vector, to: Vector, effect: Effect) -> Vector {
    let way = to - from;
    let direction = if way == Vector::ZERO { Vector::UP } else { way * coarse_inverse_root(way.length_squared()) };
    let force = effect.force as f32;
    let left = force - force * 3.0 * way.length() / (effect.reach as f32 * 4.0);
    let push = direction * left;
    Vector { y: left + left, ..push }
}
