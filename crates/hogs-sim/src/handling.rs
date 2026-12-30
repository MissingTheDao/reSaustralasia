//! The weapon goes off: what is used up, which movement the pig makes for it, what is heard. And how a pig gets into vehicles
//! and buildings and out of them, which the game treats as a weapon, too.

use crate::angles::along;
use crate::beats::{find_passage, finish_weapon};
use crate::blows::shake;
use crate::faults::Fault;
use crate::firing::fire;
use crate::motion::{self, Act};
use crate::movements::{go_on_afresh, Progress};
use crate::pig::{self, pig_mut, Item, Pig};
use crate::pig_step::FIELD;
use crate::planes::call_plane;
use crate::room::free_height;
use crate::thing::{loosen_above, set_resting, Kind};
use crate::use_weapon::{aftermath, begin_use, wait_for_movement};
use crate::vehicle;
use crate::weapons::{self, LEAVE_BUILDING, LEAVE_VEHICLE};
use crate::world::{ThingId, Wish, World};

mod weapon {
    pub const JET_PACK: i32 = 0x32;
    pub const KAMIKAZE: i32 = 0x33;
    pub const HEALING_HANDS: i32 = 0x34;
    /// A plane takes the pig to another place.
    pub const LIFT: i32 = 0x39;
    /// The driver lets another pig out.
    pub const LET_OUT: i32 = 0x3e;
    pub const PASS: i32 = 0x41;
}

/// The movement for the use of a weapon, and how often it is made. Most guns need none.
fn movement_of(weapon: i32) -> Option<(usize, i32)> {
    const STRIKE: usize = 0x15;
    const STAB: usize = 0x16;
    const THROW: usize = 0x13;
    const PUT_DOWN: usize = 0x4d;
    const LAY_ON: usize = 0x4e;
    const STEAL: usize = 0x4f;
    const CALL: usize = 0x50;
    const ACT_ON_ITSELF: usize = 0x51;
    const CLIMB: usize = 7;
    Some(match weapon {
        1 | 2 | 4 => (STRIKE, 1),
        3 | 5 => (STAB, 1),
        0x13..=0x1b | 0x21 => (THROW, 1),
        0x23..=0x26 => (PUT_DOWN, 1),
        0x34 => (LAY_ON, 1),
        0x36 => (STEAL, 1),
        0x33 | 0x35 | 0x37 | 0x38 => (ACT_ON_ITSELF, 1),
        0x3a | 0x3b => (CALL, 4),
        LEAVE_VEHICLE | LEAVE_BUILDING => (CLIMB, 1),
        _ => return None,
    })
}

/// Uses what the pig has in hand, some steps after it was told to.
pub fn carry_out(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    let weapon = pig.weapon;
    (pig.charges, pig.has_finished) = (false, true);
    if weapon == weapon::PASS {
        pig::draw(world, id, false);
        let pig = pig_mut(world, id);
        pig.passes = pig.passes.wrapping_add(1);
        return;
    }
    pig.passes = 0;
    for other in world.pigs.clone() {
        let other = pig_mut(world, other);
        (other.pellets, other.gases) = (0, 0);
    }
    begin_movement(world, id, weapon);
    spend(world, id, weapon);
    if matches!(weapon, ..0x32 | 0x38 | 0x3a | 0x3b) {
        let pig = pig_mut(world, id);
        pig.weapons_used = pig.weapons_used.wrapping_add(1);
    }
    let place = world.thing(id).place();
    let sound = |world: &mut World, number: i32, volume: i16, pitch: u8, sort: u8| {
        world.wish(Wish::Sound { number, volume, pan: 0, pitch, place: Some(place), sort });
    };
    match weapon {
        1..=5 => {
            pig_mut(world, id).shot = None;
            world.battle.shows_event = true;
        }
        6 | 7 | 0xb | 0x11 | 0x12 => recoil(world, id, weapon, 3),
        0xc | 0xd => recoil(world, id, weapon, 4),
        0xf | 0x10 | 0x1c..=0x20 | 0x22 => recoil(world, id, weapon, 6),
        0x27..=0x2c | 0x2f..=weapon::JET_PACK => recoil(world, id, weapon, 5),
        8..=0xa | 0xe | 0x2d | 0x2e => {
            let pig = pig_mut(world, id);
            (pig.keeps_firing, pig.fired_for, pig.has_finished) = (true, 0, false);
        }
        0x23..=0x26 => {
            let number = world.random.below(3) + 0x48;
            sound(world, number, 60, 100, 2);
        }
        weapon::KAMIKAZE => {
            // The pitch, drawn first, and the volume.
            let pitch = (world.random.draw() & 0xf) as u8 + 90;
            let volume = (world.random.draw() & 0xf) as i16 + 60;
            world.wish(Wish::SoundOf { number: 8, volume, pitch, thing: id });
            cry(world, id);
        }
        0x38 => cry(world, id),
        weapon::HEALING_HANDS | 0x35 => sound(world, 0x44, 50, 100, 2),
        0x37 => sound(world, 0x5b, 100, 100, 2),
        weapon::LIFT => be_picked_up(world, id),
        0x3a | 0x3b => {
            let pitch = (world.random.draw() & 0xf) as u8 + 100;
            sound(world, 0x5c, 90, pitch, 0);
        }
        LEAVE_VEHICLE | LEAVE_BUILDING => {
            let shell = Pig::ABOARD[usize::from(weapon == LEAVE_BUILDING)];
            if pig_mut(world, id).state == shell { climb_out(world, id) } else { climb_in(world, id) }
        }
        weapon::LET_OUT => let_out(world, id),
        _ => {}
    }
    let pig = pig_mut(world, id);
    if pig.act.movement.is_none() {
        pig.is_firing = false;
        if weapon != weapon::JET_PACK && !pig.keeps_firing && pig.shots == 0 {
            pig::draw(world, id, false);
        }
    }
}

fn begin_movement(world: &mut World, id: ThingId, weapon: i32) {
    let Some((movement, times)) = movement_of(weapon) else {
        let pig = pig_mut(world, id);
        // The legs stay as they are.
        (pig.acted, pig.act) = (0, NO_MOVEMENT);
        return;
    };
    motion::start_trunk(world, id, Act::NONE);
    motion::start_legs(world, id, Act { times, ..Act::once(movement) });
    let pig = pig_mut(world, id);
    (pig.is_firing, pig.has_finished) = (true, false);
}

const NO_MOVEMENT: Act = Act { movement: None, at: 0, times: 0, step: 0 };

/// One less of the weapon, in the pig's own load or else in that of what it sits in.
fn spend(world: &mut World, id: ThingId, weapon: i32) {
    // Healing hands are only counted when they have helped somebody.
    if weapon == weapon::HEALING_HANDS {
        return;
    }
    let pig = pig_mut(world, id);
    let mut has_it = false;
    let mut i = 0;
    while i < pig.load.0.len() {
        let item = &mut pig.load.0[i];
        if item.weapon == weapon {
            has_it = true;
            if item.count != Item::ENDLESS {
                item.count -= 1;
                pig.shots -= 1;
                if item.count == 0 {
                    item.weapon = 0;
                    pig.load.sort();
                }
            }
        }
        i += 1;
    }
    let mut shots = pig.shots;
    let Some(shell) = pig::seat(world, id).filter(|_| !has_it) else { return };
    let load = match &mut world.thing_mut(shell).kind {
        Kind::Vehicle(vehicle) => &mut vehicle.load,
        Kind::Building(building) => &mut building.load,
        _ => return,
    };
    for item in load.0.iter_mut().filter(|item| item.weapon == weapon && item.count != Item::ENDLESS) {
        if weapon == weapon::LET_OUT {
            // The number of passengers changes when one is out.
            shots = item.count;
        } else {
            item.count -= 1;
        }
        shots -= 1;
    }
    pig_mut(world, id).shots = shots;
}

/// A shot, and the pad of the one who fired it shakes.
fn recoil(world: &mut World, id: ThingId, weapon: i32, pattern: i32) {
    shake(world, id, pattern);
    fire(world, id, weapon);
}

fn cry(world: &mut World, id: ThingId) {
    let pitch = (world.random.draw() & 0xf) as u8 + 90;
    let volume = (world.random.draw() & 0xf) as i16 + 70;
    let number = (world.random.draw() & 1) + 0x59;
    let place = world.thing(id).place();
    world.sound_at(number, volume, pitch, place);
}

/// Goes on with the movement for a weapon, and ends its use when that is over.
pub(crate) fn go_on_with_weapon(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    let was_aboard = Pig::ABOARD.contains(&pig.state);
    let [leaves, arrives] = pig.passage.map(i32::from);
    if matches!(pig.weapon, LEAVE_VEHICLE | LEAVE_BUILDING) && (leaves..=arrives).contains(&pig.act.at) {
        let by = pig.climbs_by;
        let place = &mut world.thing_mut(id).body.place;
        let [x, y, z] = place.whole();
        *place = crate::math::Vector::of([x.wrapping_add(by[0]), y.wrapping_add(by[1]), z.wrapping_add(by[2])]);
    }
    if go_on_afresh(world, id) != Progress::Over {
        return;
    }
    let pig = pig_mut(world, id);
    // The table of the weapons has room for two more movements. None has any.
    (pig.acted, pig.act) = (pig.acted + 1, NO_MOVEMENT);
    finish_weapon(world, id);
    let pig = pig_mut(world, id);
    (pig.is_firing, pig.has_finished) = (false, true);
    if pig.shots == 0 {
        pig::draw(world, id, false);
    } else if !was_aboard {
        /// Models of what is held to be thrown or laid down.
        fn is_thrown(model: i32) -> bool {
            model > 0xb && !matches!(model, 0x11 | 0x14)
        }
        if aftermath(pig.weapon).shows_shot && is_thrown(pig.holds) {
            // The turn is over with it.
            pig::draw(world, id, false);
        } else {
            pig::aim(world, id, 0);
        }
    }
}

/// Steps between the moments the pig leaves its place and arrives at the other one.
fn steps_of_climb(world: &mut World, id: ThingId) -> i32 {
    find_passage(world, id);
    let pig = pig_mut(world, id);
    let [leaves, arrives] = pig.passage.map(i32::from);
    (arrives - leaves) / pig.legs.pace
}

/// The movement begins at the moment the pig leaves its place.
fn leave_at_once(pig: &mut Pig) {
    pig.act.at = i32::from(pig.passage[0]);
    pig.legs.time = pig.act.at & 0xfff;
}

/// Climbs into the vehicle or building beside it.
fn climb_in(world: &mut World, id: ThingId) {
    let weapon = pig_mut(world, id).weapon;
    loosen_above(world, id, true);
    let steps = steps_of_climb(world, id);
    let pig = pig_mut(world, id);
    if pig.leap.rises || pig.tumbles {
        leave_at_once(pig);
    }
    world.thing_mut(id).body.stop();
    set_resting(world, id);
    world.thing_mut(id).body.settles = true;
    let pig = pig_mut(world, id);
    (pig.tumbles, pig.is_carried, pig.slides_for) = (false, false, 0);
    (pig.leap.rises, pig.leap.lands) = (false, false);
    (pig.greets, pig.has_greeted) = (false, false);
    (pig.told, pig.waits_for) = (0, 0);
    let Some(shell) = (if weapon == LEAVE_VEHICLE { pig.near_vehicle } else { pig.near_building }) else {
        return world.stops_here(Fault::NothingToEnter);
    };
    pig.inside = Some(shell);
    take_in(world, shell, id);
    let (start, goal) = (world.thing(id).place(), world.thing(shell).place());
    pig_mut(world, id).climbs_by = [0, 1, 2].map(|i| ((i32::from(goal[i]) - i32::from(start[i])) / steps) as i16);
    world.thing_mut(id).body.hollow = true;
}

/// Another one is in it. A vehicle that carries pigs counts them as its load.
pub(crate) fn take_in(world: &mut World, shell: ThingId, id: ThingId) {
    match &mut world.thing_mut(shell).kind {
        Kind::Vehicle(vehicle) => {
            if let (0 | 4, Some(seats)) = (vehicle.sort, vehicle.load.0.first_mut()) {
                seats.count = vehicle.crew.len() as i32;
            }
            vehicle.crew.push(id);
        }
        Kind::Building(building) => building.crew.push(id),
        other => panic!("nobody can be in {other:?}"),
    }
}

/// Climbs out of a vehicle to its side, or on top of a building.
fn climb_out(world: &mut World, id: ThingId) {
    const BESIDE: i32 = 0x400;
    const QUARTER: i32 = 0x400;
    let is_vehicle = pig_mut(world, id).weapon == LEAVE_VEHICLE;
    let Some(shell) = pig::shell(world, id) else { return };
    let heading = world.thing(shell).angles()[1];
    world.thing_mut(id).set_angles([0, (heading + QUARTER) & 0xfff, 0]);
    let mut aside = [0; 2];
    if is_vehicle {
        let height = world.thing(shell).place()[1];
        world.thing_mut(id).set_height(height);
        aside = along(BESIDE, (-heading - QUARTER) & 0xfff);
    }
    world.thing_mut(id).active = true;
    let steps = steps_of_climb(world, id);
    let [x, y, z] = world.thing(id).place();
    if is_vehicle {
        aside = [inside_field(x, aside[0]), inside_field(z, aside[1])];
    }
    world.thing_mut(id).body.hollow = false;
    let height = free_height(world, id, x.wrapping_add(aside[0] as i16), z.wrapping_add(aside[1] as i16));
    world.thing_mut(id).body.hollow = true;
    let pig = pig_mut(world, id);
    let up = (i32::from(height) - i32::from(y)) / steps;
    pig.climbs_by = [aside[0] / steps, up, aside[1] / steps].map(|v| v as i16);
    leave_at_once(pig);
    vehicle::part(world, shell, id);
    pig_mut(world, id).sheltered = false;
}

/// No further than to the edge of the field, less a little.
fn inside_field(at: i16, way: i32) -> i32 {
    const EDGE: i32 = FIELD as i32;
    const SLACK: i32 = 10;
    let at = i32::from(at);
    match at + way {
        goal if goal >= EDGE => EDGE - SLACK - at,
        goal if goal <= -EDGE => SLACK - EDGE - at,
        _ => way,
    }
}

/// A plane comes and takes the pig to the place it has chosen. Until then nobody sees or touches it.
fn be_picked_up(world: &mut World, id: ThingId) {
    const BIG_PLANE: i32 = 5;
    const CARRIES: i32 = 4;
    let pig = pig_mut(world, id);
    (pig.holds, pig.chute) = (0, 0);
    let plane = call_plane(world, id, BIG_PLANE, CARRIES);
    vehicle::vehicle_mut(world, plane).passenger = Some(id);
    world.thing_mut(id).body.hollow = true;
    set_resting(world, id);
    world.thing_mut(id).active = false;
    let pig = pig_mut(world, id);
    let shell = pig.inside.take().filter(|_| Pig::ABOARD.contains(&pig.state));
    if let Some(shell) = shell {
        vehicle::part(world, shell, id);
    }
}

/// The driver lets out the one who came in last.
fn let_out(world: &mut World, id: ThingId) {
    let place = world.thing(id).place();
    let Some(shell) = pig::shell(world, id) else { return };
    let driver = world.battle.player.pig;
    let last = match &world.thing(shell).kind {
        Kind::Vehicle(vehicle) => vehicle.crew.iter().rev().copied().find(|&pig| Some(pig) != driver),
        _ => None,
    };
    let Some(last) = last else { return };
    pig::take_weapon(world, last, weapons::LEAVE_VEHICLE);
    begin_use(world, last, 0);
    let pitch = (world.random.draw() & 0x10) as u8 + 100;
    let volume = (world.random.draw() & 0x10) as i16 + 60;
    world.sound_at(0x2e, volume, pitch, place);
    if let Some(driver) = driver {
        pig_mut(world, driver).has_finished = false;
    }
    wait_for_movement(world);
}
