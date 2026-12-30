//! Who has made the game: names and what they did, two columns that run up over the bare background, again and again.

use hogs_formats::Files;

use crate::hud::text::Texts;
use crate::pages::entrance::{PageKind, Part};
use crate::pages::menu_text::{on_screen, Font};
use crate::pages::Drawing;

use super::{leaves, words, Sheet, Wanted};

/// Only the background.
const PICTURES: [usize; 1] = [0];

pub struct CreditsPage {
    pub sheet: Sheet,
    /// When they began to run.
    since: Option<u32>,
}

/// On the menus' screen of 1024 x 820: from one line to the next, and where the first one begins.
const APART: i32 = 80;
const BELOW: i32 = 1000;
/// Then they begin anew.
const ABOVE: i32 = -9440;

/// How far down the first line stands.
fn height(milliseconds: u32) -> f32 {
    const EACH: f32 = 10.0;
    BELOW as f32 - (milliseconds as f32 / EACH) % (BELOW - ABOVE) as f32
}

impl CreditsPage {
    pub fn load(files: &dyn Files) -> Result<CreditsPage, String> {
        // It has no boards: its words only fade.
        Ok(CreditsPage { sheet: Sheet::load(files, &PICTURES, PageKind::Calling)?, since: None })
    }

    pub fn point_at(&mut self, _: usize) {}

    /// Anywhere.
    pub fn click(&mut self, _: Option<usize>) -> Option<Wanted> {
        Some(Wanted::Back)
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        leaves(pressed)
    }

    pub fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        const LINES: i32 = 108;
        const FIRST: i32 = 0x1f7;
        const COLUMNS: [i32; 2] = [100, 500];
        const SEEN: std::ops::RangeInclusive<f32> = -50.0..=900.0;
        self.sheet.go_on(milliseconds);
        let top = height(milliseconds - *self.since.get_or_insert(milliseconds));
        self.sheet.page(window, |brush| {
            if !self.sheet.move_to(brush, Part::Words) {
                return;
            }
            // By parts of a pixel, so that they run smoothly.
            brush.moved([0.0, top * 480.0 / 820.0]);
            for line in (0..LINES).filter(|line| SEEN.contains(&(top + (line * APART) as f32))) {
                for (column, x) in (0..).zip(COLUMNS) {
                    self.sheet.write_from(brush, Font::Bright, words(texts, FIRST + 2 * line + column), on_screen([x, line * APART]));
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_begin_anew_when_all_are_gone() {
        assert_eq!([0, 10, 104_390, 104_400].map(height), [1000.0, 999.0, -9439.0, 1000.0]);
    }
}
