//! One step of the whole battle for its things: the bodies move, all are told what they have met, each does its own step, and
//! those that are done for go.

use crate::ammunition::{self, Contact, Touch};
use crate::clouds::Known;
use crate::physics::{self, Impact, Manner};
use crate::pickup;
use crate::thing::{leave_cell, Kind};
use crate::vehicle::{building_mut, vehicle_mut};
use crate::world::{ThingId, Wish, World};
use crate::{arrivals, bursts, clouds, drive, fish, flight, guns, makers, mission, pig_meets, planes, pig_step, scenery_step};

pub fn step(world: &mut World) {
    world.busy = false;
    physics::step(world);
    tell(world);
    // Things have rising numbers, in the order they came. The next one is chosen before the step: what comes in the step of
    // the last one has to wait. If the chosen one goes in the meantime, the one behind it follows.
    let behind = |world: &World, id: ThingId| world.order.iter().copied().find(|&other| other > id);
    let mut current = world.order.first().copied();
    while let Some(id) = current {
        let next = behind(world, id);
        let place = clouds::place_of(world, id);
        if world.thing(id).steps {
            step_one(world, id);
        }
        // An effect may have lost its place to one that it began itself. Then that one is looked at.
        let id = place.and_then(|place| clouds::at_place(world, place)).unwrap_or(id);
        if world.exists(id) {
            if world.thing(id).gone {
                go(world, id);
                end(world, id);
            } else {
                notice_place(world, id);
            }
        }
        current = next.and_then(|next| if world.exists(next) { Some(next) } else { behind(world, next) });
    }
}

fn step_one(world: &mut World, id: ThingId) {
    match world.thing(id).kind {
        Kind::Pig(_) => pig_step::step(world, id),
        Kind::Pickup(_) => pickup::step(world, id),
        Kind::Scenery(_) => scenery_step::step(world, id),
        Kind::Vehicle(ref vehicle) if vehicle.flight.is_some() => planes::step(world, id),
        Kind::Vehicle(_) => drive::step(world, id),
        Kind::Building(_) => guns::step_building(world, id),
        Kind::Ammunition(_) => flight::step(world, id),
        Kind::Fish(_) => fish::step(world, id),
        Kind::Effect(_) => clouds::step(world, id),
        Kind::Marker(_) => makers::step_marker(world, id),
        Kind::Passive => {}
    }
}

/// Whether a thing has moved since its last step, and with that perhaps to another tile.
fn notice_place(world: &mut World, id: ThingId) {
    // The camera is one of the things in the original, but it is nowhere.
    let thing = world.thing(id);
    let [x, _, z] = thing.place();
    if matches!(thing.kind, Kind::Passive) || thing.last_seen == [x, z] {
        return;
    }
    let tile = |v: i16| (i32::from(v) + 0x4000) >> 9;
    if [x, z].map(tile) == thing.last_seen.map(tile) {
        world.thing_mut(id).last_seen = [x, z];
    } else {
        mission::moved(world, id);
    }
}

/// Tells the things what they ran into, the last meeting first. What comes of one may add others, which are told at once.
pub fn tell(world: &mut World) {
    while let Some(impact) = world.impacts.pop() {
        let Impact { thing, with, normal, place, force, manner } = impact;
        let sort = match manner {
            Manner::Lands => Touch::Rests,
            Manner::Strikes => Touch::Hits,
            Manner::Rises => Touch::Leaves,
        };
        let contact = Contact { normal, place, force, sort };
        let known = [Some(thing), with].map(|id| id.map(|id| Known::new(world, id)));
        match with {
            None => meet_ground(world, thing, contact),
            Some(other) => {
                meet_thing(world, thing, other, contact);
                if let [Some(thing), Some(other)] = known.map(|known| known?.now(world)) {
                    meet_thing(world, other, thing, contact);
                }
            }
        }
        // Nobody hears any more of those that are done for.
        for known in known.into_iter().flatten() {
            if let Some(id) = known.now(world).filter(|&id| world.thing(id).gone) {
                physics::forget(world, id);
            }
        }
    }
}

fn meet_ground(world: &mut World, id: ThingId, contact: Contact) {
    /// Planes, and what they become when they touch the ground.
    const PLANES: [i32; 2] = [5, 6];
    const WRECK: i32 = 3;
    match world.thing(id).kind {
        Kind::Pig(_) => pig_meets::ground(world, id, contact),
        Kind::Pickup(_) => pickup::hit_ground(world, id, contact.place),
        Kind::Scenery(_) => scenery_step::hit_ground(world, id, contact),
        Kind::Ammunition(_) => ammunition::hit_ground(world, id, contact),
        Kind::Vehicle(_) => {
            let vehicle = vehicle_mut(world, id);
            if PLANES.contains(&vehicle.sort) {
                vehicle.state = WRECK;
            }
        }
        Kind::Building(_) | Kind::Fish(_) | Kind::Effect(_) | Kind::Marker(_) | Kind::Passive => {}
    }
}

fn meet_thing(world: &mut World, id: ThingId, other: ThingId, contact: Contact) {
    match world.thing(id).kind {
        Kind::Pig(_) => pig_meets::thing(world, id, other, contact),
        Kind::Pickup(_) => pickup::hit_thing(world, id, other),
        Kind::Scenery(_) => scenery_step::hit_thing(world, id, other, contact),
        Kind::Ammunition(_) => ammunition::hit_thing(world, id, other, contact),
        Kind::Vehicle(_) | Kind::Building(_) => meet_burst(world, id, other),
        Kind::Fish(_) | Kind::Effect(_) | Kind::Marker(_) | Kind::Passive => {}
    }
}

/// Of all that a vehicle or building meets only bursts do it any harm.
fn meet_burst(world: &mut World, id: ThingId, other: ThingId) {
    const CLANG: i32 = 0x1d;
    let Kind::Effect(effect) = &world.thing(other).kind else { return };
    if !matches!(effect.number, 0x41..=0x5b | 0x62 | 0x63) {
        return;
    }
    let damage = pickup::damage_from(world, other, id) / 128 * 128;
    world.hurt(id, damage);
    let place = world.thing(id).place();
    if matches!(world.thing(id).kind, Kind::Vehicle(_)) {
        world.wish(Wish::Sound { number: CLANG, volume: 80, pan: 0, pitch: 100, place: Some(place), sort: 2 });
    } else if matches!(building_mut(world, id).sort, 0 | 3) && world.random.draw() & 1 == 0 {
        world.sound_at(CLANG, 100, 100, place);
    }
}

/// The last thing it does.
fn go(world: &mut World, id: ThingId) {
    match world.thing(id).kind {
        Kind::Pickup(_) => pickup::leave(world, id),
        Kind::Scenery(_) => scenery_step::goes(world, id),
        Kind::Vehicle(_) => makers::vehicle_goes(world, id),
        Kind::Building(_) => makers::building_goes(world, id),
        Kind::Ammunition(_) => bursts::burst(world, id),
        Kind::Pig(_) | Kind::Fish(_) | Kind::Effect(_) | Kind::Marker(_) | Kind::Passive => {}
    }
}

/// Takes a thing out of the world. All that knows it forgets it, and its sound ends.
pub fn end(world: &mut World, id: ThingId) {
    match world.thing(id).kind {
        Kind::Pig(_) => arrivals::ends(world, id),
        Kind::Scenery(_) => scenery_step::ends(world, id),
        Kind::Building(_) => makers::building_ends(world, id),
        Kind::Vehicle(_) => drive::ends(world, id),
        Kind::Marker(_) => makers::marker_ends(world, id),
        Kind::Pickup(_) | Kind::Ammunition(_) | Kind::Fish(_) | Kind::Effect(_) | Kind::Passive => {}
    }
    take_out(world, id);
}

/// It is not in the world any more, and nobody knows it.
pub(crate) fn take_out(world: &mut World, id: ThingId) {
    clouds::ended(world, id);
    if planes::is_plane(world, id) {
        world.battle.has_plane = world.order.iter().any(|&other| other != id && planes::is_plane(world, other));
    }
    physics::forget(world, id);
    leave_cell(world, id);
    for other in world.order.clone() {
        let thing = world.thing_mut(other);
        thing.tied_to = thing.tied_to.filter(|&tied| tied != id);
        thing.tied_before = thing.tied_before.filter(|&tied| tied != id);
        if let Kind::Fish(fish) = &mut thing.kind {
            fish.follows = fish.follows.filter(|&followed| followed != id);
        }
    }
    if world.camera.looks_at() == Some(id) {
        world.look_at(None);
    }
    let sound = match &world.thing(id).kind {
        Kind::Pig(pig) => pig.sound,
        Kind::Vehicle(vehicle) => vehicle.sound,
        Kind::Ammunition(shot) => shot.sound,
        _ => None,
    };
    if let Some(sound) = sound {
        world.wish(Wish::EndSound(sound));
    }
    world.remove(id);
}
