//! Off the ground and back again: jumps, falls, parachutes, and how each of them ends on the ground, on a thing or in the water.

use crate::beats::idle;
use crate::body::Pull;
use crate::makers::set_firmness;
use crate::motion::{self, movement, Act};
use crate::pig::{pig_mut, Pig};
use crate::pig_meets::{tread, Foot};
use crate::room::{half_height, lift_out, stand_on_ground};
use crate::stage::State;
use crate::thing::{set_moving, set_resting};
use crate::use_weapon::{aftermath, go_on};
use crate::vehicle;
use crate::world::{ThingId, Wish, World};

/// Movements of a pig that comes off the ground and back to it.
mod pose {
    pub const IN_THE_AIR: usize = 9;
    pub const LAND: usize = 0xa;
    /// Gets up after it has rolled over the ground.
    pub const RISE: usize = 0x28;
    pub const PULL_CHUTE: usize = 0x50;
}

/// Grip and bounce of a pig that stands, in 4096ths.
const FIRM: [u16; 2] = [0x400, 0xa66];

const ROCKET: i32 = 0x32;

/// Leaves the ground as its [`Leap`](crate::motion::Leap) says.
pub fn take_off(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    pig.state = Pig::FALLS;
    let leap = pig.leap;
    world.thing_mut(id).throw(leap.push as u32, leap.rise, leap.heading);
    let leap = &mut pig_mut(world, id).leap;
    (leap.rises, leap.lands, leap.steps) = (true, false, 0);
    motion::start_legs(world, id, Act::endless(pose::IN_THE_AIR));
    pig_mut(world, id).has_finished = true;
    set_moving(world, id);
    world.thing_mut(id).body.settles = false;
    let pitch = (world.random.draw() & 0xf) as u8 + 90;
    world.wish(Wish::SoundFrom { number: 0x57, volume: 60, pitch, thing: id });
}

/// The body rests from now on.
fn come_to_rest(world: &mut World, id: ThingId) {
    world.thing_mut(id).body.stop();
    set_resting(world, id);
    world.thing_mut(id).body.settles = true;
}

/// It is in nobody's hands any more, but one that is dying goes on with that.
fn be_itself(pig: &mut Pig) {
    if pig.state != Pig::DIES {
        pig.state = 0;
    }
}

pub(crate) fn be_firm(world: &mut World, id: ThingId) {
    if pig_mut(world, id).firmness != FIRM {
        set_firmness(world, id, FIRM);
    }
}

/// On top of the ground, or out of the thing it came down on.
fn stand(world: &mut World, id: ThingId) {
    if pig_mut(world, id).touches_ground {
        stand_on_ground(world, id);
    } else {
        lift_out(world, id);
    }
}

/// In water there is nothing but the ground to stand on.
fn stand_in_water(world: &mut World, id: ThingId) {
    if pig_mut(world, id).touches_ground {
        stand_on_ground(world, id);
    }
}

/// Dust below its feet, a thump, and what the ground sounds like.
fn thud(world: &mut World, id: ThingId) {
    let [x, y, z] = world.thing(id).place();
    let feet = [x, y.wrapping_sub(half_height(world, id)), z];
    world.wish(Wish::Puff { number: 0x1e, on: None, offset: feet, rise: 0, heading: 0, mark: true });
    world.wish(Wish::SoundFrom { number: 0x1e, volume: 40, pitch: 150, thing: id });
    tread(world, id, Foot::Body, 60, true, false);
}

/// The end of a jump on the ground or on some thing.
pub fn land(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    be_itself(pig);
    (pig.leap.rises, pig.leap.lands) = (false, true);
    motion::start_legs(world, id, Act::once(pose::LAND));
    come_to_rest(world, id);
    stand(world, id);
    be_firm(world, id);
    thud(world, id);
    if vehicle::push_apart(world, Some(id)) {
        world.hold_turn();
        pig_mut(world, id).leap.lands = false;
    }
}

/// Has landed, and stands as usual.
pub fn stand_up(world: &mut World, id: ThingId) {
    pig_mut(world, id).leap.lands = false;
    idle(world, id);
    be_itself(pig_mut(world, id));
}

/// The end of a jump in the water.
pub fn splash(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    (pig.leap.rises, pig.leap.lands) = (false, false);
    be_itself(pig);
    motion::swim(world, id);
    come_to_rest(world, id);
    stand_in_water(world, id);
    be_firm(world, id);
}

/// The end of a fall: the pig gets on its feet, or swims. `on_ground`: it is not some thing it fell on.
pub fn get_up(world: &mut World, id: ThingId, on_ground: bool) {
    let [x, _, z] = world.thing(id).place();
    if on_ground && matches!(world.ground.tile(x, z).kind, 4 | 11) && world.is_water(x, z) {
        motion::swim(world, id);
        let pig = pig_mut(world, id);
        pig.is_carried = false;
        if pig.weapon == ROCKET && !world.stage.shows_shot {
            world.stage.waits_to_settle = false;
            // The shot is not shown, so that there is always something to go on with.
            go_on(world);
        }
    } else {
        let has_not_rolled = pig_mut(world, id).act.movement == Some(movement::FALL);
        motion::start_legs(world, id, Act::once(if has_not_rolled { pose::LAND } else { pose::RISE }));
        let pig = pig_mut(world, id);
        (pig.has_finished, pig.is_carried) = (false, true);
    }
    pig_mut(world, id).tumbles = false;
    come_to_rest(world, id);
    let pig = pig_mut(world, id);
    be_itself(pig);
    pig.slides_for = 0;
    stand(world, id);
    be_firm(world, id);
    let pig = pig_mut(world, id);
    (pig.folds_chute, pig.spins) = (false, 0);
}

/// Appears in the air and pulls its parachute. Nothing hits it until that is open.
pub fn pull_chute(world: &mut World, id: ThingId) {
    const SPEED: u32 = 10;
    const DOWN: i32 = 0xc00;
    let pig = pig_mut(world, id);
    let weapon = pig.weapon;
    (pig.state, pig.opens_chute) = (Pig::FALLS, true);
    if !aftermath(weapon).shows_shot {
        world.battle.waits_for_fall = false;
    }
    motion::start_legs(world, id, Act::once(pose::PULL_CHUTE));
    let thing = world.thing_mut(id);
    thing.active = true;
    thing.throw(SPEED, DOWN, 0);
    set_moving(world, id);
    let body = &mut world.thing_mut(id).body;
    (body.hollow, body.settles) = (true, false);
}

/// The parachute does not carry any more: its pull ends, and the usual one is there again.
fn fall_freely(world: &mut World, id: ThingId) {
    let thing = world.thing_mut(id);
    thing.fall();
    thing.body.release(Pull::Parachute);
}

/// Comes down on its feet with the parachute.
pub fn land_with_chute(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    (pig.floats, pig.comes_down) = (false, true);
    motion::start_legs(world, id, Act::once(pose::LAND));
    fall_freely(world, id);
    come_to_rest(world, id);
    let pig = pig_mut(world, id);
    pig.chute = 0;
    be_itself(pig);
    stand(world, id);
    be_firm(world, id);
    thud(world, id);
}

/// The flight on the parachute is over without a landing.
fn stop_floating(pig: &mut Pig) {
    (pig.floats, pig.comes_down) = (false, false);
    be_itself(pig);
    (pig.has_finished, pig.chute) = (true, 0);
}

/// Shows its pack again, if it holds the weapon it flies with and can still use it.
fn put_pack_on(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    if pig.has_drawn && pig.weapon == ROCKET && pig.shots != 0 {
        pig.chute = Pig::ROCKET_PACK;
    }
}

/// The parachute touched something the pig cannot stand on: it falls on without it.
pub fn lose_chute(world: &mut World, id: ThingId) {
    stop_floating(pig_mut(world, id));
    fall_freely(world, id);
    thud(world, id);
    motion::fall(world, id);
    be_firm(world, id);
    put_pack_on(world, id);
}

/// Comes down in the water with the parachute.
pub fn splash_with_chute(world: &mut World, id: ThingId) {
    stop_floating(pig_mut(world, id));
    motion::swim(world, id);
    fall_freely(world, id);
    come_to_rest(world, id);
    stand_in_water(world, id);
    be_firm(world, id);
    put_pack_on(world, id);
}

/// The parachute is put away, and the pig stands as usual.
pub fn fold_chute(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    (pig.comes_down, pig.chute) = (false, 0);
    idle(world, id);
    let pig = pig_mut(world, id);
    be_itself(pig);
    pig.has_finished = true;
    put_pack_on(world, id);
}

/// Which pigs are near the one at play: they turn to it and greet it, if they can and nothing more important goes on.
pub fn notice_neighbours(world: &mut World, id: ThingId) {
    const NEAR: i32 = 0x400;
    let me = pig_mut(world, id);
    (me.greets, me.has_greeted) = (false, false);
    let is_quiet = world.stage.state <= State::SkillMenu;
    let place = world.thing(id).place();
    for other in world.pigs.clone() {
        let its = world.thing(other).place();
        let is_near = [0, 2].iter().all(|&i| (i32::from(place[i]) - i32::from(its[i])).abs() < NEAR);
        let pig = pig_mut(world, other);
        let can_greet = other != id && !matches!(pig.state, Pig::GONE | Pig::DEAD) && pig.ailments.sorts == 0 && !pig.is_disguised;
        if can_greet && is_quiet && is_near {
            pig.greets = true;
        } else {
            (pig.greets, pig.has_greeted, pig.greeting) = (false, false, 0);
        }
    }
}

/// Movements a pig makes when it has nothing else to do, or that may be broken off for something else.
pub fn can_be_broken_off(movement: usize) -> bool {
    matches!(movement, 5 | 6 | 0x1b..=0x26 | 0x29..=0x38 | 0x4b | 0x4c | 0x50)
}
