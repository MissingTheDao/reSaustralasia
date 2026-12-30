//! The menu of weapons and skills: four rows of four, moved through with the keys. And what follows when something was chosen.

use crate::camera::way;
use crate::pig::take_weapon;
use crate::stage::{keys, Parts, State};
use crate::use_weapon::{let_go, Entry, Line, LINES};
use crate::world::{Text, View, Wish, World};

const ROWS: i32 = 4;
const COLUMNS: i32 = 4;

/// Passes the turn.
const PASS: i32 = 0x41;

/// The menu becomes empty, and its first field is the one that is chosen.
pub fn clear_menu(world: &mut World) {
    world.stage.menu_since = world.battle.clock;
    world.stage.menu = [Entry::default(); LINES];
    world.stage.menu_cursor = [0, 0];
}

fn click(world: &mut World) {
    world.wish(Wish::Sound { number: 0x61, volume: 90, pan: 100, pitch: 100, place: None, sort: 2 });
}

fn snap(world: &mut World) {
    world.wish(Wish::Sound { number: 0x60, volume: 90, pan: 100, pitch: 100, place: None, sort: 2 });
}

/// One step with the menu open. What it looks like is the screen's.
pub fn weapon_menu(world: &mut World, parts: &mut dyn Parts) -> State {
    if world.stage.keys.pressed(keys::START) {
        let state = parts.pause(world, false);
        if world.stage.charge == 0 {
            return state;
        }
    }
    if world.stage.menu[0].weapon != 0 {
        move_cursor(world);
    }
    let pressed = world.stage.keys;
    if pressed.pressed(keys::ACTION) {
        let [row, column] = world.stage.menu_cursor;
        let entry = world.stage.menu[(row * COLUMNS + column) as usize];
        if entry.weapon != 0 && entry.sort == Line::There {
            choose(world, parts, entry.weapon);
        }
    } else if pressed.pressed(keys::PUT_AWAY) {
        put_away(world);
    }
    world.stage.state
}

fn is_empty(world: &World, [row, column]: [i32; 2]) -> bool {
    world.stage.menu[(row * COLUMNS + column) as usize].weapon == 0
}

/// The last field of those that are filled without a gap. The very last one, which passes the turn, does not count.
fn last_filled(world: &World) -> [i32; 2] {
    let fields = (ROWS * COLUMNS - 1) as usize;
    let count = world.stage.menu[..fields].iter().position(|entry| entry.weapon == 0).unwrap_or(1);
    let last = count as i32 - 1;
    [last / COLUMNS, last % COLUMNS]
}

/// Each direction by itself. Up and to the left one gets from the end of the turn back to the last weapon, down and to the right from
/// there to the end of the turn.
fn move_cursor(world: &mut World) {
    const END: [i32; 2] = [ROWS - 1, COLUMNS - 1];
    for (axis, back, on) in [(0, keys::FORWARD, keys::BACK), (1, keys::LEFT, keys::RIGHT)] {
        let by = if world.stage.keys.pressed(back) {
            -1
        } else if world.stage.keys.pressed(on) {
            1
        } else {
            continue;
        };
        click(world);
        let mut next = world.stage.menu_cursor;
        next[axis] += by;
        if !(0..=END[axis]).contains(&next[axis]) {
            continue;
        }
        world.stage.menu_cursor = match is_empty(world, next) {
            false => next,
            true if by < 0 => last_filled(world),
            true => END,
        };
    }
}

fn close(world: &mut World) {
    world.stage.menu_is_open = false;
    world.stage.state = world.stage.before;
    world.draw_weapon(true);
}

fn put_away(world: &mut World) {
    snap(world);
    close(world);
    if world.battle.shows_mines && world.battle.lesson.part == 1 {
        world.battle.lesson.part = 0;
        world.wish(Wish::EndMessage);
    }
}

fn choose(world: &mut World, parts: &mut dyn Parts, weapon: i32) {
    snap(world);
    click(world);
    world.stage.weapon = weapon;
    let pig = world.stage.pig();
    take_weapon(world, pig, weapon);
    close(world);
    if world.battle.shows_mines && weapon != PASS && world.battle.lesson.part >= 1 {
        teach(world, weapon);
    }
    weapon_chosen(world, parts);
}

/// The sergeant in the camp explains what has just been taken.
fn teach(world: &mut World, weapon: i32) {
    const BAYONET: i32 = 3;
    const RIFLE: i32 = 7;
    const GRENADE: i32 = 0x13;
    /// What the speech says of itself while he talks already.
    const TALKS: i32 = 2;
    world.battle.lesson.part += 1;
    let part = world.battle.lesson.part;
    let (text, speech) = match weapon {
        BAYONET if part == 2 => (0xd6, 5),
        RIFLE if part == 2 => (0xda, 9),
        // He repeats it for every fifth thing that is taken.
        GRENADE if part % 5 == 0 && world.battle.voice != TALKS => (0xdf, 0xe),
        _ => return,
    };
    world.wish(Wish::Message { text: Text::Plain(text), time: 1000, priority: 5 });
    world.wish(Wish::Speech { number: speech });
}

/// Some of what can be chosen is no weapon: it is used at once, or the camera goes up to show the map.
pub fn weapon_chosen(world: &mut World, parts: &mut dyn Parts) {
    const AT_ONCE: [i32; 5] = [0x35, 0x37, 0x3c, 0x3d, 0x42];
    const MAP: i32 = 0x3f;
    /// Ways of the camera one does not come back to.
    const ON_ITS_OWN: [i32; 3] = [way::WATCHES, way::OVERVIEW, way::ABOVE];
    let weapon = world.stage.weapon;
    if AT_ONCE.contains(&weapon) {
        let_go(world, parts);
    } else if weapon == MAP {
        let mode = world.camera.mode;
        world.stage.view_before = if ON_ITS_OWN.contains(&mode) { way::READY } else { mode };
        world.view(View::Overview, false);
        world.stage.flies_over_map = true;
    }
}
