//! The box for the sound, below the panel of the options: mode, two volumes, speech.

use crate::hud::text::Texts;
use crate::pages::menu_text::{on_screen, Font};
use crate::pages::Brush;

use hogs_sim::stage::keys;

use super::panel::picture;
use super::{around, click, direction, leaves, passes, words, Pointer, Sheet, ACCEPT, GLOW};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Mono,
    Stereo,
    Surround,
}

const MODES: [Mode; 3] = [Mode::Mono, Mode::Stereo, Mode::Surround];

/// What the player has set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    /// Of everything, and of the effects alone: in tenths.
    pub volumes: [u8; 2],
    pub has_speech: bool,
}

const LOUDEST: u8 = 10;

impl Default for Settings {
    fn default() -> Self {
        Settings { mode: Mode::Stereo, volumes: [8; 2], has_speech: true }
    }
}

impl Settings {
    /// The volumes as the battle takes them.
    pub fn percent(&self) -> [i16; 2] {
        self.volumes.map(|tenths| i16::from(tenths.min(LOUDEST)) * 10)
    }
}

const MODE: usize = 0;
const VOLUMES: [usize; 2] = [1, 2];
const SPEECH: usize = 3;
const LINES: usize = 4;

pub(super) struct SoundBox {
    pub settings: Settings,
    line: usize,
    /// When the cursor came to its line.
    moved: u32,
    knobs: [Pointer; 2],
    /// Which of the sounds is heard next.
    trial: usize,
    /// It goes, and takes no keys any more.
    pub is_closed: bool,
}

impl SoundBox {
    pub fn new(settings: Settings) -> SoundBox {
        SoundBox { settings, line: 0, moved: 0, knobs: settings.volumes.map(|volume| Pointer::at(volume.into())), trial: 0, is_closed: false }
    }

    /// `false`: the box is closed.
    pub fn press(&mut self, pressed: u32, sheet: &mut Sheet) -> bool {
        let [aside, down] = direction(pressed);
        if down != 0 {
            self.line = around(self.line, down, LINES);
            self.moved = sheet.now;
        }
        if aside != 0 {
            self.change(aside, sheet);
        }
        if pressed & ACCEPT != 0 && self.line == MODE {
            sheet.hear(click::TURNS);
            self.change(1, sheet);
            sheet.hear(click::ACCEPTED);
        }
        let stays = leaves(pressed).is_none();
        if !stays {
            sheet.hear(click::SOUND_BOX);
        }
        stays
    }

    fn change(&mut self, by: i32, sheet: &mut Sheet) {
        match self.line {
            MODE => {
                self.settings.mode = MODES[around(self.settings.mode as usize, by, MODES.len())];
                sheet.hear(click::TURNS);
            }
            SPEECH => {
                let wanted = by > 0;
                if wanted == self.settings.has_speech {
                    sheet.hear(click::REFUSED);
                } else if wanted {
                    sheet.hear(click::SPEECH);
                }
                self.settings.has_speech = wanted;
            }
            line => self.change_volume(line - VOLUMES[0], by, sheet),
        }
    }

    fn change_volume(&mut self, which: usize, by: i32, sheet: &mut Sheet) {
        let volume = &mut self.settings.volumes[which];
        let wanted = i32::from(*volume) + by;
        if !(0..=i32::from(LOUDEST)).contains(&wanted) {
            sheet.hear(click::REFUSED);
            return;
        }
        *volume = wanted as u8;
        self.knobs[which].turn(wanted, sheet.now);
        // The other one is heard by the music.
        if which == 1 {
            self.trial = (self.trial + 1) % click::EFFECTS.len();
            sheet.hear(click::EFFECTS[self.trial]);
        }
    }

    /// `board` and `lines`: how far the board, and what stands on it, are from their places.
    pub fn draw(&self, brush: &mut Brush, sheet: &Sheet, texts: &Texts, [board, lines]: [[f32; 2]; 2]) {
        brush.moved(lines);
        for (i, &volume) in VOLUMES.iter().enumerate() {
            let shines = sheet.light_since(&GLOW, self.line == volume, self.moved);
            brush.put(picture::KNOB + shines, [self.knob_at(i, sheet.now), (320 + 31 * i) as f32]);
        }
        for line in 0..LINES {
            self.write_line(brush, sheet, texts, line);
        }
        brush.moved(board);
        brush.put(picture::SOUND_BOX, [100.0, 240.0]);
    }

    /// Knobs go so far for each step of a volume.
    fn knob_at(&self, volume: usize, now: u32) -> f32 {
        (230 + self.knobs[volume].now(now) * 25 / 2) as f32
    }

    pub fn point_at(&mut self, line: usize, now: u32) {
        if self.line != line && line < LINES {
            (self.line, self.moved) = (line, now);
        }
    }

    /// The key that does what a press of the mouse means: towards the side of the knob where it was, or the next mode.
    pub fn key_at(&self, line: usize, x: f32, now: u32) -> u32 {
        const KNOB: f32 = 22.0;
        match VOLUMES.iter().position(|&volume| volume == line) {
            Some(volume) if x < self.knob_at(volume, now) + KNOB / 2.0 => keys::LEFT,
            Some(_) => keys::RIGHT,
            None if line == SPEECH && self.settings.has_speech => keys::LEFT,
            None => keys::RIGHT,
        }
    }

    fn write_line(&self, brush: &mut Brush, sheet: &Sheet, texts: &Texts, line: usize) {
        const FIRST: i32 = 0x4b;
        const OFF: i32 = 0x132;
        const MODES: i32 = 0x14e;
        const BETWEEN: &[u8] = b"       ";
        let [x, y] = on_screen([334, [542, 587, 637, 687][line]]);
        let value = match line {
            MODE => MODES + self.settings.mode as i32,
            SPEECH => OFF + i32::from(self.settings.has_speech),
            _ => 0,
        };
        let name = [words(texts, FIRST + line as i32), BETWEEN.to_vec()].concat();
        sheet.spot(brush, line, [150, [542, 587, 637, 687][line], 720], [0; 2], 30.0);
        let x = sheet.write_from(brush, Font::Bright, name, [x, y]);
        if value != 0 {
            let font = if line == self.line && is_dark(sheet.now) { Font::Dark } else { Font::Bright };
            sheet.write_from(brush, font, words(texts, value), [x, y]);
        }
    }
}

/// The original counts on with each of the four lines it writes.
fn is_dark(now: u32) -> bool {
    const ROUND: u32 = 101;
    const DARK: u32 = 31;
    passes(now) * LINES as u32 % ROUND < DARK
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::stage::keys;

    #[test]
    fn both_ends_are_refused() {
        let mut sheet = Sheet::for_tests(0, crate::pages::entrance::PageKind::Main);
        let mut sound = SoundBox::new(Settings { volumes: [9, 1], ..Settings::default() });
        for pressed in [keys::ACTION, keys::BACK, keys::RIGHT, keys::RIGHT, keys::BACK, keys::LEFT, keys::LEFT, keys::BACK, keys::RIGHT] {
            assert!(sound.press(pressed, &mut sheet));
        }
        assert_eq!((sound.settings.mode, sound.settings.percent()), (Mode::Surround, [100, 0]));
        assert_eq!(sheet.clicks[3..], [click::REFUSED, click::EFFECTS[1], click::REFUSED, click::REFUSED]);
        assert!(!sound.press(keys::PUT_AWAY, &mut sheet));
    }
}
