//! A turn in its usual state: what the keys and the stick do with the pig at play when no weapon wants them. And the far
//! noise of other battles that is heard all the time.

use crate::angles::along;
use crate::pig::{self, pig_mut, take_weapon, Pig};
use crate::stage::{keys, Parts, State};
use crate::use_weapon::{can_choose, show_turret, turn};
use crate::walking::{jump, walk};
use crate::weapons::{LEAVE_BUILDING, LEAVE_VEHICLE};
use crate::world::{Text, View, Wish, World};

/// How the camera looks, by the original's numbers: through the sight of a weapon in the hands or of a gun, and around.
const SIGHT: i32 = 0xe;
const GUN_SIGHT: i32 = 0x11;
const LOOKS_AROUND: i32 = 0x12;

/// As fast as it can. Backwards the pig itself is slower.
const FULL: i32 = 0x40;

/// One step of the usual state.
pub fn walk_part(world: &mut World, parts: &mut dyn Parts) -> State {
    /// Weapons that call for help from the air. With them the key for getting in means something else.
    const CALLS: std::ops::RangeInclusive<i32> = 0x39..=0x3b;
    if world.stage.keys.pressed(keys::START) {
        let state = parts.pause(world, false);
        if world.stage.charge == 0 {
            if world.camera.mode == SIGHT {
                world.end_zoom();
            }
            rest_fingers(world);
            return state;
        }
    }
    if world.stage.keys.holds(keys::CAMERA) {
        look_around(world);
        return parts.fly_camera(world);
    }
    if world.stage.keys.before & keys::CAMERA != 0 {
        look_back(world);
    }
    let is_free = world.stage.charge == 0;
    if world.stage.keys.pressed(keys::PUT_AWAY) && is_free && !CALLS.contains(&world.stage.weapon) {
        get_in_or_out(world, parts);
    }
    if world.stage.keys.pressed(keys::MENU) && opens_menu(world) {
        open_menu(world, parts);
        return world.stage.state;
    }
    if world.stage.keys.pressed(keys::JUMP) && can_jump(world) {
        let pig = world.stage.pig();
        if jump(world, pig) {
            world.stage.go(State::Waits);
        }
    }
    move_by_keys(world);
    move_by_stick(world);
    world.stage.state
}

/// The next press of a key begins slowly again.
fn rest_fingers(world: &mut World) {
    let stage = &mut world.stage;
    (stage.turn_speed, stage.aim_speed, stage.pan_speed) = (0, 0, 0);
}

/// While the key for it is held the player looks through a sight, or around.
fn look_around(world: &mut World) {
    let pig = world.stage.pig();
    let before = world.camera.mode;
    let can_aim = pig::can_move_aim(world, pig);
    let goal = match world.stage.weapon {
        6..=0xf | 0x11 | 0x12 | 0x40 if can_aim => SIGHT,
        0x2d | 0x2e if can_aim => GUN_SIGHT,
        _ => LOOKS_AROUND,
    };
    if before == goal {
        return;
    }
    if goal == GUN_SIGHT {
        show_turret(world, false);
    }
    if !matches!(before, SIGHT | GUN_SIGHT | LOOKS_AROUND) {
        world.stage.view_before = before;
    }
    world.view(View::of_number(goal), false);
    world.stage.sight_for = 0;
    rest_fingers(world);
}

/// The key was let go: the camera goes back to where it was.
fn look_back(world: &mut World) {
    if world.camera.mode == SIGHT {
        world.end_zoom();
    }
    show_turret(world, true);
    let view = View::of_number(world.stage.view_before);
    world.view(view, false);
    rest_fingers(world);
}

/// Out of what the pig sits in, or into what is near. Both are used like weapons.
fn get_in_or_out(world: &mut World, parts: &mut dyn Parts) {
    let id = world.stage.pig();
    let pig = pig_mut(world, id);
    let state = pig.state;
    let (weapon, is_outside) = match state {
        _ if state == Pig::ABOARD[0] => (LEAVE_VEHICLE, false),
        _ if state == Pig::ABOARD[1] => (LEAVE_BUILDING, false),
        _ if pig.near_vehicle.is_some() => (LEAVE_VEHICLE, true),
        _ if pig.near_building.is_some() => (LEAVE_BUILDING, true),
        _ => return,
    };
    if is_outside {
        // Whoever sits puts a weapon away without a movement: for this moment the pig sits.
        pig.state = Pig::ABOARD[0];
    }
    world.drop_weapon();
    pig_mut(world, id).state = state;
    world.stage.weapon = weapon;
    take_weapon(world, id, weapon);
    world.draw_weapon(true);
    parts.weapon_chosen(world);
}

fn opens_menu(world: &mut World) -> bool {
    let pig = world.stage.pig();
    world.stage.charge == 0 && world.stage.state != State::SkillMenu && can_choose(world, pig) && !world.stage.is_held
}

/// The list of weapons to choose from.
fn open_menu(world: &mut World, parts: &mut dyn Parts) {
    /// The last line and the last column. There stands what ends the turn.
    const LAST: [i32; 2] = [3, 3];
    const BAYONET: i32 = 3;
    world.wish(Wish::Sound { number: 0x60, volume: 90, pan: 100, pitch: 130, place: None, sort: 2 });
    let before = world.stage.state;
    world.draw_weapon(false);
    (world.stage.before, world.stage.state) = (before, State::SkillMenu);
    world.stage.menu_is_open = true;
    parts.clear_menu(world);
    let pig = world.stage.pig();
    parts.update_menu(world, pig);
    let first = world.stage.menu[0].weapon;
    if first == 0 {
        world.stage.menu_cursor = LAST;
    }
    if world.battle.shows_mines && world.battle.lesson.part == 0 && first != 0 {
        if first == BAYONET {
            world.wish(Wish::Message { text: Text::Plain(213), time: 1000, priority: 5 });
            world.wish(Wish::Speech { number: 4 });
        }
        world.battle.lesson.part = 1;
    }
}

/// Not while the player looks through a sight, or while a shot gathers strength.
fn can_jump(world: &World) -> bool {
    !world.stage.is_drawn || !matches!(world.camera.mode, SIGHT | GUN_SIGHT) && world.stage.charge == 0
}

/// Which of two keys that go against each other counts: -1 for the first, 1 for the second. Together they do nothing.
fn balance(held: u32, [first, second]: [u32; 2]) -> i32 {
    i32::from(held & second != 0) - i32::from(held & first != 0)
}

/// A key works faster the longer it is held.
fn speed_up(speed: i32, is_held_on: bool, by: i32) -> i32 {
    const FASTEST: i32 = 0x20;
    if is_held_on { (speed + by).min(FASTEST) } else { by }
}

fn move_by_keys(world: &mut World) {
    const TURN: i32 = 4;
    const AIM: i32 = 2;
    let pig = world.stage.pig();
    let (now, before) = (world.stage.keys.now, world.stage.keys.before);
    let was_held = |[first, second]: [u32; 2], way: i32| {
        let key = if way < 0 { first } else { second };
        before & key != 0
    };

    let way = -balance(now, [keys::FORWARD, keys::BACK]);
    if way != 0 {
        walk(world, pig, way * FULL);
    }
    let sides = [keys::LEFT, keys::RIGHT];
    let way = balance(now, sides);
    if way != 0 {
        let speed = speed_up(world.stage.turn_speed, was_held(sides, way), TURN);
        world.stage.turn_speed = speed;
        turn(world, pig, way * speed);
    }
    let sides = [keys::AIM_DOWN, keys::AIM_UP];
    let way = balance(now, sides);
    if way != 0 {
        let speed = speed_up(world.stage.aim_speed, was_held(sides, way), AIM);
        world.stage.aim_speed = speed;
        pig::aim(world, pig, way * speed);
    }
}

/// The stick counts where no key is held.
fn move_by_stick(world: &mut World) {
    const ON_FOOT: u32 = keys::FORWARD | keys::BACK | keys::LEFT | keys::RIGHT;
    const AIMING: u32 = keys::AIM_DOWN | keys::AIM_UP;
    let pig = world.stage.pig();
    // To the side, forward, nothing, up: a byte each. Down and back are the positive ones.
    let [side, back, _, down] = world.stage.stick.to_le_bytes().map(|at| i32::from(at as i8) / 2);
    let held = world.stage.keys.now;
    if held & ON_FOOT == 0 {
        if back != 0 {
            // Only the computer knows how to go slowly.
            let by = if pig_mut(world, pig).by_computer { -back } else { -back.signum() * FULL };
            walk(world, pig, by);
        }
        if side != 0 {
            turn(world, pig, side / 2);
        }
    }
    if held & AIMING == 0 && down != 0 {
        pig::aim(world, pig, -down / 2);
    }
}

/// Every few seconds, by lot, a shot or a burst far away from the camera, somewhere around it.
pub fn far_noise(world: &mut World) {
    /// Steps after which each of the three kinds may be heard again. Only one of them gets its turn in a step.
    const PAUSES: [i16; 3] = [250, 100, 125];
    /// The first kind is rare.
    const SELDOM: i32 = 0xf;
    const OFTEN: i32 = 1;
    let quiet_for = world.stage.quiet_for;
    if let Some(kind) = (0..PAUSES.len()).find(|&i| quiet_for[i] > PAUSES[i]) {
        let bits = if kind == 0 { SELDOM } else { OFTEN };
        if world.random.draw() & bits == 0 {
            sound_far_away(world, kind);
        }
        world.stage.quiet_for[kind] = 0;
    }
    for steps in &mut world.stage.quiet_for {
        *steps = steps.wrapping_add(1);
    }
}

fn sound_far_away(world: &mut World, kind: usize) {
    const FAR: i32 = 10_000;
    let heading = world.random.draw() & 0xfff;
    let [dx, dz] = along(FAR, heading).map(|v| v as i16);
    let [x, y, z] = world.camera.place;
    let place = [x.wrapping_add(dx), y, z.wrapping_add(dz)];
    let bits = if kind == 0 { 0xf } else { 0x1f };
    let pitch = (world.random.draw() & bits) as u8 + 90;
    let volume = (world.random.draw() & 0xf) as i16 + 25;
    let number = match kind {
        0 => world.random.draw() & 1,
        1 => world.random.below(3) + 2,
        _ => world.random.below(3) + 5,
    };
    world.sound_at(number, volume, pitch, place);
}
