//! The pause and its menu: go on, two volumes, the speech, and leaving the battle. What it looks like is the screen's.

use crate::camera::way;
use crate::stage::{keys, Keys, State};
use crate::use_weapon::show_turret;
use crate::world::{View, Volume, Wish, World};

/// The lines of the menu, from the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Line {
    #[default]
    GoOn,
    /// How loud everything is, and the effects among it.
    All,
    Effects,
    /// Whether the pigs and the commentator talk at all.
    Speech,
    Leave,
}

impl Line {
    const ALL: [Line; 5] = [Line::GoOn, Line::All, Line::Effects, Line::Speech, Line::Leave];

    fn next(self, down: bool) -> Option<Line> {
        let at = self as usize;
        let at = if down { at + 1 } else { at.checked_sub(1)? };
        Line::ALL.get(at).copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pause {
    pub line: Line,
    /// It asks whether the player is sure to leave, and what the answer is so far.
    pub asks: bool,
    pub is_sure: bool,
    /// Has had its keys in this step already. Every step of the battle begins without it.
    pub is_done: bool,
    /// What it goes back to, and whether something was being shown then.
    pub state_before: State,
    pub showed_event: bool,
}

impl Default for Pause {
    fn default() -> Self {
        Pause { line: Line::GoOn, asks: false, is_sure: false, is_done: false, state_before: State::Normal, showed_event: false }
    }
}

impl Pause {
    fn begin_anew(&mut self) {
        (self.line, self.asks, self.is_sure) = (Line::GoOn, false, false);
    }
}

/// The menu goes this way with every press of a key, a little more quietly than the menu of weapons.
fn click(world: &mut World, pitch: u8) {
    world.wish(Wish::Sound { number: 0x61, volume: 80, pan: 0, pitch, place: None, sort: 0 });
}
const USUAL: u8 = 100;
const SWITCH: u8 = 130;
const SLIDE: u8 = 150;

/// Asked for with the start key: the pause begins, or its menu gets the keys. `by_other`: those of the person who is not at play.
pub fn pause(world: &mut World, by_other: bool) -> State {
    let stage = &mut world.stage;
    if stage.pause.is_done || stage.charge != 0 || stage.aims {
        if stage.state != State::Paused {
            stage.paused_by = None;
        }
        return stage.state;
    }
    let pressed = if by_other { stage.others } else { stage.keys };
    if pressed.pressed(keys::START) {
        if stage.state == State::Paused { go_on(world) } else { begin(world) }
    } else if pressed.pressed(keys::ACTION) {
        choose(world);
    } else {
        move_about(world, pressed);
        world.stage.pause.is_done = true;
    }
    world.stage.state
}

fn begin(world: &mut World) {
    /// Views one does not come back to: through sights and around. Then it is the one behind the pig.
    const SIGHTS: [i32; 3] = [way::SIGHT, way::GUN_SIGHT, way::AROUND];
    let state = world.stage.state;
    let pause = &mut world.stage.pause;
    (pause.showed_event, pause.state_before, pause.is_done) = (world.battle.shows_event, state, true);
    pause.begin_anew();
    world.battle.shows_event = true;
    world.wish(Wish::HoldSounds(true));
    click(world, USUAL);
    world.stage.state = State::Paused;
    show_turret(world, true);
    world.stage.view_before = if SIGHTS.contains(&world.camera.mode) {
        world.end_zoom();
        way::READY
    } else {
        world.camera.mode
    };
    world.view(View::Overview, false);
    for player in 0..world.stage.players.len() {
        world.wish(Wish::EndShake { player });
    }
}

pub(crate) fn go_on(world: &mut World) {
    let pause = &mut world.stage.pause;
    pause.begin_anew();
    pause.is_done = true;
    let Pause { state_before, showed_event, .. } = *pause;
    (world.stage.state, world.stage.paused_by) = (state_before, None);
    world.battle.shows_event = showed_event;
    world.wish(Wish::HoldSounds(false));
    world.view(View::of_number(world.stage.view_before), true);
    click(world, USUAL);
}

fn choose(world: &mut World) {
    let pause = &mut world.stage.pause;
    match (pause.asks, pause.line) {
        (false, Line::GoOn) => go_on(world),
        (false, Line::Leave) => {
            (pause.asks, pause.is_sure, pause.is_done) = (true, false, true);
            click(world, USUAL);
        }
        // Nothing to choose there. The other keys of this step do not count either.
        (false, _) => {}
        (true, _) if !pause.is_sure => {
            (pause.asks, pause.is_done) = (false, true);
            click(world, USUAL);
        }
        (true, _) => {
            pause.begin_anew();
            pause.is_done = true;
            world.battle.shows_event = pause.showed_event;
            click(world, USUAL);
            world.stage.go(State::Left);
            world.stage.paused_by = None;
        }
    }
}

/// Up and down through the lines, to the sides through what a line can be. Two keys that go against each other do nothing.
fn move_about(world: &mut World, pressed: Keys) {
    let both = |first: u32, second: u32| pressed.holds(first) && pressed.holds(second);
    if !both(keys::FORWARD, keys::BACK) {
        let down = !pressed.pressed(keys::FORWARD);
        // The lines go on also behind the question whether one is sure.
        if let (true, Some(next)) = (!down || pressed.pressed(keys::BACK), world.stage.pause.line.next(down)) {
            click(world, USUAL);
            world.stage.pause.line = next;
        }
    }
    if !both(keys::LEFT, keys::RIGHT) && (pressed.holds(keys::LEFT) || pressed.holds(keys::RIGHT)) {
        let is_right = pressed.holds(keys::RIGHT);
        let is_new = pressed.pressed(if is_right { keys::RIGHT } else { keys::LEFT });
        change(world, is_right, is_new);
    }
}

/// The volumes move for as long as a key is held, the switches once.
fn change(world: &mut World, is_right: bool, is_new: bool) {
    let pause = world.stage.pause;
    if pause.asks {
        // "Yes" is on the left.
        if is_new && pause.is_sure == is_right {
            click(world, SWITCH);
            world.stage.pause.is_sure = !is_right;
        }
        return;
    }
    match pause.line {
        Line::All => slide(world, Volume::All, is_right),
        Line::Effects => slide(world, Volume::Effects, is_right),
        Line::Speech if is_new && world.battle.has_speech != is_right => {
            click(world, SWITCH);
            world.battle.has_speech = is_right;
            if !is_right && world.battle.voice != 0 {
                world.wish(Wish::EndSpeech);
            }
        }
        _ => {}
    }
}

/// Heard only as long as it still gets louder; downwards always.
fn slide(world: &mut World, which: Volume, up: bool) {
    const STEP: i16 = 5;
    const MOST: i16 = 100;
    let volume = &mut world.stage.volumes[which as usize];
    let wanted = *volume + if up { STEP } else { -STEP };
    *volume = wanted.clamp(0, MOST);
    let to = *volume;
    world.wish(Wish::SetVolume { which, to });
    if !up || wanted <= MOST {
        click(world, SLIDE);
    }
}
