//! What vehicles and buildings do on the word of the pig in them: they drive, they turn their guns, and they tell where a gun
//! is and where it points.

use crate::angles::{heading_and_rise, FINE_STEPS};
use crate::contact::Search;
use crate::makers::{carry_gun, FIRST_GUN};
use crate::math::{short, whole, Vector};
use crate::pig::{pig_mut, Pig};
use crate::thing::{set_moving, Kind};
use crate::vehicle::{building_mut, vehicle_mut, Gun, Motor};
use crate::world::{ThingId, View, Wish, World};

/// How long they are, by the gun's sort.
const BARRELS: [f32; 6] = [819.0, 118.0, 150.0, 122.0, 131.0, 67.0];

fn turret(world: &World, shell: ThingId) -> Option<ThingId> {
    match &world.thing(shell).kind {
        Kind::Vehicle(vehicle) => vehicle.turret,
        Kind::Building(building) => building.turret,
        _ => None,
    }
}

/// Where the gun of a vehicle or building is, if it has one.
pub fn gun_place(world: &World, shell: ThingId) -> Option<[i16; 3]> {
    turret(world, shell).map(|gun| world.thing(gun).place())
}

/// Where its barrel ends.
pub fn barrel_end(world: &World, shell: ThingId) -> Option<[i16; 3]> {
    let gun = world.thing(turret(world, shell)?);
    let way = gun.body.rotation * Vector::new(BARRELS[(gun.number - FIRST_GUN) as usize], 0.0, 0.0);
    Some((Vector::of(gun.place()) + way).whole())
}

/// Rise and heading of a gun, from how its body lies.
pub fn gun_direction(world: &World, shell: ThingId) -> Option<[i32; 2]> {
    const QUARTER: i32 = 0x400;
    let gun = turret(world, shell)?;
    let along = world.thing(gun).body.rotation * Vector::new(4096.0, 0.0, 0.0);
    let [x, y, z] = [along.x, along.y, along.z].map(|v| whole(v) as i32);
    let angle = |a: i32, b: f32| (f64::from(a).atan2(f64::from(b)) * FINE_STEPS) as f32;
    let heading = QUARTER - (whole(angle(x, z as f32)) as i32 & 0xfff) & 0xfff;
    let flat = f64::from(x * x + z * z).sqrt() as f32;
    Some([short(angle(y, flat)).into(), heading])
}

/// Drives by the order of a key or stick, forward or back. In water it only gets half as far, and the heavy ones do everywhere.
pub fn drive(world: &mut World, id: ThingId, by: i32) {
    const HEAVY: [i32; 2] = [1, 3];
    const SOFT: [u8; 2] = [4, 11];
    const EDGE: i32 = 0x3000;
    if by == 0 {
        return;
    }
    let mut by = if HEAVY.contains(&vehicle_mut(world, id).sort) { by / 2 } else { by };
    // Meant is the ground ahead, but the way there is of length 1 and mostly lost when it is made whole: this is where it stands.
    let ahead = world.thing(id).body.rotation * Vector::new(1.0, 0.0, 0.0);
    let [x, _, z] = world.thing(id).place();
    let next = |at: i16, way: f32| {
        let next = whole(way) as i32 + i32::from(at);
        if (-EDGE..=EDGE).contains(&next) { next as i16 } else { at }
    };
    let (x, z) = (next(x, ahead.x), next(z, ahead.z));
    if SOFT.contains(&world.ground.tile(x, z).kind) && world.is_water(x, z) {
        by /= 2;
    }
    let vehicle = vehicle_mut(world, id);
    if by > 0 {
        vehicle.gun.told |= Gun::AHEAD;
        vehicle.gun.ahead = by;
    } else if by < 0 {
        vehicle.gun.told |= Gun::BACK;
        vehicle.gun.back = by;
    }
}

/// Turns a building with a gun, a quarter as far as a pig would turn. Pigs in the way are hurt and thrown aside, anything else
/// stops it.
pub fn turn_building(world: &mut World, id: ThingId, by: i32) {
    const WITH_GUN: [i32; 2] = [0, 3];
    let by = by / 4;
    let building = building_mut(world, id);
    if by == 0 || !WITH_GUN.contains(&building.sort) {
        return;
    }
    if by > 0 {
        building.gun.told |= Gun::RIGHT;
        building.gun.right = by;
    } else {
        building.gun.told |= Gun::LEFT;
        building.gun.left = by;
    }
    let [x, y, z] = world.thing(id).angles();
    world.thing_mut(id).set_angles([x, (y + by) & 0xfff, z]);
    let place = world.thing(id).place();
    let mut body = world.thing(id).body.clone();
    let found = Search { world, me: id, is_burst: false, before: None, lifts: false }.all(&mut body);
    world.thing_mut(id).body.place = body.place;
    if let Some(surface) = found.surface {
        world.underfoot = surface;
    }
    let mut is_stopped = false;
    for other in found.meetings.iter().filter_map(|meeting| meeting.with) {
        match world.thing(other).kind {
            Kind::Pig(_) => push_aside(world, other, place),
            Kind::Ammunition(_) => {}
            _ => is_stopped = true,
        }
    }
    if is_stopped {
        return world.thing_mut(id).set_angles([x, y & 0xfff, z]);
    }
    if building_mut(world, id).turret.is_some() {
        carry_gun(world, id);
    }
}

/// Throws a pig away from a place. It is only hurt if it stood still.
fn push_aside(world: &mut World, pig: ThingId, from: [i16; 3]) {
    const DAMAGE: i32 = 20 << 7;
    const SPEED: u32 = 0x40;
    const STEEP: i32 = 0x200;
    if !world.thing(pig).body.moving {
        set_moving(world, pig);
        world.hurt(pig, DAMAGE);
    }
    let its = world.thing(pig).place();
    let [heading, _] = heading_and_rise(from, its);
    world.thing_mut(pig).throw(SPEED, STEEP, heading);
    world.sound_at(0x5a, 100, 100, its);
}

/// Seconds of 25 steps in which a motor comes to its full sound, and the part of it in which that gets louder.
pub(crate) const WARM: u16 = 25;
const LOUD: u16 = 20;

pub(crate) fn loudness(steps: u16) -> i16 {
    steps.min(LOUD) as i16 * 5
}

/// How low a motor begins. It gets twice and three times as high.
pub(crate) const LOW: u8 = 50;

/// The sound of every motor.
pub(crate) const MOTOR: i32 = 0xb;

fn motor(world: &mut World, id: ThingId, which: usize) -> &mut Motor {
    match &mut world.thing_mut(id).kind {
        Kind::Vehicle(vehicle) => &mut vehicle.motors[which],
        Kind::Building(building) => &mut building.motors[which],
        other => panic!("no motor in {other:?}"),
    }
}

/// One of a building's two motors in a step: it was told to run or not, now and in the step before.
pub(crate) fn run_motor(world: &mut World, id: ThingId, which: usize, runs: bool, ran: bool) {
    let motor = motor(world, id, which);
    // Turned back in the middle of it, it goes on from as far as it was.
    let (this, other) = if runs { (&mut motor.runs_for, &mut motor.rests_for) } else { (&mut motor.rests_for, &mut motor.runs_for) };
    let begins = runs && !ran && motor.sound.is_none();
    *this = if begins { 0 } else if runs == ran { this.wrapping_add(1) } else { WARM.saturating_sub(*other) };
    let steps = *this;
    let sound = motor.sound;
    if begins {
        world.wish(Wish::SoundOf { number: MOTOR, volume: 0, pitch: LOW, thing: id });
    }
    let Some(sound) = sound else { return };
    if !runs && steps >= WARM {
        self::motor(world, id, which).sound = None;
        return world.wish(Wish::EndSound(sound));
    }
    let (loud, high) = (i32::from(loudness(steps)), i32::from(steps.min(WARM)) * 4);
    let (volume, pitch) = if runs { (loud, high + i32::from(LOW)) } else { (100 - loud, 150 - high) };
    world.wish(Wish::TuneSound { sound, volume: Some(volume), pitch: None });
    world.wish(Wish::TuneSound { sound, volume: None, pitch: Some(pitch) });
}

/// The step of a building: its motors, the pigs in it, and its end when it falls.
pub fn step_building(world: &mut World, id: ThingId) {
    const WITH_GUN: [i32; 2] = [0, 3];
    const TURNS: u16 = 0xf;
    const RAISES: u16 = Gun::UP | Gun::DOWN;
    let building = building_mut(world, id);
    let (sort, told, before) = (building.sort, building.gun.told, building.told_before);
    if WITH_GUN.contains(&sort) {
        run_motor(world, id, 0, told & TURNS != 0, before & TURNS != 0);
        if told & TURNS != 0 && !world.battle.player.by_computer {
            // Only as long as nothing stronger shakes it.
            world.wish(Wish::Shake { player: world.stage.at_play, pattern: 0 });
        }
        run_motor(world, id, 1, told & RAISES != 0, before & RAISES != 0);
    }
    let [x, y, z] = world.thing(id).place();
    let heading = world.thing(id).angles()[1];
    let building = building_mut(world, id);
    building.told_before = building.gun.forget();
    building.tile = [x, z].map(|v| ((i32::from(v) + 0x4000) >> 9) as u8);
    for pig in building.crew.clone() {
        if pig_mut(world, pig).state == Pig::ABOARD[1] {
            let thing = world.thing_mut(pig);
            thing.body.place = Vector::of([x, y, z]);
            thing.set_angles([0, -heading & 0xfff, 0]);
        }
    }
    if building_mut(world, id).falls == 1 {
        fall_down(world, id, sort, [x, y, z]);
    }
}

fn fall_down(world: &mut World, id: ThingId, sort: i32, place: [i16; 3]) {
    const DAMAGE: i32 = 20 << 7;
    const DEBRIS: i32 = 2;
    world.sound_at(0xc, 100, 90, place);
    let burst = match sort {
        0 => Some((0x43, 0x800, 4000)),
        1 | 2 => Some((0x42, 0x200, 800)),
        3 => Some((0x43, 0x600, 2000)),
        4 => Some((0x42, 0x400, 1000)),
        5 => Some((0x42, 0x200, 400)),
        _ => None,
    };
    if let Some((number, reach, force)) = burst {
        world.burst(number, place, reach, force, DAMAGE);
    }
    world.burst(DEBRIS, place, 1000, 1, 2);
    if world.camera.looks_at() == Some(id) {
        world.look_at_burst();
        world.view(View::Homing, false);
    }
    world.thing_mut(id).gone = true;
}
