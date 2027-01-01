//! The keyboard and all pads that are plugged in, as SDL knows them. Pads can come and go at any time, and the one that was
//! touched last is played with. Nothing is taken away from other programs: SDL opens pads so that others can read them, too.

use sdl3_sys::everything::*;
use std::ffi::{c_int, CStr};

use hogs_render::hud::buttons::Pad;
use hogs_render::pages::menu::players::Holder;

use crate::hands::Plugged;
use crate::pad::{button, Devices, Held, PadState};
use crate::rumble::Motors;

struct Opened {
    pad: *mut SDL_Gamepad,
    id: SDL_JoystickID,
    /// From 1 on, and as long as it is plugged in: the lowest that was free.
    number: u8,
    now: PadState,
    /// Buttons that went down since the last reading, however short.
    pressed: u32,
}

/// [`Pads::poll`] for every picture, [`Pads::take`] once for every step of the battle. A key that was pressed and let go between
/// two steps counts for the next one.
pub struct Pads {
    open: Vec<Opened>,
    /// The one that was touched last.
    in_hand: Option<SDL_JoystickID>,
    was_pulled_out: bool,
    /// Alt and Enter turned the window over, and Enter is still down.
    is_for_window: bool,
    keyboard: Held,
    pressed: Held,
    /// What the motors were told last.
    motors: Motors,
}

/// What a key writes on this keyboard, if that is a plain letter or a gap.
pub fn letter_of(key: u16) -> Option<char> {
    // SAFETY: SDL runs, and the function only looks into its table.
    let written = unsafe { SDL_GetKeyFromScancode(SDL_Scancode(key.into()), SDL_Keymod(0), false) };
    char::from_u32(written.0).filter(|letter| letter.is_ascii_alphabetic() || *letter == ' ')
}

impl Pads {
    /// On the main thread, after the window has been opened. Has to be gone before the window goes.
    pub fn open() -> Result<Pads, String> {
        // SAFETY: a plain call into SDL; the result is checked.
        if !unsafe { SDL_InitSubSystem(SDL_INIT_GAMEPAD) } {
            // SAFETY: SDL gives a text that is valid until the next call.
            return Err(format!("no pads: {}", unsafe { CStr::from_ptr(SDL_GetError()) }.to_string_lossy()));
        }
        Ok(Pads { open: Vec::new(), in_hand: None, was_pulled_out: false, is_for_window: false, keyboard: Held::default(), pressed: Held::default(), motors: Motors::default() })
    }

    /// Looks at everything. After the window has asked for its events: they bring the keys up to date.
    pub fn poll(&mut self) {
        // SAFETY: SDL runs.
        unsafe { SDL_UpdateGamepads() };
        self.close_those_gone();
        self.open_new_ones();
        for pad in &mut self.open {
            let now = state(pad.pad);
            if was_touched(pad.now, now) {
                self.in_hand = Some(pad.id);
            }
            pad.pressed |= now.buttons & !pad.now.buttons;
            pad.now = now;
        }
        let mut keyboard = keyboard();
        self.is_for_window = is_for_window(&keyboard, self.is_for_window);
        if self.is_for_window {
            keyboard = Held::default();
        }
        self.pressed = self.pressed.or(keyboard.without(self.keyboard));
        self.keyboard = keyboard;
    }

    /// What went down until now is meant for nobody.
    pub fn forget(&mut self) {
        self.pressed = Held::default();
        self.open.iter_mut().for_each(|pad| pad.pressed = 0);
    }

    /// What is held for the next step of the battle. With another window in front nothing is.
    pub fn take(&mut self, is_active: bool) -> Devices {
        let devices = self.look(is_active);
        self.was_pulled_out = false;
        self.forget();
        devices
    }

    /// As if this key had been pressed.
    pub fn press(&mut self, key: u16) {
        self.pressed.press(key);
    }

    /// The same, and it stays there for the next one who asks.
    pub fn look(&self, is_active: bool) -> Devices {
        let (keyboard, was_pulled_out) = (self.keyboard.or(self.pressed), self.was_pulled_out);
        let in_hand = self.open.iter().find(|pad| self.in_hand == Some(pad.id)).map(|pad| PadState { buttons: pad.now.buttons | pad.pressed, ..pad.now });
        if is_active {
            Devices { keyboard, pad: in_hand, was_pulled_out }
        } else {
            Devices { was_pulled_out, ..Devices::default() }
        }
    }

    /// The same for each by itself.
    pub fn plugged(&self, is_active: bool) -> Plugged {
        let state = |pad: &Opened| if is_active { PadState { buttons: pad.now.buttons | pad.pressed, ..pad.now } } else { PadState::default() };
        Plugged { keyboard: if is_active { self.keyboard.or(self.pressed) } else { Held::default() }, pads: self.open.iter().map(|pad| (pad.number, state(pad))).collect() }
    }

    /// From now on this one is the one in the hands, if it is there.
    pub fn hand_over(&mut self, holder: Holder) {
        self.in_hand = self.open.iter().find(|pad| holder == Holder::Pad(pad.number)).map(|pad| pad.id);
    }

    /// What is written on the pad, and whether it has the small button in the middle on the left. `None` without a pad: then the keys are
    /// shown.
    pub fn kind(&self) -> Option<(Pad, bool)> {
        let pad = self.pad_in_hand()?;
        // SAFETY: the pad is open.
        let (kind, vendor, product, has_middle) =
            unsafe { (SDL_GetGamepadType(pad), SDL_GetGamepadVendor(pad), SDL_GetGamepadProduct(pad), SDL_GamepadHasButton(pad, SDL_GAMEPAD_BUTTON_BACK)) };
        Some((kind_of(kind, vendor, product), has_middle))
    }

    /// Lets the pad shake until the next step says something else. If none comes it stops by itself.
    pub fn shake(&mut self, motors: Motors) {
        /// Longer than a step, so that the motors do not stop in between.
        const LASTS: u32 = 120;
        if motors == Motors::default() && self.motors == motors {
            return;
        }
        self.motors = motors;
        if let Some(pad) = self.pad_in_hand() {
            let strong = u16::from(motors.strong) * 0x101;
            let weak = if motors.weak { u16::MAX } else { 0 };
            // SAFETY: the pad is open. One without motors says no, and nothing follows from that.
            unsafe { SDL_RumbleGamepad(pad, strong, weak, LASTS) };
        }
    }

    fn pad_in_hand(&self) -> Option<*mut SDL_Gamepad> {
        self.open.iter().find(|pad| Some(pad.id) == self.in_hand).map(|pad| pad.pad)
    }

    fn close_those_gone(&mut self) {
        let (in_hand, was_pulled_out) = (&mut self.in_hand, &mut self.was_pulled_out);
        self.open.retain(|pad| {
            // SAFETY: the pad is open.
            if unsafe { SDL_GamepadConnected(pad.pad) } {
                return true;
            }
            if *in_hand == Some(pad.id) {
                (*in_hand, *was_pulled_out) = (None, true);
            }
            // SAFETY: nobody else has it, and it leaves the list here.
            unsafe { SDL_CloseGamepad(pad.pad) };
            false
        });
    }

    fn open_new_ones(&mut self) {
        for id in connected() {
            if self.open.iter().any(|pad| pad.id == id) {
                continue;
            }
            // SAFETY: a plain call into SDL; the result is checked.
            let pad = unsafe { SDL_OpenGamepad(id) };
            if !pad.is_null() {
                // How it lies there is nothing anybody has done with it.
                let number = (1..=u8::MAX).find(|&number| self.open.iter().all(|pad| pad.number != number)).unwrap_or(u8::MAX);
                self.open.push(Opened { pad, id, number, now: state(pad), pressed: 0 });
            }
        }
    }
}

impl Drop for Pads {
    fn drop(&mut self) {
        for pad in &self.open {
            // SAFETY: the pad is open, and SDL still runs because the window lives longer.
            unsafe {
                SDL_RumbleGamepad(pad.pad, 0, 0, 0);
                SDL_CloseGamepad(pad.pad);
            }
        }
        // SAFETY: belongs to the call in `open`.
        unsafe { SDL_QuitSubSystem(SDL_INIT_GAMEPAD) };
    }
}

fn kind_of(kind: SDL_GamepadType, vendor: u16, product: u16) -> Pad {
    const VALVE: u16 = 0x28de;
    /// The first pad of Valve, with and without a cable.
    const WITH_COLOURS: std::ops::RangeInclusive<u16> = 0x1100..=0x11ff;
    match kind {
        SDL_GAMEPAD_TYPE_XBOX360 => Pad::Xbox360,
        SDL_GAMEPAD_TYPE_XBOXONE => Pad::XboxOne,
        SDL_GAMEPAD_TYPE_PS3 => Pad::PlayStation,
        SDL_GAMEPAD_TYPE_PS4 => Pad::PlayStation4,
        SDL_GAMEPAD_TYPE_PS5 => Pad::PlayStation5,
        SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_PRO | SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_PAIR => Pad::Switch,
        SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_LEFT => Pad::SwitchLeft,
        SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_RIGHT => Pad::SwitchRight,
        SDL_GAMEPAD_TYPE_GAMECUBE => Pad::GameCube,
        SDL_GAMEPAD_TYPE_STEAM if vendor == VALVE && WITH_COLOURS.contains(&product) => Pad::Steam,
        SDL_GAMEPAD_TYPE_STEAM => Pad::SteamDeck,
        _ => Pad::Other,
    }
}

fn connected() -> Vec<SDL_JoystickID> {
    let mut count = 0;
    // SAFETY: SDL gives a list of so many, or null. It is copied and given back.
    unsafe {
        let list = SDL_GetGamepads(&mut count);
        if list.is_null() {
            return Vec::new();
        }
        let ids = std::slice::from_raw_parts(list, count.max(0) as usize).to_vec();
        SDL_free(list.cast());
        ids
    }
}

fn state(pad: *mut SDL_Gamepad) -> PadState {
    const BUTTONS: c_int = 15;
    const HALF: i16 = 0x4000;
    // SAFETY: the pad is open.
    let axis = |axis| unsafe { SDL_GetGamepadAxis(pad, axis) };
    // SAFETY: as above.
    let is_down = |button: c_int| unsafe { SDL_GetGamepadButton(pad, SDL_GamepadButton(button)) };
    let mut buttons = (0..BUTTONS).filter(|&button| is_down(button)).fold(0u32, |all, button| all | 1u32 << button);
    for (trigger, bit) in [(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, button::LEFT_TRIGGER), (SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, button::RIGHT_TRIGGER)] {
        if axis(trigger) >= HALF {
            buttons |= bit;
        }
    }
    let sticks = [SDL_GAMEPAD_AXIS_LEFTX, SDL_GAMEPAD_AXIS_LEFTY, SDL_GAMEPAD_AXIS_RIGHTX, SDL_GAMEPAD_AXIS_RIGHTY].map(axis);
    PadState { buttons, sticks }
}

/// Whether somebody has it in the hands: a button went down, or a stick was moved far out. Sticks tremble a little by themselves.
fn was_touched(before: PadState, now: PadState) -> bool {
    const FAR: i32 = 0x4000;
    let is_far = |state: PadState| state.sticks.iter().any(|&way| i32::from(way).abs() > FAR);
    now.buttons & !before.buttons != 0 || is_far(now) && !is_far(before)
}

/// Whether Enter belongs to the window: from the moment it goes down together with Alt until it is let go.
fn is_for_window(keyboard: &Held, was: bool) -> bool {
    const ENTER: u16 = 40;
    const ALT: [u16; 2] = [226, 230];
    keyboard.holds(ENTER) && (was || ALT.iter().any(|&key| keyboard.holds(key)))
}

fn keyboard() -> Held {
    let mut count = 0;
    // SAFETY: SDL gives a list of so many keys that is good as long as it runs, and changes it only when events are asked for.
    let keys: &[bool] = unsafe {
        let list = SDL_GetKeyboardState(&mut count);
        if list.is_null() { &[] } else { std::slice::from_raw_parts(list, count.max(0) as usize) }
    };
    let mut held = Held::default();
    for (key, _) in keys.iter().enumerate().take(Held::KEYS).filter(|(_, &is_down)| is_down) {
        held.press(key as u16);
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_with_alt_is_for_the_window_until_it_is_let_go() {
        let held = |keys: &[u16]| {
            let mut held = Held::default();
            keys.iter().for_each(|&key| held.press(key));
            held
        };
        let mut was = false;
        let steps = [&[40][..], &[226], &[226, 40], &[40], &[], &[40]].map(|keys| {
            was = is_for_window(&held(keys), was);
            was
        });
        assert_eq!(steps, [false, false, true, true, false, false]);
    }

    #[test]
    fn kinds() {
        assert_eq!(kind_of(SDL_GAMEPAD_TYPE_STEAM, 0x28de, 0x1142), Pad::Steam);
        assert_eq!(kind_of(SDL_GAMEPAD_TYPE_STEAM, 0x28de, 0x1304), Pad::SteamDeck);
        assert_eq!([SDL_GAMEPAD_TYPE_UNKNOWN, SDL_GAMEPAD_TYPE_STANDARD].map(|kind| kind_of(kind, 1, 2)), [Pad::Other; 2]);
    }

    #[test]
    fn touching() {
        let state = |buttons, side| PadState { buttons, sticks: [side, 0, 0, 0] };
        assert!(was_touched(state(0, 0), state(1, 0)) && was_touched(state(1, 0), state(1, -0x7000)));
        assert!(!was_touched(state(1, 0x7000), state(0, 0x7100)) && !was_touched(state(0, 0), state(0, 0x500)));
    }

    /// Pads that exist only inside this program: two at once, sticks, triggers, buttons, and one is pulled out. Real pads are left alone.
    #[test]
    fn two_pads_and_one_is_pulled_out() {
        // SAFETY: SDL is used by this test alone, on this thread, and given back at its end; the descriptions live through the calls.
        unsafe {
            for (hint, value) in [(c"SDL_JOYSTICK_HIDAPI", c"0"), (c"SDL_JOYSTICK_LINUX_CLASSIC", c"0"), (c"SDL_GAMECONTROLLER_IGNORE_DEVICES_EXCEPT", c"0x0000/0x0000"), (c"SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", c"1")] {
                assert!(SDL_SetHint(hint.as_ptr(), value.as_ptr()));
            }
            let mut pads = Pads::open().unwrap();
            let plug_in = || {
                let desc = SDL_VirtualJoystickDesc { r#type: SDL_JOYSTICK_TYPE_GAMEPAD.0 as u16, naxes: 6, nbuttons: 15, button_mask: 0x7fff, axis_mask: 0x3f, ..Default::default() };
                let id = SDL_AttachVirtualJoystick(&desc);
                assert_ne!(id.0, 0);
                let stick = SDL_OpenJoystick(id);
                // Triggers rest at one end of their way.
                for trigger in [SDL_GAMEPAD_AXIS_LEFT_TRIGGER, SDL_GAMEPAD_AXIS_RIGHT_TRIGGER] {
                    assert!(SDL_SetJoystickVirtualAxis(stick, trigger.0, i16::MIN));
                }
                (id, stick)
            };
            let (first, second) = (plug_in(), plug_in());
            pads.poll();
            let mut now = |change: &dyn Fn()| {
                change();
                pads.poll();
                pads.take(true)
            };
            let axis = |pad: *mut SDL_Joystick, axis: SDL_GamepadAxis, way: i16| assert!(SDL_SetJoystickVirtualAxis(pad, axis.0, way));
            assert_eq!(now(&|| {}).pad, None, "nobody has touched one");
            let devices = now(&|| axis(first.1, SDL_GAMEPAD_AXIS_LEFTY, i16::MIN));
            assert_eq!(devices.pad.unwrap().sticks, [0, i16::MIN, 0, 0]);
            // The second stick and a trigger of the other one: that one counts from now on, and the first one's stick, still held, does not.
            let devices = now(&|| { axis(second.1, SDL_GAMEPAD_AXIS_RIGHTX, i16::MAX); axis(second.1, SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, i16::MAX) });
            assert_eq!(devices.pad, Some(PadState { buttons: button::RIGHT_TRIGGER, sticks: [0, 0, i16::MAX, 0] }));
            let devices = now(&|| { axis(second.1, SDL_GAMEPAD_AXIS_RIGHTX, 0); axis(second.1, SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, i16::MIN) });
            assert_eq!(devices.pad, Some(PadState::default()), "let go is let go");
            // The one that lies there is pulled out: nothing happens.
            let devices = now(&|| { SDL_CloseJoystick(first.1); assert!(SDL_DetachVirtualJoystick(first.0)) });
            assert_eq!((devices.pad, devices.was_pulled_out), (Some(PadState::default()), false));
            // The one in the hands, with its stick held: nothing stays held, and it is told once.
            now(&|| axis(second.1, SDL_GAMEPAD_AXIS_LEFTX, i16::MAX));
            let devices = now(&|| { SDL_CloseJoystick(second.1); assert!(SDL_DetachVirtualJoystick(second.0)) });
            assert_eq!((devices.pad, devices.was_pulled_out), (None, true));
            assert_eq!(now(&|| {}), Devices::default());
        }
    }
}
