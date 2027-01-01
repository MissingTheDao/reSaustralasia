//! What the player at play can still do while the turn waits: set off a shot, steer it, or steer the parachute. And the hand
//! that is not quite still behind the telescope.

use crate::ammunition::{self, steer_around, steer_up};
use crate::angles::along;
use crate::firing::pose_now;
use crate::math::{short, whole};
use crate::pig::{self, pig_mut};
use crate::stage::keys;
use crate::thing::Kind;
use crate::use_weapon::turn;
use crate::waves::Waves;
use crate::world::{ThingId, World};

/// All keys that steer.
const DIRECTIONS: u32 = keys::FORWARD | keys::BACK | keys::LEFT | keys::RIGHT;

/// How far the stick is held, halved: to the side and ahead.
fn stick(world: &World) -> [i32; 2] {
    let [side, back, ..] = world.stage.stick.to_le_bytes().map(|v| i32::from(v as i8) / 2);
    [side, -back]
}

/// Once in every step in which the turn waits for something to come to its end.
pub fn steer_what_flies(world: &mut World) {
    let id = world.stage.pig();
    if let Some(shot) = pig_mut(world, id).shot {
        let is_armed = matches!(&world.thing(shot).kind, Kind::Ammunition(shot) if shot.armed);
        if is_armed && world.stage.keys.pressed(keys::ACTION) {
            ammunition::release(world, shot);
        }
    }
    let pig = pig_mut(world, id);
    let (shot, floats) = (pig.shot, pig.floats);
    match shot {
        Some(shot) => steer_shot(world, shot),
        None if floats => steer_chute(world, id),
        None => {}
    }
}

/// Which of two keys is held, if it is one of them alone.
fn one_of(held: u32, first: u32, second: u32) -> Option<bool> {
    match (held & first != 0, held & second != 0) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// The one kind of shot that can be steered on its whole way.
fn steer_shot(world: &mut World, shot: ThingId) {
    const STEERED: usize = 0x22;
    const TURN: i32 = 0x40;
    let held = world.stage.keys.now;
    let [side, ahead] = stick(world);
    let Kind::Ammunition(shot) = &mut world.thing_mut(shot).kind else { return };
    if shot.sort != STEERED {
        return;
    }
    if let Some(down) = one_of(held, keys::FORWARD, keys::BACK) {
        steer_up(shot, if down { -TURN } else { TURN });
    }
    if let Some(left) = one_of(held, keys::LEFT, keys::RIGHT) {
        steer_around(shot, if left { TURN } else { -TURN });
    }
    if held & DIRECTIONS == 0 {
        if ahead != 0 {
            steer_up(shot, -ahead);
        }
        if side != 0 {
            steer_around(shot, -side);
        }
    }
}

/// Moves a pig that hangs on its parachute, as it looks.
fn steer_chute(world: &mut World, id: ThingId) {
    const SPEED: i32 = 8;
    const QUARTER: i32 = 0x400;
    const EDGE: i16 = 0x3000;
    let held = world.stage.keys.now;
    let [side, ahead] = stick(world);
    let looks = world.thing(id).angles()[1];
    let mut last = [0; 2];
    let mut drift = |world: &mut World, way: i32, aside: i32| {
        last = along(way, (looks + aside) & 0xfff);
        let place = &mut world.thing_mut(id).body.place;
        for (at, by) in [&mut place.x, &mut place.z].into_iter().zip(last) {
            *at = f32::from(short(*at).wrapping_add(by as i16));
        }
    };
    if let Some(ahead) = one_of(held, keys::FORWARD, keys::BACK) {
        drift(world, SPEED, if ahead { 0 } else { 2 * QUARTER });
    }
    if let Some(left) = one_of(held, keys::LEFT, keys::RIGHT) {
        drift(world, SPEED, if left { QUARTER } else { -QUARTER });
    }
    if held & DIRECTIONS == 0 {
        match ahead {
            0 => {}
            1.. => drift(world, ahead / SPEED, 0),
            _ => drift(world, -(ahead / SPEED), 2 * QUARTER),
        }
        match side {
            0 => {}
            1.. => drift(world, side / SPEED, -QUARTER),
            _ => drift(world, -(side / SPEED), QUARTER),
        }
    }
    // Only the last push counts here: with a hardly moved stick the pig can get over the edge unnoticed.
    if last == [0; 2] {
        return;
    }
    let place = &mut world.thing_mut(id).body.place;
    for at in [&mut place.x, &mut place.z] {
        if !(-EDGE..=EDGE).contains(&short(*at)) {
            *at = f32::from(EDGE).copysign(*at);
        }
    }
}

/// Behind the telescope the aim sways a little, less the longer one looks and more the closer the picture is. This is done
/// once for every picture, not in the steps of the battle.
pub fn sway_in_sight(world: &mut World) {
    /// How the camera looks through a sight.
    const SIGHT: i32 = 0xe;
    /// The rifle whose telescope can be brought closer.
    const SNIPERS: i32 = 0xb;
    /// It takes so long to calm down.
    const CALM: i32 = 500;
    if world.camera.mode != SIGHT {
        return;
    }
    world.stage.sight_for = (world.stage.sight_for + 1).min(CALM);
    let calmness = world.stage.sight_for * 0x100 / 125;
    let steady = if world.stage.weapon == SNIPERS { world.camera.zoom / 4 - calmness + 0x800 } else { 0x600 - calmness };
    let id = world.stage.pig();
    let up = sway(world.random.draw(), Wave::Sine);
    pig::aim(world, id, up / steady);
    let around = sway(world.random.draw(), Wave::Cosine);
    turn(world, id, around / steady);
    pose_now(world, id);
}

enum Wave {
    Sine,
    Cosine,
}

/// A number between -4096 and 4096 out of a drawn one. The two waves are written with different numbers in the original.
fn sway(drawn: i32, wave: Wave) -> i32 {
    const STEPS: f64 = 0.000_766_990_405_273_437_5;
    const TWICE_PI: f64 = 6.283_185_4;
    let drawn = f64::from(drawn & 0xfff);
    let height = match wave {
        Wave::Sine => f64::from((2.0 * drawn * STEPS) as f32).sine(),
        Wave::Cosine => f64::from((drawn / 4096.0 * TWICE_PI) as f32).cosine(),
    };
    whole((height * 4096.0) as f32) as i32
}
