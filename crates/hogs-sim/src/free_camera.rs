//! The keys and the stick while the camera is steered by hand: around the pig, over the map to choose a target, through a sight.
//! What they do depends on the way the camera moves just then. Some of them turn the pig or its weapon instead.

use crate::camera::{self, way};
use crate::motion::gesture;
use crate::pig;
use crate::stage::{keys, Parts, State};
use crate::use_weapon::turn;
use crate::world::World;

/// As far as a key moves the camera that does not get faster.
const KEY: i32 = 0x40;

const DIRECTIONS: u32 = keys::FORWARD | keys::BACK | keys::LEFT | keys::RIGHT;
const AIMING: u32 = keys::AIM_DOWN | keys::AIM_UP;

/// The stick, halved: to the side, ahead, to the other side with its second part, and up. Something is held up or down even
/// where half of it is nothing.
#[derive(Debug, Clone, Copy)]
struct Stick {
    side: i32,
    ahead: i32,
    second_side: i32,
    up: i32,
    is_up_or_down: bool,
}

impl Stick {
    fn of(stick: u32) -> Stick {
        let bytes = stick.to_le_bytes();
        let [side, back, second_side, down] = bytes.map(|at| i32::from(at as i8) / 2);
        Stick { side, ahead: -back, second_side, up: -down, is_up_or_down: bytes[3] != 0 }
    }
}

/// How a key gets faster while it is held: from `by` on by as much in every step.
#[derive(Debug, Clone, Copy)]
struct Pace {
    by: i32,
    most: i32,
}

impl Pace {
    fn next(self, speed: i32, was_held: bool) -> i32 {
        if was_held { (speed + self.by).min(self.most) } else { self.by }
    }
}

/// Which of two keys counts, -1 for the first and 1 for the second.
fn first_of(held: u32, first: u32, second: u32) -> i32 {
    if held & first != 0 { -1 } else { i32::from(held & second != 0) }
}

/// The same, but together they do nothing.
fn balance(held: u32, first: u32, second: u32) -> i32 {
    i32::from(held & second != 0) - i32::from(held & first != 0)
}

/// Whether the key that turns this way was held in the step before, too.
fn was_held(world: &World, way: i32, [first, second]: [u32; 2]) -> bool {
    world.stage.keys.before & if way < 0 { first } else { second } != 0
}

/// One step of steering the camera.
pub fn fly_camera(world: &mut World, parts: &mut dyn Parts) -> State {
    if world.stage.keys.pressed(keys::START) {
        return parts.pause(world, false);
    }
    let stick = Stick::of(world.stage.stick);
    match world.camera.mode {
        way::TARGET => go_round(world, stick, false),
        way::AROUND => go_round(world, stick, true),
        way::PIG => look_round(world, stick),
        way::BY_HAND => fly_freely(world, stick),
        way::ABOVE => fly_over_map(world, stick),
        way::SIGHT | way::GUN_SIGHT => look_through_sight(world, stick),
        _ => {}
    }
    world.stage.state
}

/// Around what the camera looks at. When the player looks around with a weapon in hand, the pig turns with the camera.
fn go_round(world: &mut World, stick: Stick, looks_around: bool) {
    const TURN: Pace = Pace { by: 4, most: 0x20 };
    const AIM: Pace = Pace { by: 2, most: 0x20 };
    let pig = world.stage.pig();
    let held = world.stage.keys.now;
    camera::raise(world, -first_of(held, keys::FORWARD, keys::BACK) * KEY);
    let way = first_of(held, keys::LEFT, keys::RIGHT);
    if way != 0 {
        let speed = TURN.next(world.stage.turn_speed, was_held(world, way, [keys::LEFT, keys::RIGHT]));
        world.stage.turn_speed = speed;
        if looks_around && world.stage.weapon != 0 {
            turn(world, pig, way * speed);
        } else {
            camera::swing(world, way * speed * 2);
        }
    }
    aim_by_keys(world, AIM);
    if held & DIRECTIONS == 0 {
        if looks_around {
            turn(world, pig, stick.side / 2);
        } else {
            camera::swing(world, stick.side);
        }
        camera::raise(world, stick.ahead);
    }
    if held & AIMING == 0 && stick.is_up_or_down {
        pig::aim(world, pig, stick.up / 2);
    }
}

fn aim_by_keys(world: &mut World, pace: Pace) {
    let way = balance(world.stage.keys.now, keys::AIM_DOWN, keys::AIM_UP);
    if way != 0 {
        let speed = pace.next(world.stage.aim_speed, was_held(world, way, [keys::AIM_DOWN, keys::AIM_UP]));
        world.stage.aim_speed = speed;
        let pig = world.stage.pig();
        pig::aim(world, pig, way * speed);
    }
}

/// From where the camera is, up and down and to the sides.
fn look_round(world: &mut World, stick: Stick) {
    look_by_keys(world);
    look_by_stick(world, stick);
}

fn look_by_keys(world: &mut World) {
    let held = world.stage.keys.now;
    camera::nod(world, -first_of(held, keys::FORWARD, keys::BACK) * KEY);
    let way = first_of(held, keys::LEFT, keys::RIGHT);
    if way != 0 {
        camera::turn(world, way * KEY);
    }
}

fn look_by_stick(world: &mut World, stick: Stick) {
    if world.stage.keys.now & DIRECTIONS == 0 {
        // Also when the stick is at rest: the camera lets go of what it looked at.
        camera::nod(world, stick.ahead);
        camera::turn(world, stick.side);
    }
}

/// Wherever one likes. Two keys let the pig say or do something meanwhile.
fn fly_freely(world: &mut World, stick: Stick) {
    /// Here these keys mean something else than in a turn.
    const AHEAD: u32 = 0x10;
    const BACKWARDS: u32 = 0x20;
    const ASIDE_LEFT: u32 = 0x40;
    const ASIDE_RIGHT: u32 = 0x80;
    const SPEAK: u32 = 0x100;
    const ACT: u32 = 0x200;
    let held = world.stage.keys.now;
    look_by_keys(world);
    camera::fly(world, -first_of(held, AHEAD, BACKWARDS) * KEY);
    camera::fly_aside(world, first_of(held, ASIDE_LEFT, ASIDE_RIGHT) * KEY);
    for (key, by) in [(keys::AIM_DOWN, -KEY), (keys::AIM_UP, KEY)] {
        if held & key != 0 {
            camera::rise_by(world, by);
        }
    }
    let pig = world.stage.pig();
    if world.stage.keys.pressed(SPEAK) {
        gesture(world, pig, 12);
        let about = world.random.below(22);
        world.comment_by_lot(about);
    } else if world.stage.keys.pressed(ACT) {
        gesture(world, pig, 13);
    }
    look_by_stick(world, stick);
    if held & (AHEAD | BACKWARDS | ASIDE_LEFT | ASIDE_RIGHT) == 0 {
        camera::fly_aside(world, stick.second_side);
        camera::fly(world, stick.up);
    }
}

/// High over the ground, to choose a place. For help from the air the direction it comes from is chosen, too.
fn fly_over_map(world: &mut World, stick: Stick) {
    const MOVE: Pace = Pace { by: 1, most: 0x20 };
    const TURN: Pace = Pace { by: 2, most: 0x40 };
    const FAR: i32 = 16;
    const COMES_FROM_SOMEWHERE: std::ops::RangeInclusive<i32> = 0x39..=0x3b;
    const FULL_TURN: i16 = 0x1000;
    let held = world.stage.keys.now;
    let way = first_of(held, keys::LEFT, keys::RIGHT);
    if way != 0 {
        let speed = MOVE.next(world.stage.turn_speed, was_held(world, way, [keys::LEFT, keys::RIGHT]));
        world.stage.turn_speed = speed;
        camera::pan(world, way * speed * FAR, true);
    }
    let way = first_of(held, keys::FORWARD, keys::BACK);
    if way != 0 {
        let speed = MOVE.next(world.stage.pan_speed, was_held(world, way, [keys::FORWARD, keys::BACK]));
        world.stage.pan_speed = speed;
        camera::pan(world, -way * speed * FAR, false);
    }
    let way = balance(held, keys::AIM_DOWN, keys::AIM_UP);
    if COMES_FROM_SOMEWHERE.contains(&world.stage.weapon) && way != 0 {
        let speed = TURN.next(world.stage.aim_speed, was_held(world, way, [keys::AIM_DOWN, keys::AIM_UP]));
        world.stage.aim_speed = speed;
        let direction = &mut world.stage.climb;
        if way > 0 {
            *direction = direction.wrapping_add(speed as i16) & (FULL_TURN - 1);
        } else {
            *direction = direction.wrapping_sub(speed as i16);
            if *direction < 0 {
                *direction = direction.wrapping_add(FULL_TURN);
            }
        }
    }
    if held & DIRECTIONS == 0 {
        camera::pan(world, stick.side * 3, true);
        camera::pan(world, stick.ahead * 3, false);
    }
}

/// Through a sight every movement turns the pig or its weapon. The closer the picture is, the finer.
fn look_through_sight(world: &mut World, stick: Stick) {
    const MOVE: Pace = Pace { by: 1, most: 0x10 };
    const CLOSER: i32 = 0x20;
    let pig = world.stage.pig();
    let held = world.stage.keys.now;
    let way = balance(held, keys::FORWARD, keys::BACK);
    if way != 0 {
        let speed = MOVE.next(world.stage.pan_speed, was_held(world, way, [keys::FORWARD, keys::BACK]));
        world.stage.pan_speed = speed;
        let by = way * finer(world, speed);
        pig::aim(world, pig, by);
    }
    let way = balance(held, keys::LEFT, keys::RIGHT);
    if way != 0 {
        let speed = MOVE.next(world.stage.turn_speed, was_held(world, way, [keys::LEFT, keys::RIGHT]));
        world.stage.turn_speed = speed;
        let by = way * finer(world, speed);
        turn(world, pig, by);
    }
    if has_telescope(world) {
        camera::zoom_in(world, CLOSER);
    }
    if held & DIRECTIONS != 0 {
        return;
    }
    let before = Stick::of(world.stage.stick_before);
    if stick.ahead != 0 {
        let speed = MOVE.by_stick(world.stage.pan_speed, stick.ahead, before.ahead);
        world.stage.pan_speed = speed;
        let by = -stick.ahead.signum() * finer(world, speed);
        pig::aim(world, pig, by);
    }
    if stick.side != 0 {
        let speed = MOVE.by_stick(world.stage.turn_speed, stick.side, before.side);
        world.stage.turn_speed = speed;
        let by = stick.side.signum() * finer(world, speed);
        turn(world, pig, by);
    }
}

impl Pace {
    /// With the stick it only gets faster when that was held a good way in the same direction in the step before. Otherwise the
    /// speed is what the stick was then: slow, or even against the way it is held now.
    fn by_stick(self, speed: i32, now: i32, before: i32) -> i32 {
        const FAR: i32 = 0x20;
        let along = before * now.signum();
        // To the one side it has to be a little farther than to the other.
        let is_far = if now > 0 { along > FAR } else { along >= FAR };
        if is_far { (speed + self.by).min(self.most) } else { along / 16 }
    }
}

/// Weapons whose sight can come closer.
fn has_telescope(world: &World) -> bool {
    matches!(world.stage.weapon, 0xb | 0x40)
}

fn finer(world: &World, speed: i32) -> i32 {
    const WHOLE: i32 = 0x1000;
    if has_telescope(world) { ((WHOLE - world.camera.zoom) * speed / WHOLE).max(1) } else { speed }
}
