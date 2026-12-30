//! The page of the keys: twelve things the player can do, six of them seen at a time, each with its key and its button.

use hogs_formats::Files;

use crate::hud::text::Texts;
use crate::pages::entrance::{PageKind, Part};
use crate::pages::menu_text::{on_screen, Font};
use crate::pages::{Brush, Drawing};

use super::{click, corner, direction, leaves, wider, with_number, words, Piece, Sheet, TextBox, Wanted, ACCEPT};

/// Numbers of the pictures among those of the menus: background, and the board unfolding.
const PICTURES: [usize; 8] = [0, 224, 225, 226, 227, 228, 230, 229];
const BOARD: u16 = 1;

/// How many keys the game knows, and how many of them the page shows.
pub const ACTIONS: usize = 16;
const ROWS: usize = 12;
const SHOWN: usize = 6;

/// Which of the game's keys, in the order of their bits, stands in which row.
const IN_ROW: [usize; ROWS] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 14];
/// The rows with the four directions have no button.
const DIRECTIONS: usize = 4;

/// What stands for one of the game's keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Assigned {
    /// A place on the keyboard, by its number in SDL.
    pub key: u16,
    /// Counted from 1 as Windows does it, 0 for none.
    pub button: u8,
}

pub type Assignment = [Assigned; ACTIONS];

pub struct ControlsPage {
    pub sheet: Sheet,
    assignment: Assignment,
    line: usize,
    /// The row that is the first to be seen.
    first: usize,
    is_waiting: bool,
}

impl ControlsPage {
    pub fn load(files: &dyn Files, assignment: Assignment) -> Result<ControlsPage, String> {
        Ok(ControlsPage::with(Sheet::load(files, &PICTURES, PageKind::Controls)?, assignment))
    }

    fn with(sheet: Sheet, assignment: Assignment) -> ControlsPage {
        ControlsPage { sheet, assignment, line: 0, first: 0, is_waiting: false }
    }

    /// The next key or button that goes down is for [`ControlsPage::take_key`] or [`ControlsPage::take_button`] alone.
    pub fn point_at(&mut self, number: usize) {
        if !self.is_waiting && self.line != number {
            self.line = number;
            self.sheet.hear(click::KEYS_MOVE);
        }
    }

    pub fn is_waiting(&self) -> bool {
        self.is_waiting
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        if self.is_waiting {
            return None;
        }
        let [aside, down] = direction(pressed);
        if aside != 0 || down != 0 {
            self.sheet.hear(click::KEYS_MOVE);
        }
        if down != 0 {
            self.sheet.hear(click::KEYS_SCROLL);
            self.line = (self.line as i32 + down).clamp(0, ROWS as i32 - 1) as usize;
            self.first = self.first.min(self.line).max((self.line + 1).saturating_sub(SHOWN));
        }
        self.is_waiting = pressed & ACCEPT != 0;
        leaves(pressed)
    }

    /// Whoever had the key before gets the one this row had.
    pub fn take_key(&mut self, key: u16) -> Option<Wanted> {
        /// Two keys that no row shows are passed over: they may have the same key as another one.
        const PASSED_OVER: std::ops::RangeInclusive<usize> = 12..=13;
        if !std::mem::take(&mut self.is_waiting) {
            return None;
        }
        let action = IN_ROW[self.line];
        let before = std::mem::replace(&mut self.assignment[action].key, key);
        let others = self.assignment.iter_mut().enumerate().filter(|(i, _)| *i != action && !PASSED_OVER.contains(i));
        if let Some((_, other)) = others.into_iter().find(|(_, other)| other.key == key) {
            other.key = before;
        }
        Some(Wanted::Assign(self.assignment))
    }

    /// The directions take no button, and go on waiting.
    pub fn take_button(&mut self, button: u8) -> Option<Wanted> {
        if !self.is_waiting || self.line < DIRECTIONS {
            return None;
        }
        self.is_waiting = false;
        let action = IN_ROW[self.line];
        let before = std::mem::replace(&mut self.assignment[action].button, button);
        for (i, other) in self.assignment.iter_mut().enumerate() {
            if i != action && other.button == button {
                other.button = before;
            }
        }
        Some(Wanted::Assign(self.assignment))
    }

    pub fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        self.sheet.go_on(milliseconds);
        self.sheet.page(window, |brush| {
            self.sheet.move_to(brush, Part::Board);
            if self.sheet.has_words() {
                self.write_rows(brush, texts);
            }
            brush.put(BOARD + self.sheet.entrance.picture(Part::Board).min(6) as u16, [156.0, 25.0]);
        })
    }

    /// The name of the chosen row blinks; its key does so while it waits for another one.
    fn write_rows(&self, brush: &mut Brush, texts: &Texts) {
        const TITLE: i32 = 0x91;
        const TITLE_BOX: TextBox = wider([370, 94, 400]);
        const FIRST: i32 = 0x15d;
        const PLACES: [i32; SHOWN] = [250, 335, 420, 505, 590, 675];
        const BLINKS: [(u16, u32); 2] = [(0, 11), (1, 10)];
        self.sheet.write(brush, Font::Small, words(texts, TITLE), TITLE_BOX, [0; 2]);
        for (row, y) in (self.first..ROWS).zip(PLACES) {
            self.sheet.spot(brush, row, [250, y, 600], [0; 2], 48.0);
            let is_hidden = row == self.line && self.sheet.is_out(&BLINKS);
            if !is_hidden {
                self.sheet.write(brush, Font::Small, words(texts, FIRST + row as i32), wider([280, y, 270]), [0; 2]);
            }
            if !(self.is_waiting && is_hidden) {
                self.write_assigned(brush, texts, row, y);
            }
        }
    }

    fn write_assigned(&self, brush: &mut Brush, texts: &Texts, row: usize, y: i32) {
        const BUTTON: i32 = 0x1cb;
        /// Two lines begin higher than one.
        const HIGHER: i32 = 15;
        let Assigned { key, button } = self.assignment[IN_ROW[row]];
        let key = words(texts, text_of_key(key));
        if row < DIRECTIONS {
            return self.sheet.write(brush, Font::Small, key, wider([530, y, 270]), [0; 2]);
        }
        let place = wider([530, y - HIGHER, 270]);
        self.sheet.write(brush, Font::Small, key, place, [0; 2]);
        let [left, top] = corner([place[0], place[1]], [0; 2]);
        let below = [left, top + self.sheet.fonts.line(Font::Small)];
        let button = [Piece::Letters(with_number(texts, BUTTON, button.into()))];
        self.sheet.fonts.write(brush, Font::Small, &button, below, on_screen([place[2], 0])[0]);
    }
}

/// The keys that have a name in the game's texts, in their order, by their numbers in SDL. A key is called by what stands on an
/// English keyboard.
const NAMED: [u16; 97] = [
    41, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 45, 46, 42, 43, // escape, digits, backspace, tabulator
    20, 26, 8, 21, 23, 28, 24, 12, 18, 19, 47, 48, 40, 224, // Q to P, return, left control
    4, 22, 7, 9, 10, 11, 13, 14, 15, 51, 52, 53, 225, 49, // A to L, left shift
    29, 27, 6, 25, 5, 17, 16, 54, 55, 56, 229, // Z to M, right shift
    85, 44, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 83, 71, // space, capitals, F1 to F10, locks
    95, 96, 97, 86, 92, 93, 94, 87, 89, 90, 91, 98, 99, // number pad
    103, 88, 228, 133, 84, // the rest of it, right control
    74, 82, 75, 80, 79, 77, 81, 78, 73, 76, // arrows and what stands above them
];

fn text_of_key(key: u16) -> i32 {
    const FIRST: i32 = 0x169;
    const UNKNOWN: i32 = 0x1ca;
    NAMED.iter().position(|&named| named == key).map_or(UNKNOWN, |place| FIRST + place as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::stage::keys;

    #[test]
    fn keys_change_their_places() {
        let assignment = std::array::from_fn(|i| Assigned { key: 100 + i as u16, button: i as u8 });
        let mut page = ControlsPage::with(Sheet::for_tests(PICTURES.len(), PageKind::Controls), assignment);
        assert_eq!(page.take_key(105), None, "nobody asked for it");
        page.press(keys::MENU);
        assert!(page.is_waiting() && page.take_button(3).is_none() && page.press(keys::PUT_AWAY).is_none());
        let Some(Wanted::Assign(changed)) = page.take_key(105) else { panic!("not taken") };
        assert_eq!((changed[0].key, changed[5].key, page.is_waiting()), (105, 100, false));
        page.press(keys::MENU);
        page.take_key(112);
        assert_eq!((page.assignment[0].key, page.assignment[12].key), (112, 112), "one of those no row shows");
    }
}
