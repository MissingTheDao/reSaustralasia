//! What the original has no page for: how the game looks, sounds and behaves. It stands on the board of the levels: topics at the left, their
//! rows with what is chosen at the right. What the rows are is told from outside.

use hogs_formats::Files;

use crate::hud::text::{Letters, Texts};
use crate::pages::entrance::{PageKind, Part};
use crate::pages::menu_text::{on_screen, Font};
use crate::pages::Drawing;

use super::levels::{self, font_of, LEVELS, LINES, STEPS};
use super::{around, click, direction, wider, Piece, Pointer, Sheet, TextBox, Wanted, ACCEPT, BACK, ESCAPE};

/// Something that can be chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: Letters,
    pub values: Vec<Letters>,
    pub chosen: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topic {
    pub name: Letters,
    pub rows: Vec<Row>,
}

pub struct SettingsPage {
    pub sheet: Sheet,
    title: Letters,
    /// The last one stands by itself.
    topics: Vec<Topic>,
    line: usize,
    row: usize,
    is_right: bool,
    mark: Pointer,
}

/// Where names begin and values end, on the menus' screen.
const ROOM: [i32; 2] = [552, 828];

impl SettingsPage {
    pub const TOPICS: usize = LINES;
    pub const ROWS: usize = LEVELS;

    pub fn load(files: &dyn Files, title: Letters, topics: Vec<Topic>) -> Result<SettingsPage, String> {
        Ok(SettingsPage::with(Sheet::load(files, &levels::PICTURES, PageKind::Levels)?, title, topics))
    }

    fn with(sheet: Sheet, title: Letters, topics: Vec<Topic>) -> SettingsPage {
        SettingsPage { sheet, title, topics, line: 0, row: 0, is_right: false, mark: Pointer::default() }
    }

    /// What is chosen now, after a change: one choice can change others.
    pub fn set(&mut self, topics: Vec<Topic>) {
        self.topics = topics;
    }

    fn rows(&self) -> &[Row] {
        &self.topics[self.line].rows
    }

    /// [`Wanted::Set`] as soon as something is changed.
    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        let [aside, down] = direction(pressed);
        if down != 0 {
            if self.is_right {
                self.row = around(self.row, down, self.rows().len());
            } else {
                (self.line, self.row) = (around(self.line, down, self.topics.len()), 0);
            }
            self.point();
            self.sheet.hear(click::LEVEL_MOVES);
            return None;
        }
        match () {
            _ if pressed & ACCEPT != 0 && !self.is_right => {
                self.is_right = true;
                self.point();
                self.sheet.hear(click::ACCEPTED);
                None
            }
            _ if aside > 0 && !self.is_right => self.press(ACCEPT),
            _ if pressed & ACCEPT != 0 => self.change(1),
            _ if aside != 0 && self.is_right => self.change(aside),
            _ if pressed & (ESCAPE | BACK) != 0 && self.is_right => {
                self.is_right = false;
                self.point();
                None
            }
            _ if pressed & (ESCAPE | BACK) != 0 => Some(Wanted::Back),
            _ => None,
        }
    }

    /// A mouse is there, see the page of the levels.
    pub fn point_at(&mut self, number: usize) {
        match number.checked_sub(levels::RIGHT) {
            None if !self.is_right && self.line != number && number < self.topics.len() => (self.line, self.row) = (number, 0),
            Some(row) if row < self.rows().len() && (self.row != row || !self.is_right) => (self.row, self.is_right) = (row, true),
            _ => return,
        }
        self.point();
        self.sheet.hear(click::LEVEL_MOVES);
    }

    pub fn click(&mut self, number: Option<usize>) -> Option<Wanted> {
        let number = number?;
        if number < levels::RIGHT {
            self.is_right = false;
            self.point_at(number);
        }
        self.press(ACCEPT)
    }

    fn change(&mut self, by: i32) -> Option<Wanted> {
        let row = self.rows().get(self.row)?;
        let value = around(row.chosen, by, row.values.len());
        self.sheet.hear(click::TURNS);
        Some(Wanted::Set { topic: self.line, row: self.row, value })
    }

    fn point(&mut self) {
        self.sheet.moved = self.sheet.now;
        self.mark.turn(STEPS * self.row as i32, self.sheet.now);
    }

    pub fn draw(&mut self, _: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        let is_new = self.sheet.passes.is_none();
        self.sheet.go_on(milliseconds);
        if is_new {
            self.mark = Pointer::at(0);
            self.point();
        }
        self.sheet.page(window, |brush| {
            // As on the page of the levels.
            self.sheet.move_to(brush, Part::Lines);
            levels::draw_mark(brush, &self.sheet, self.mark.now(self.sheet.now), self.is_right);
            if self.sheet.has_words() {
                for (line, (topic, y)) in self.topics.iter().zip(levels::LEFT_ROWS).enumerate() {
                    self.sheet.write(brush, font_of(!self.is_right, line == self.line), topic.name.clone(), wider([196, y, 180]), [0; 2]);
                }
                self.sheet.move_behind(brush, Part::Lines);
                for (number, (row, y)) in self.rows().iter().zip(levels::RIGHT_ROWS).enumerate() {
                    let font = if self.is_right && number == self.row { Font::Bright } else { Font::Small };
                    let [[left, y], [right, _]] = ROOM.map(|x| on_screen([x, y]));
                    self.sheet.write_from(brush, font, row.name.clone(), [left, y]);
                    let value = row.values[row.chosen].clone();
                    let width = self.sheet.fonts.width(font, &[Piece::Letters(value.clone())]);
                    self.sheet.write_from(brush, font, value, [right - width, y]);
                }
                self.sheet.move_to(brush, Part::Board);
                levels::give_spots(brush, &self.sheet, self.topics.len(), self.rows().len());
            }
            self.sheet.move_to(brush, Part::Board);
            levels::draw_board(brush, &self.sheet, self.line, self.is_right);
            self.sheet.move_to(brush, Part::Title);
            const TITLE: TextBox = wider([201, 65, 600]);
            self.sheet.write(brush, Font::Small, self.title.clone(), TITLE, [0; 2]);
            levels::draw_title(brush);
        })
    }

    /// The first row whose name and longest value do not fit beside each other, for tests.
    pub fn too_wide(&self) -> Option<Letters> {
        const BETWEEN: i32 = 6;
        let width = |letters: &Letters| self.sheet.fonts.width(Font::Bright, &[Piece::Letters(letters.clone())]);
        let room = on_screen([ROOM[1], 0])[0] - on_screen([ROOM[0], 0])[0];
        let rows = self.topics.iter().flat_map(|topic| &topic.rows);
        rows.into_iter().find(|row| width(&row.name) + row.values.iter().map(width).max().unwrap_or(0) + BETWEEN > room).map(|row| row.name.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::stage::keys;

    #[test]
    fn rows_are_changed_and_the_way_leads_back() {
        let row = |values: usize| Row { name: vec![1], values: vec![vec![2]; values], chosen: 0 };
        let topics = vec![Topic { name: vec![3], rows: vec![row(2), row(3)] }, Topic { name: vec![4], rows: vec![row(2)] }];
        let mut page = SettingsPage::with(Sheet::for_tests(levels::PICTURES.len(), PageKind::Levels), vec![5], topics.clone());
        assert_eq!([keys::LEFT, keys::RIGHT, keys::BACK].map(|key| page.press(key)), [None, None, None]);
        assert_eq!(page.press(keys::LEFT), Some(Wanted::Set { topic: 0, row: 1, value: 2 }));
        let mut changed = topics;
        changed[0].rows[1].chosen = 2;
        page.set(changed);
        assert_eq!(page.press(keys::ACTION), Some(Wanted::Set { topic: 0, row: 1, value: 0 }), "it goes round");
        assert_eq!([keys::PUT_AWAY, keys::BACK].map(|key| page.press(key)), [None, None]);
        assert_eq!((page.line, page.row, page.press(keys::PUT_AWAY)), (1, 0, Some(Wanted::Back)));
    }
}
