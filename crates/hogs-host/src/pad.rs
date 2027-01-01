//! Keyboard and pad as the battle knows them: which keys count, and how far the stick is held.
//!
//! [`read`] turns the state of the devices into that. It keeps nothing and asks nobody, so what it gives back for each step is
//! all a recording needs. The devices themselves are in [`crate::pads`].

use hogs_render::hud::buttons::Pad;
use hogs_render::hud::prompts::{Key, Prompts};
use hogs_sim::stage::{keys, Choice, State};
use hogs_sim::world::World;

/// The keys that are down, by the numbers SDL gives their places on the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Held([u64; Held::KEYS / 64]);

impl Held {
    pub const KEYS: usize = 512;

    pub fn press(&mut self, key: u16) {
        self.0[usize::from(key) / 64] |= 1u64 << (key % 64);
    }

    pub fn holds(&self, key: u16) -> bool {
        self.0[usize::from(key) / 64] & (1u64 << (key % 64)) != 0
    }

    /// The first of those that are down.
    pub fn first(&self) -> Option<u16> {
        (0..Held::KEYS as u16).find(|&key| self.holds(key))
    }

    /// Those that are down here or in the other one.
    pub fn or(self, other: Held) -> Held {
        Held(std::array::from_fn(|i| self.0[i] | other.0[i]))
    }

    /// Those that are down here and not in the other one.
    pub fn without(self, other: Held) -> Held {
        Held(std::array::from_fn(|i| self.0[i] & !other.0[i]))
    }
}

/// Buttons of a pad by their place, a bit each. An Xbox pad calls the first four A, B, X and Y, one for the PlayStation cross,
/// circle, square and triangle.
pub mod button {
    pub const SOUTH: u32 = 1;
    pub const EAST: u32 = 1 << 1;
    pub const WEST: u32 = 1 << 2;
    pub const NORTH: u32 = 1 << 3;
    pub const BACK: u32 = 1 << 4;
    pub const START: u32 = 1 << 6;
    pub const LEFT_STICK: u32 = 1 << 7;
    pub const RIGHT_STICK: u32 = 1 << 8;
    pub const LEFT_SHOULDER: u32 = 1 << 9;
    pub const RIGHT_SHOULDER: u32 = 1 << 10;
    pub const UP: u32 = 1 << 11;
    pub const DOWN: u32 = 1 << 12;
    pub const LEFT: u32 = 1 << 13;
    pub const RIGHT: u32 = 1 << 14;
    /// The triggers count as pressed from half of their way on.
    pub const LEFT_TRIGGER: u32 = 1 << 15;
    pub const RIGHT_TRIGGER: u32 = 1 << 16;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PadState {
    pub buttons: u32,
    /// The left stick to the right and back, then the right one.
    pub sticks: [i16; 4],
}

/// What a person has in the hands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Devices {
    pub keyboard: Held,
    pub pad: Option<PadState>,
    /// The pad that was played with has been pulled out since the last reading.
    pub was_pulled_out: bool,
}

/// How a pad is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sticks {
    /// The game for the PC: one stick, that has to be held more than half way.
    One,
    /// The game for the PlayStation: both, from a quarter of the way on. The right one looks around and aims.
    Both,
}

/// Which key and which button stand for each of the sixteen keys of the game, in the order of their bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bindings {
    pub keys: [u16; 16],
    pub buttons: [u32; 16],
    pub sticks: Sticks,
}

/// Places on the keyboard, by the numbers of SDL.
mod key {
    pub const RETURN: u16 = 40;
    pub const ESCAPE: u16 = 41;
    pub const BACKSPACE: u16 = 42;
    pub const SPACE: u16 = 44;
    pub const PAGE_UP: u16 = 75;
    pub const PAGE_DOWN: u16 = 78;
    pub const RIGHT: u16 = 79;
    pub const LEFT: u16 = 80;
    pub const DOWN: u16 = 81;
    pub const UP: u16 = 82;
    pub const PAD_DIVIDE: u16 = 84;
    pub const PAD_MULTIPLY: u16 = 85;
    pub const PAD_7: u16 = 95;
    pub const PAD_PERIOD: u16 = 99;
    pub const RIGHT_CONTROL: u16 = 228;
    pub const RIGHT_SHIFT: u16 = 229;
}

/// Forward, back, left, right; put away, act, jump, menu; look around and a second key that only counts while the camera flies
/// freely; aim down and up; look around again and one without a meaning; pause and select.
const KEYS: [u16; 16] = [
    key::UP, key::DOWN, key::LEFT, key::RIGHT, key::BACKSPACE, key::SPACE, key::RIGHT_SHIFT, key::RETURN,
    key::RIGHT_CONTROL, key::PAD_7, key::PAGE_DOWN, key::PAGE_UP, key::PAD_DIVIDE, key::PAD_MULTIPLY, key::ESCAPE, key::PAD_PERIOD,
];

impl Bindings {
    /// The place on the keyboard for one of the keys of the game.
    pub fn key_for(&self, key: u32) -> u16 {
        self.keys[key.trailing_zeros() as usize]
    }

    /// The buttons of the game for the PlayStation.
    pub const CONSOLE: Bindings = Bindings {
        keys: KEYS,
        buttons: [
            button::UP, button::DOWN, button::LEFT, button::RIGHT, button::NORTH, button::SOUTH, button::WEST, button::EAST,
            button::LEFT_SHOULDER, button::LEFT_TRIGGER, button::RIGHT_SHOULDER, button::RIGHT_TRIGGER,
            button::LEFT_STICK, button::RIGHT_STICK, button::START, button::BACK,
        ],
        sticks: Sticks::Both,
    };

    /// The game for the PC knows a pad's buttons only by numbers. These are the ones an Xbox pad has there under Windows: the
    /// eleventh and the twelfth do not exist, and the cross for the thumb and the triggers do nothing.
    pub const PC: Bindings = Bindings {
        keys: KEYS,
        buttons: [
            0, 0, 0, 0, button::LEFT_SHOULDER, button::SOUTH, button::NORTH, button::EAST,
            button::BACK, button::START, button::WEST, button::RIGHT_SHOULDER,
            0, 0, button::LEFT_STICK, button::RIGHT_STICK,
        ],
        sticks: Sticks::One,
    };
}

/// The keys of the game as the bits of [`hogs_sim::stage::keys`], and the stick as [`hogs_sim::stage::Stage::stick`] has it.
///
/// `moves`: the stick moves something. Where it does not, in menus and while others are at play, it counts as the keys for the
/// four directions.
pub fn read(devices: &Devices, bindings: &Bindings, moves: bool) -> (u32, u32) {
    let mut held = bits(bindings.keys.map(|key| devices.keyboard.holds(key)));
    let mut stick = [0; 4];
    if let Some(pad) = &devices.pad {
        held |= bits(bindings.buttons.map(|button| pad.buttons & button != 0));
        stick = match bindings.sticks {
            Sticks::One => [from_middle(pad.sticks[0]), from_middle(pad.sticks[1]), 0, 0],
            Sticks::Both => pad.sticks.map(from_quarter),
        };
        if !moves {
            held |= directions(stick, bindings.sticks);
        }
    }
    // Whoever loses the pad in the middle of a turn finds the game paused.
    if devices.was_pulled_out && moves {
        held |= keys::START;
    }
    (held, u32::from_le_bytes(stick.map(|way| way as u8)))
}

/// The right one of the four buttons as "no": see [`Denial`].
const NO: u32 = button::EAST;

impl Bindings {
    /// The buttons of a pad for the keys that the game's texts name.
    pub fn prompts(&self, pad: Pad) -> Prompts {
        let sign = |mask: u32| {
            let at = |row: [u32; 4]| row.into_iter().position(|button| button == mask);
            let four = at([button::SOUTH, button::EAST, button::WEST, button::NORTH]).map(|i| pad.four()[i]);
            let edge = at([button::LEFT_SHOULDER, button::LEFT_TRIGGER, button::RIGHT_SHOULDER, button::RIGHT_TRIGGER]).and_then(|i| pad.edge()[i]);
            four.or(edge).or((mask == button::BACK).then(|| pad.middle()))
        };
        // Their places among the sixteen: put away, aim down and up, menu, jump, act, look around.
        const OF_KEYS: [(Key, usize); 7] =
            [(Key::Backspace, 4), (Key::PageDown, 10), (Key::PageUp, 11), (Key::Return, 7), (Key::Shift, 6), (Key::Space, 5), (Key::Control, 8)];
        Key::ALL.map(|key| OF_KEYS.iter().find(|(other, _)| *other == key).and_then(|&(_, place)| sign(self.buttons[place])))
    }

    /// For the pages between the battles, where that button otherwise means yes.
    pub fn with_no(mut self) -> Bindings {
        const PUT_AWAY: usize = 4;
        const MENU: usize = 7;
        self.buttons[PUT_AWAY] |= NO;
        self.buttons[MENU] &= !NO;
        self
    }
}

/// What "no" would mean just now in a battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusable {
    /// Nothing: the button does what it does in a battle.
    Nothing,
    /// The menu of weapons closes, and no weapon is taken.
    Weapons,
    /// The game goes on.
    Pause,
    /// Whether to leave the battle, and whether "yes" is chosen.
    Leaving { is_yes: bool },
    /// Whether to play on this level made by lot, and whether that is chosen.
    Level { is_yes: bool },
}

impl Refusable {
    pub fn now(world: &World) -> Refusable {
        let stage = &world.stage;
        match stage.state {
            State::SkillMenu => Refusable::Weapons,
            State::Paused if stage.pause.asks => Refusable::Leaving { is_yes: stage.pause.is_sure },
            State::Paused => Refusable::Pause,
            State::Opening => Refusable::Level { is_yes: stage.choice == Choice::Begin },
            _ => Refusable::Nothing,
        }
    }
}

/// The right one of the four buttons says no wherever something can be refused, and does what it always does elsewhere. It is
/// put into the keys of the game here, before the battle and the recording get them: neither knows of it.
///
/// Pressed once it refuses one thing. What it does then lasts until it is let go, whatever comes next.
#[derive(Debug, Default)]
pub struct Denial {
    /// What was refused when it went down, as long as it is down.
    refused: Option<Refusable>,
}

impl Denial {
    /// Whether its button is held.
    pub fn is_down(devices: &Devices) -> bool {
        devices.pad.is_some_and(|pad| pad.buttons & NO != 0)
    }

    /// As [`read`], for the next step of the battle.
    pub fn read(&mut self, devices: &Devices, bindings: &Bindings, moves: bool, now: Refusable) -> (u32, u32) {
        let mut devices = *devices;
        // Whoever has put "act" on this button needs it for saying yes.
        let is_yes = bindings.buttons[5] == NO;
        let Some(pad) = devices.pad.as_mut().filter(|pad| pad.buttons & NO != 0 && !is_yes) else {
            self.refused = None;
            return read(&devices, bindings, moves);
        };
        let keys = match (*self.refused.get_or_insert(now), now) {
            (Refusable::Nothing, _) => return read(&devices, bindings, moves),
            (Refusable::Weapons, _) => keys::PUT_AWAY,
            (Refusable::Pause, _) => keys::START,
            // First to the "no", then it is taken. When the question is gone nothing more happens.
            (Refusable::Leaving { .. }, Refusable::Leaving { is_yes: true }) => keys::RIGHT,
            (Refusable::Leaving { .. }, Refusable::Leaving { is_yes: false }) => keys::ACTION,
            (Refusable::Level { .. }, Refusable::Level { is_yes: true }) => keys::DOWN,
            (Refusable::Level { .. }, Refusable::Level { is_yes: false }) => keys::ACTION,
            _ => 0,
        };
        pad.buttons &= !NO;
        let (held, stick) = read(&devices, bindings, moves);
        (held | keys, stick)
    }
}

fn bits(held: [bool; 16]) -> u32 {
    held.iter().enumerate().map(|(bit, &held)| u32::from(held) << bit).sum()
}

fn directions([side, back, ..]: [i8; 4], sticks: Sticks) -> u32 {
    let least = match sticks {
        Sticks::One => 0,
        Sticks::Both => 100,
    };
    let way = |way: i8, less: u32, more: u32| {
        if i32::from(way) < -least { less } else if i32::from(way) > least { more } else { 0 }
    };
    way(side, keys::LEFT, keys::RIGHT) | way(back, keys::FORWARD, keys::BACK)
}

/// The PC's stick: Windows leaves out half of the way and stretches the rest, then the game leaves out a little more at the
/// beginning and at the end.
fn from_middle(way: i16) -> i8 {
    const WHOLE: i32 = 0x8000;
    const HALF: i32 = WHOLE / 2;
    const LEAST: i32 = 0x800;
    const MOST: i32 = 30_000;
    let way = i32::from(way);
    let stretched = way.signum() * (way.abs() - HALF).max(0) * WHOLE / (WHOLE - HALF);
    let way = if stretched.abs() < LEAST { 0 } else { stretched.clamp(-MOST, MOST) };
    (way * 0x7f / MOST) as i8
}

/// The PlayStation's sticks: a quarter of the way counts as the middle, and three quarters are all.
fn from_quarter(way: i16) -> i8 {
    const QUARTER: i32 = 64;
    let way = i32::from(way >> 8);
    let beyond = (way.abs() - QUARTER).max(0) * 2;
    (way.signum() * beyond).clamp(-128, 127) as i8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyboard(held: &[u16]) -> Devices {
        let mut keyboard = Held::default();
        held.iter().for_each(|&key| keyboard.press(key));
        Devices { keyboard, ..Devices::default() }
    }

    fn pad(buttons: u32, sticks: [i16; 4]) -> Devices {
        Devices { pad: Some(PadState { buttons, sticks }), ..Devices::default() }
    }

    #[test]
    fn once_pressed_it_refuses_one_thing() {
        let (up, down) = (pad(0, [0; 4]), pad(button::EAST, [0; 4]));
        let given = |sequence: &[(&Devices, Refusable)]| {
            let mut denial = Denial::default();
            sequence.iter().map(|&(devices, now)| denial.read(devices, &Bindings::CONSOLE, true, now).0).collect::<Vec<_>>()
        };
        let (none, sure, unsure) = (Refusable::Nothing, Refusable::Leaving { is_yes: true }, Refusable::Leaving { is_yes: false });
        // It opens the menu and is held, let go, closes it and is held again: each time only one of both.
        assert_eq!(given(&[(&down, none), (&down, Refusable::Weapons), (&up, Refusable::Weapons), (&down, Refusable::Weapons), (&down, none), (&up, none), (&down, none)]),
            [keys::MENU, keys::MENU, 0, keys::PUT_AWAY, keys::PUT_AWAY, 0, keys::MENU]);
        // The question goes, but the pause stays until it is pressed anew.
        assert_eq!(given(&[(&down, sure), (&down, unsure), (&down, Refusable::Pause), (&up, Refusable::Pause), (&down, Refusable::Pause), (&down, none)]),
            [keys::RIGHT, keys::ACTION, 0, 0, keys::START, keys::START]);
        assert_eq!(given(&[(&down, unsure), (&down, Refusable::Pause)]), [keys::ACTION, 0]);
        let level = |is_yes| Refusable::Level { is_yes };
        assert_eq!(given(&[(&down, level(true)), (&down, level(false)), (&down, none)]), [keys::DOWN, keys::ACTION, 0]);
    }

    #[test]
    fn no_on_the_pages() {
        let pages = Bindings::CONSOLE.with_no();
        assert_eq!([button::EAST, button::NORTH, button::SOUTH].map(|button| read(&pad(button, [0; 4]), &pages, false).0), [keys::PUT_AWAY, keys::PUT_AWAY, keys::ACTION]);
        let mut own = Bindings::CONSOLE;
        own.buttons.swap(5, 7);
        assert_eq!(Denial::default().read(&pad(button::EAST, [0; 4]), &own, true, Refusable::Pause).0, keys::ACTION, "somebody's own yes");
    }

    #[test]
    fn every_key_has_its_bit() {
        for (bit, &key) in KEYS.iter().enumerate() {
            assert_eq!(read(&keyboard(&[key]), &Bindings::PC, true), (1 << bit, 0));
            assert_eq!(KEYS.iter().filter(|&&other| other == key).count(), 1);
        }
        let several = keyboard(&[key::UP, key::SPACE, key::ESCAPE]);
        assert_eq!(read(&several, &Bindings::CONSOLE, true).0, keys::FORWARD | keys::ACTION | keys::START);
        assert_eq!(read(&keyboard(&[0, 511]), &Bindings::PC, true), (0, 0));
    }

    #[test]
    fn buttons() {
        let console = |button| read(&pad(button, [0; 4]), &Bindings::CONSOLE, true).0;
        assert_eq!([button::SOUTH, button::EAST, button::WEST, button::NORTH].map(console), [keys::ACTION, keys::MENU, keys::JUMP, keys::PUT_AWAY]);
        assert_eq!([button::RIGHT_SHOULDER, button::RIGHT_TRIGGER, button::START].map(console), [keys::AIM_DOWN, keys::AIM_UP, keys::START]);
        assert_eq!(console(button::LEFT_SHOULDER) | console(button::LEFT_STICK), keys::CAMERA);
        let pc = |button| read(&pad(button, [0; 4]), &Bindings::PC, true).0;
        assert_eq!([button::SOUTH, button::UP, button::RIGHT_TRIGGER].map(pc), [keys::ACTION, 0, 0]);
    }

    #[test]
    fn the_stick_of_the_pc() {
        let steps = [0, 16_384, 17_407, 17_408, 24_576, 31_384, 32_767, -17_408, -32_768].map(from_middle);
        assert_eq!(steps, [0, 0, 0, 8, 69, 127, 127, -8, -127]);
        let held = pad(0, [32_767, -32_768, 32_767, 32_767]);
        assert_eq!(read(&held, &Bindings::PC, true), (0, 0x0000_817f), "the second stick does nothing");
        assert_eq!(read(&held, &Bindings::PC, false).0, keys::RIGHT | keys::FORWARD);
    }

    #[test]
    fn the_sticks_of_the_console() {
        let steps = [0, 64 << 8, 65 << 8, 100 << 8, 127 << 8, -65 << 8, -128 << 8].map(from_quarter);
        assert_eq!(steps, [0, 0, 2, 72, 126, -2, -128]);
        let held = pad(0, [0, 32_767, -32_768, 65 << 8]);
        assert_eq!(read(&held, &Bindings::CONSOLE, true), (0, 0x0280_7e00));
        // For the four directions it has to be held further.
        let menu = |back: i16| read(&pad(0, [0, back << 8, 0, 0]), &Bindings::CONSOLE, false).0;
        assert_eq!([114, 115, -114, -115].map(menu), [0, keys::BACK, 0, keys::FORWARD]);
    }

    #[test]
    fn a_pad_that_is_gone_pauses() {
        let gone = Devices { was_pulled_out: true, ..Devices::default() };
        assert_eq!((read(&gone, &Bindings::CONSOLE, true).0, read(&gone, &Bindings::CONSOLE, false).0), (keys::START, 0));
    }

    #[test]
    fn a_pad_has_buttons_for_the_keys_in_texts() {
        use hogs_render::hud::buttons::Button::*;
        // Backspace, page down, page up, return, shift, space, control.
        let all = |pad| Bindings::CONSOLE.prompts(pad);
        assert_eq!(all(Pad::PlayStation), [Triangle, R1, R2, Circle, Square, Cross, L1].map(Some));
        assert_eq!(all(Pad::XboxOne), [YellowY, Rb, Rt, RedB, BlueX, GreenA, Lb].map(Some));
        assert_eq!(all(Pad::SwitchLeft)[2], None, "it has no such button");
        let mut own = Bindings::CONSOLE;
        own.buttons[5] = button::NORTH;
        assert_eq!(own.prompts(Pad::Xbox360)[5], Some(YellowY), "as the player has chosen");
    }

    #[test]
    fn sets_of_keys() {
        let set = |held: &[u16]| keyboard(held).keyboard;
        assert_eq!(set(&[1, 70]).or(set(&[300])), set(&[1, 70, 300]));
        assert_eq!(set(&[1, 70, 300]).without(set(&[70, 5])), set(&[1, 300]));
    }
}
