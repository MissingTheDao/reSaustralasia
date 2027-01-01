//! Planes: those that somebody calls to a place, and the one that crosses the sky now and then.

use crate::ammunition::{self, Launch};
use crate::angles::{along, distance, heading_and_rise};
use crate::body::Shape;
use crate::makers::{self, Flight};
use crate::math::{whole, Matrix, Vector};
use crate::pickup;
use crate::pig::pig_mut;
use crate::thing::{set_moving, Kind};
use crate::vehicle::vehicle_mut;
use crate::world::{ThingId, View, Wish, World};

/// The first vehicle among all things.
const FIRST: i32 = 0x1bd;
/// The large plane, which flies higher than the others.
const BIG: i32 = 5;

pub(crate) fn is_plane(world: &World, id: ThingId) -> bool {
    matches!(&world.thing(id).kind, Kind::Vehicle(vehicle) if matches!(vehicle.sort, 5 | 6))
}

/// The height of the highest ground there is on the map.
fn highest_ground(world: &World) -> i16 {
    world.ground.heights.iter().copied().max().unwrap_or(0).wrapping_mul(2)
}

/// Lets a plane come to the place the pig has chosen, from the direction it has chosen. The camera waits for it there.
pub fn call_plane(world: &mut World, id: ThingId, sort: i32, errand: i32) -> ThingId {
    const FAR: i32 = 0x4000;
    const SPEED: i32 = 0x80;
    const VIEW: i32 = 0x1000;
    let pig = pig_mut(world, id);
    let (target, from) = (pig.target, i32::from(pig.target_heading));
    let height = highest_ground(world).wrapping_add(if sort == BIG { 0x800 } else { 0x200 });
    let beside = |[x, z]: [i32; 2]| [target[0].wrapping_add(x as i16), height, target[2].wrapping_add(z as i16)];
    let start = beside(along(FAR, (-from - 0x400) & 0xfff));
    let plane = makers::vehicle(world, FIRST + sort, start, from, Some(Flight { speed: SPEED, errand, ..Flight::default() }));
    send_to(world, plane, target);
    world.look_at(Some(plane));
    world.view(View::Bullet, true);
    world.camera.place = beside(along(VIEW, -from & 0xfff));
    plane
}

/// Turns a plane towards a place. From now on it goes there in a straight line.
fn send_to(world: &mut World, plane: ThingId, target: [i16; 3]) {
    let [heading, _] = heading_and_rise(world.thing(plane).place(), target);
    world.thing_mut(plane).set_angles([0, -heading & 0xfff, 0]);
    // The angle comes back from the turned body, a little cut off.
    let turned = world.thing(plane).angles()[1];
    let vehicle = vehicle_mut(world, plane);
    let [x, z] = along(vehicle.speed, -turned & 0xfff);
    vehicle.target = target;
    vehicle.way = [x as i16, 0, z as i16];
}

/// A plane without an errand flies over the battle, from somewhere at the edge and more or less over its middle.
pub fn cross_sky(world: &mut World, sort: i32, errand: i32) -> ThingId {
    const EDGE: i16 = 0x3000;
    const HIGH: i16 = 0x1200;
    const SPEED: i32 = 0x40;
    let lot = &mut world.random;
    let along_x = lot.draw() & 1 != 0;
    let other = lot.below(i32::from(EDGE)) as i16;
    let [mut x, mut z] = if along_x { [other, EDGE] } else { [EDGE, other] };
    for side in [&mut x, &mut z] {
        if lot.draw() & 1 == 0 {
            *side = -*side;
        }
    }
    let aside = (lot.draw() & 0x3ff) - 0x200;
    let place = [x, highest_ground(world).wrapping_add(HIGH), z];
    let [heading, _] = heading_and_rise(place, [0; 3]);
    makers::vehicle(world, FIRST + sort, place, (aside + heading) & 0xfff, Some(Flight { speed: SPEED, errand, ..Flight::default() }))
}

/// The distance along the ground.
fn flat_distance(from: [i16; 3], [x, _, z]: [i16; 3]) -> i32 {
    distance(from, [x, from[1], z])
}

/// Its engine gets louder as it comes. The first steps go by unheard.
fn sound_engine(world: &mut World, id: ThingId, only_while_it_comes: bool) {
    const UNHEARD: i16 = 0x18;
    const ENGINE: i32 = 10;
    let vehicle = vehicle_mut(world, id);
    let (most, sound, goes) = (vehicle.loudness, vehicle.sound, vehicle.state == GOES);
    let Some(flight) = &mut vehicle.flight else { return };
    if flight.volume >= most + UNHEARD || only_while_it_comes && goes {
        return;
    }
    flight.volume += 4;
    let volume = flight.volume;
    // The big one sounds the higher the faster it flies, and so does every one that brings nothing.
    let pitch = if vehicle.sort == BIG || !only_while_it_comes { (vehicle.speed / 2 + 80).min(160) as u8 } else { 100 };
    if volume == UNHEARD {
        world.wish(Wish::SoundOf { number: ENGINE, volume: 0, pitch, thing: id });
    }
    if let Some(sound) = sound {
        world.wish(Wish::TuneSound { sound, volume: Some((volume - UNHEARD).into()), pitch: None });
    }
}

/// It leaves and does not come back.
const GOES: i32 = 2;
/// It was hit.
const WRECK: i32 = 3;

/// One step of a plane.
pub fn step(world: &mut World, id: ThingId) {
    let errand = vehicle_mut(world, id).flight.map_or(0, |flight| flight.errand);
    if errand == 0 { fly_about(world, id) } else { do_errand(world, id) }
    if vehicle_mut(world, id).state == WRECK {
        fall_apart(world, id);
    }
}

/// From one place above the field to the next, leaning into the turns.
fn fly_about(world: &mut World, id: ThingId) {
    const NEAR: i32 = 0x200;
    const STRAIGHT: i32 = 0x20;
    /// After so many steps in a turn it begins it anew.
    const LONGEST: i32 = 0x17a;
    const MOST: i32 = 0x7f;
    sound_engine(world, id, false);
    let place = world.thing(id).place();
    let goal = vehicle_mut(world, id).goal;
    if [0, 2].iter().all(|&axis| (i32::from(goal[axis]) - i32::from(place[axis])).abs() < NEAR) {
        for axis in [0, 2] {
            let to = ((world.random.draw() % 0x30 - 0x18) * 0x200) as i16;
            vehicle_mut(world, id).goal[axis] = to;
        }
        vehicle_mut(world, id).flight.as_mut().expect("a plane").turns_for = 0;
        return;
    }
    let [wanted, _] = heading_and_rise(place, goal);
    let half = |angle: i32| if angle > 0x800 { angle - 0x1000 } else { angle };
    let vehicle = vehicle_mut(world, id);
    let (heading, speed) = (vehicle.heading, vehicle.speed);
    let off = match half(heading) - half(wanted) {
        off if off < -0x800 => off + 0x1000,
        off => half(off),
    };
    let flight = vehicle.flight.as_mut().expect("a plane");
    let mut leans = true;
    if off.abs() <= STRAIGHT {
        flight.turns_for = 0;
        leans = flight.lean > 0;
        if leans {
            flight.lean = (flight.lean - 4).max(0);
        }
    } else {
        flight.turns_for += 1;
        if flight.turns_for > LONGEST {
            flight.turns_for = 0;
        }
        let hard = flight.turns_for.min(MOST);
        if flight.turns_for > 0 || flight.lean > 0 {
            if flight.lean < hard {
                flight.lean += 1;
            } else if flight.lean > hard {
                flight.lean -= if flight.turns_for < 1 { 4 } else { 1 };
            }
            flight.lean = flight.lean.clamp(0, MOST + 1);
        }
        vehicle.heading = (hard / 8 + heading) & 0xfff;
    }
    let (heading, lean) = (vehicle.heading, vehicle.flight.expect("a plane").lean);
    if leans {
        world.thing_mut(id).body.set_rotation(Matrix::of_angles_y_last([-heading & 0xfff, lean * 2, 0]));
    }
    let [x, z] = along(speed, heading & 0xfff);
    move_by(world, id, [x, z]);
}

fn move_by(world: &mut World, id: ThingId, [x, z]: [i32; 2]) {
    let body = &mut world.thing_mut(id).body;
    body.place.x = (whole(body.place.x) as i16).wrapping_add(x as i16).into();
    body.place.z = (whole(body.place.z) as i16).wrapping_add(z as i16).into();
}

/// Comes to the place it was called to, drops what it has, and goes.
fn do_errand(world: &mut World, id: ThingId) {
    /// Where it is taken out of the world.
    const FAR_AWAY: std::ops::RangeInclusive<i16> = -0x79fe..=0x79fe;
    const EDGE: std::ops::RangeInclusive<i32> = -0x7bfd..=0x7bfd;
    const FIELD: std::ops::RangeInclusive<i16> = -0x3dff..=0x3dff;
    const UNHEARD: i16 = 0x18;
    /// Steps outside the field until it climbs.
    const PATIENCE: i32 = 0x23;
    let flight = vehicle_mut(world, id).flight.expect("a plane");
    if !flight.has_passed {
        world.busy = true;
    }
    if vehicle_mut(world, id).state == GOES {
        let sound = vehicle_mut(world, id).sound;
        if flight.volume > 4 {
            plane(world, id).volume -= 1;
            if let Some(sound) = sound {
                world.wish(Wish::TuneSound { sound, volume: Some((flight.volume - 1).into()), pitch: None });
            }
        }
        world.thing_mut(id).raise(0x40);
        let [x, _, z] = world.thing(id).place();
        if !FAR_AWAY.contains(&x) || !FAR_AWAY.contains(&z) {
            world.wish(Wish::EndSound(sound.unwrap_or(-1)));
            vehicle_mut(world, id).sound = None;
            let thing = world.thing_mut(id);
            (thing.active, thing.gone) = (false, true);
        }
    }
    let target = vehicle_mut(world, id).target;
    let place = world.thing(id).place();
    if !flight.has_passed && flat_distance(place, target) > 0x200 {
        let [heading, _] = heading_and_rise(place, [target[0], place[1], target[2]]);
        world.thing_mut(id).set_angles([0, -heading & 0xfff, 0]);
    }
    let turned = world.thing(id).angles()[1];
    let speed = vehicle_mut(world, id).speed;
    let [x, z] = along(speed, -turned & 0xfff);
    // The way along x says for both whether it is still inside.
    if EDGE.contains(&(i32::from(place[0]) + x)) {
        let body = &mut world.thing_mut(id).body;
        body.place.x = (i32::from(place[0]) + x) as f32;
        body.place.z = place[2].wrapping_add(z as i16).into();
    }
    sound_engine(world, id, true);
    let vehicle = vehicle_mut(world, id);
    let (is_big, loudness, state) = (vehicle.sort == BIG, vehicle.loudness, vehicle.state);
    if let (Some(sound), true) = (vehicle.sound, is_big) {
        if plane(world, id).volume >= loudness + UNHEARD && state != GOES {
            world.wish(Wish::TuneSound { sound, volume: Some((speed + 10).min(loudness.into())), pitch: None });
        }
        world.wish(Wish::TuneSound { sound, volume: None, pitch: Some((speed / 2 + 0x50).min(0x8c)) });
    }
    if flight.has_passed && state != GOES {
        let [x, _, z] = world.thing(id).place();
        if !FIELD.contains(&x) || !FIELD.contains(&z) {
            world.thing_mut(id).raise(0x20);
            let flight = plane(world, id);
            flight.away_for += 1;
            if flight.away_for > PATIENCE {
                flight.volume = loudness + UNHEARD;
                vehicle_mut(world, id).state = GOES;
            }
        }
    }
    let left = flat_distance(world.thing(id).place(), target);
    if flight.drops {
        world.busy = true;
        if flight.drops_for < PATIENCE {
            drop_something(world, id);
            plane(world, id).drops_for += 1;
        } else {
            plane(world, id).drops = false;
        }
        return;
    }
    if left < (speed + 8).max(0x88) && !flight.has_passed {
        let flight = plane(world, id);
        (flight.has_passed, flight.away_for, flight.drops) = (true, 0, true);
        if is_big {
            flight.speed = speed;
            vehicle_mut(world, id).speed = 0;
        }
    } else if is_big && !flight.has_passed && (0x81..0xa00).contains(&left) {
        vehicle_mut(world, id).speed = (speed * 31 / 32).max(0x10);
    } else if is_big && flight.has_passed {
        vehicle_mut(world, id).speed = (speed * 32 / 31).min(0x100);
    }
}

fn plane(world: &mut World, id: ThingId) -> &mut Flight {
    vehicle_mut(world, id).flight.as_mut().expect("a plane")
}

/// Shells one after the other, or the pig it carries.
fn drop_something(world: &mut World, id: ThingId) {
    const BELOW: i16 = 0x20;
    const OVER: i32 = 0x23;
    let flight = vehicle_mut(world, id).flight.expect("a plane");
    let half = |thing: &crate::thing::Thing| if let Shape::Box { half, .. } = thing.body.shape { whole(half.y) as i16 } else { 0 };
    let [x, y, z] = world.thing(id).place();
    let height = half(world.thing(id));
    // The shells leave in a fan, each an eighth of a half turn on from the one before. `first` tells where it begins.
    let (last_step, ammunition, count, seen, first) = match flight.errand {
        1 => (25, 2, 5, 2, -4),
        2 => (15, 3, 3, 1, -3),
        4 => (15, 0, 0, 0, 0),
        _ => return,
    };
    let mut now = flight.drops_for;
    if now == last_step {
        now = OVER;
        plane(world, id).drops_for = OVER;
        vehicle_mut(world, id).speed = flight.speed;
    }
    if flight.errand == 4 {
        if let (5, Some(pig)) = (now, vehicle_mut(world, id).passenger) {
            let heading = world.thing(id).angles()[1];
            let own = half(world.thing(pig));
            let from = y.wrapping_sub(height).wrapping_sub(own);
            world.thing_mut(pig).body.place = Vector::of([x, from.wrapping_sub(BELOW), z]);
            crate::jumping::pull_chute(world, pig);
            world.thing_mut(pig).set_angles([0, heading & 0xfff, 0]);
            world.look_at(Some(pig));
            world.view(View::Homing, true);
            vehicle_mut(world, id).passenger = None;
            world.wish(Wish::Sound { number: 0x59, volume: 90, pan: 0, pitch: 100, place: Some([x, from, z]), sort: 0 });
        }
        plane(world, id).dropped += 1;
        return;
    }
    if now % 5 != 0 || flight.dropped >= count {
        return;
    }
    let from = y.wrapping_sub(height).wrapping_sub(BELOW);
    let shot = ammunition::create(world, Launch {
        sort: ammunition, owner: None, life: 0, place: [x, from, z], rise: ((flight.dropped + first) * 0x200) & 0xfff, heading: flight.throws_to, strength: 0x800,
    });
    let target = vehicle_mut(world, id).target;
    if let Kind::Ammunition(shot) = &mut world.thing_mut(shot).kind {
        shot.target = target;
    }
    if flight.dropped == seen && world.camera.looks_at() == Some(id) {
        world.look_at(Some(shot));
    }
    plane(world, id).dropped += 1;
    world.wish(Wish::Sound { number: 0x29, volume: 100, pan: 0, pitch: 100, place: Some([x, from, z]), sort: 0 });
}

/// A wreck bursts. What the large plane carried is left, as long as not too many crates lie about.
pub fn fall_apart(world: &mut World, id: ThingId) {
    const BURST: i32 = 0x43;
    const SMOKE: i32 = 2;
    const MOST: usize = 5;
    let place = world.thing(id).place();
    let sort = vehicle_mut(world, id).sort;
    world.wish(Wish::Sound { number: 0xc, volume: 100, pan: 0, pitch: 90, place: Some(place), sort: 0 });
    world.burst(BURST, place, 0x800, 0x5dc, if matches!(sort, 5 | 6) { 0x80 } else { 0x1400 });
    world.burst(SMOKE, place, 1000, 1, 2);
    if world.camera.looks_at() == Some(id) {
        world.look_at_burst();
        world.view(View::Homing, false);
    }
    if sort == BIG && !world.battle.shows_mines && world.pickups.len() < MOST {
        let (contents, below) = [(0x3a, 0x400), (0x3b, 0x400), (0x39, 0)][(world.random.draw() % 3) as usize];
        let [x, y, z] = place;
        let plan = pickup::Plan {
            number: 0x14, sort: pickup::Sort::of_number(0x14).expect("a crate"), floats: false, contents, count: 1, returns_in: -1, comes_in: 0, waits: false,
            place: [x, y.wrapping_sub(below), z], angle: 0,
        };
        let crate_ = pickup::create(world, plan);
        world.thing_mut(crate_).body.clear = true;
        set_moving(world, crate_);
    }
    world.thing_mut(id).gone = true;
}
