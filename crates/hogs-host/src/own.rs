//! What the player has set in the menus of the game itself: volumes, speech, keys and buttons. It lies in a small file beside the
//! saved squads.

use std::path::Path;

use hogs_render::pages::menu::controls::{Assigned, Assignment, ACTIONS};
use hogs_render::pages::menu::sound::{Mode, Settings};

use crate::pad::{button, Bindings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Own {
    pub sound: Settings,
    pub assignment: Assignment,
}

/// Buttons in the order in which Windows counts them, from 1 on.
const BUTTONS: [u32; 10] = [
    button::SOUTH, button::EAST, button::WEST, button::NORTH, button::LEFT_SHOULDER, button::RIGHT_SHOULDER, button::BACK, button::START,
    button::LEFT_STICK, button::RIGHT_STICK,
];

const MODES: [(Mode, &str); 3] = [(Mode::Mono, "mono"), (Mode::Stereo, "stereo"), (Mode::Surround, "surround")];

/// The number of the lowest button of these, 0 for none.
pub fn number_of(buttons: u32) -> u8 {
    BUTTONS.iter().position(|&bit| buttons & bit != 0).map_or(0, |place| place as u8 + 1)
}

impl Default for Own {
    fn default() -> Self {
        let Bindings { keys, buttons, .. } = Bindings::CONSOLE;
        Own { sound: Settings::default(), assignment: std::array::from_fn(|i| Assigned { key: keys[i], button: number_of(buttons[i]) }) }
    }
}

impl Own {
    /// Buttons that were not changed stay as they are, also those which Windows has no number for.
    pub fn bindings(&self) -> Bindings {
        let usual = Own::default().assignment;
        let mut bindings = Bindings::CONSOLE;
        for i in 0..ACTIONS {
            let Assigned { key, button } = self.assignment[i];
            bindings.keys[i] = key;
            if button != usual[i].button {
                bindings.buttons[i] = usize::from(button).checked_sub(1).and_then(|place| BUTTONS.get(place)).copied().unwrap_or(0);
            }
        }
        bindings
    }

    /// Whatever cannot be read stays as it is at first.
    pub fn read(text: &str) -> Own {
        let mut own = Own::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')).map(|(name, value)| (name.trim(), value.trim())) {
            let number = || value.parse::<u8>().ok().filter(|&number| number <= 10);
            match name {
                "sound" => own.sound.mode = MODES.iter().find(|(_, name)| *name == value).map_or(own.sound.mode, |&(mode, _)| mode),
                "volume" => own.sound.volumes[0] = number().unwrap_or(own.sound.volumes[0]),
                "effects" => own.sound.volumes[1] = number().unwrap_or(own.sound.volumes[1]),
                "speech" => own.sound.has_speech = value != "off",
                _ => {
                    let action = name.strip_prefix("key").and_then(|i| i.parse::<usize>().ok()).filter(|&i| i < ACTIONS);
                    let assigned = value.split_once(' ').and_then(|(key, button)| Some((key.parse::<u16>().ok()?, button.parse().ok()?)));
                    if let (Some(action), Some((key, button))) = (action, assigned.filter(|&(key, _)| usize::from(key) < crate::pad::Held::KEYS)) {
                        own.assignment[action] = Assigned { key, button };
                    }
                }
            }
        }
        own
    }

    pub fn write(&self) -> String {
        let Settings { mode, volumes: [all, effects], has_speech } = self.sound;
        let mode = MODES.iter().find(|&&(other, _)| other == mode).map_or("", |&(_, name)| name);
        let mut text = format!("sound = {mode}\nvolume = {all}\neffects = {effects}\nspeech = {}\n", if has_speech { "on" } else { "off" });
        for (i, Assigned { key, button }) in self.assignment.iter().enumerate() {
            text += &format!("key{i} = {key} {button}\n");
        }
        text
    }

    pub fn load(file: &Path) -> Own {
        std::fs::read_to_string(file).map(|text| Own::read(&text)).unwrap_or_default()
    }

    pub fn save(&self, file: &Path) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("{}: {e}", file.display());
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        std::fs::write(file, self.write()).map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_back_as_it_was() {
        assert_eq!(Own::default().bindings(), Bindings::CONSOLE);
        let mut own = Own { sound: Settings { mode: Mode::Mono, volumes: [3, 10], has_speech: false }, ..Own::default() };
        own.assignment[6] = Assigned { key: 21, button: 4 };
        assert_eq!(Own::read(&own.write()), own);
        assert_eq!((own.bindings().keys[6], own.bindings().buttons[6]), (21, button::NORTH));
        assert_eq!(Own::read("volume = 77\nkey6 = 9999 1\nkey99 = 1 1\nnonsense"), Own::default());
    }
}
