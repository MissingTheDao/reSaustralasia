//! The board of letters, on which the squad or a pig gets its name. Letters can be typed as well.

use hogs_formats::Files;

use crate::hud::list::Mirror;
use crate::hud::text::{Letters, Texts};
use crate::pages::entrance::{PageKind, Part};
use crate::pages::menu_text::{on_screen, Font};
use crate::pages::{Brush, Drawing};

use super::players::{draw_owner, Owner};
use super::{click, corner, direction, words, Sheet, Wanted, ACCEPT, BACK, ESCAPE, WIDER};

/// Numbers of the pictures among those of the menus.
const PICTURES: [usize; 12] = [0, 122, 123, 124, 125, 126, 127, 128, 121, 206, 207, 90];

mod picture {
    pub const PAD: u16 = 11;
    pub const BOARD: u16 = 1;
    pub const TITLE: u16 = 8;
    /// The arrow that takes a letter away, and the line for a gap.
    pub const KEYS: [u16; 2] = [9, 10];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    Squad,
    Pig,
    /// The word of a level made by lot.
    Code,
    /// Where another PC of the home network is: only digits and dots. The original has no title for that.
    Address,
}

impl Naming {
    /// Number of the title, which is for the original's own pages, and how many letters a name has.
    fn title_and_longest(self) -> (i32, usize) {
        match self {
            Naming::Squad => (0x44, 13),
            Naming::Pig => (0x34, 7),
            Naming::Code => (0x2f, 11),
            Naming::Address => (0x2f, 15),
        }
    }
}

/// The keys to the right of the letters, one below the other.
const DELETE: usize = 0;
const GAP: usize = 1;
const DONE: usize = 2;
const KEYS: i32 = 3;

/// The letters on the board, and the way through them.
struct Field {
    letters: Letters,
    columns: usize,
    rows: usize,
    /// A letter, or behind the last one a key.
    cursor: usize,
}

impl Field {
    fn new(letters: Letters, columns: usize) -> Field {
        let columns = columns.max(1);
        Field { rows: letters.len() / columns + 1, cursor: letters.len() + DONE, letters, columns }
    }

    /// The keys can be reached from the first three rows. Every edge leads to the other side, and what the last row lacks is passed
    /// over.
    fn move_by(&mut self, aside: i32, down: i32) {
        let [count, columns, rows, cursor] = [self.letters.len(), self.columns, self.rows, self.cursor].map(|number| number as i32);
        let was_letter = cursor < count;
        let (column, mut row) = if was_letter { (cursor % columns, cursor / columns) } else { (columns, cursor - count) };
        row += down;
        if !was_letter {
            row = row.rem_euclid(KEYS);
        } else if row < 0 {
            row += rows;
        }
        if was_letter && row * columns + column >= count {
            row = if down < 0 { row - 1 } else { 0 };
        }
        let is_letter = |column: i32| row * columns + column < count;
        let last = count - (rows - 1) * columns - 1;
        // Beside the first rows the keys are one column more.
        let more = i32::from(row < KEYS);
        let next = (column + aside).rem_euclid(columns + more);
        let column = match () {
            _ if !was_letter && aside == 0 => columns,
            _ if is_letter(next) => next,
            _ if was_letter && row < KEYS => columns,
            _ if aside < 0 => last,
            _ => 0,
        };
        self.cursor = if column == columns { row + count } else { row * columns + column } as usize;
    }
}

pub struct BoardPage {
    pub sheet: Sheet,
    /// If everybody has a controller of their own and this is about a person's squad.
    pub owner: Option<Owner>,
    naming: Naming,
    old: Letters,
    /// Nothing before the first key.
    written: Option<Letters>,
    field: Field,
    /// In place of the original's.
    title: Option<Letters>,
}

/// Where the letters begin, and how wide they may stand.
const LETTERS: [i32; 2] = [360, 230];
const LETTERS_ROOM: i32 = 230 + WIDER;
/// The page hangs lower than its places say.
const PAGE: [i32; 2] = [0, 70];

/// A cell is as large as the one letter. As many columns as if all letters were as wide as the other one.
const CELL_LETTER: u8 = b'`';
const WIDE_LETTER: u8 = b'W';
/// What the cursor stands on.
const BLINKS: [(u16, u32); 2] = [(1, 6), (0, 4)];

impl BoardPage {
    pub fn load(files: &dyn Files, naming: Naming, old: Letters, texts: &Texts) -> Result<BoardPage, String> {
        Ok(BoardPage::with(Sheet::load(files, &PICTURES, PageKind::Letters)?, naming, old, texts))
    }

    fn with(sheet: Sheet, naming: Naming, old: Letters, texts: &Texts) -> BoardPage {
        const ALL: i32 = 0;
        const APART: i32 = 3;
        const LEFT_OUT: i32 = 7;
        let [wide, _] = sheet.fonts.letter_size(Font::Small, WIDE_LETTER);
        let columns = on_screen([LETTERS_ROOM, 0])[0] / (wide + APART) - LEFT_OUT;
        let letters = if naming == Naming::Address { b"1234567890".to_vec() } else { words(texts, ALL) };
        let field = Field::new(letters, usize::try_from(columns).unwrap_or(1));
        // There is no old word: one without a letter is refused.
        let written = match naming {
            Naming::Code => Some(Vec::new()),
            // The last one is there again.
            Naming::Address => Some(old.clone()),
            _ => None,
        };
        BoardPage { sheet, owner: None, naming, old, written, field, title: None }
    }

    /// Where another PC is. `last`: where one has gone before.
    pub fn load_address(files: &dyn Files, title: Letters, last: Letters, texts: &Texts) -> Result<BoardPage, String> {
        Ok(BoardPage { title: Some(title), ..BoardPage::load(files, Naming::Address, last, texts)? })
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        let [aside, down] = direction(pressed);
        if aside != 0 || down != 0 {
            self.sheet.hear(click::LETTER_MOVES);
            self.field.move_by(aside, down);
        }
        match () {
            _ if pressed & ACCEPT != 0 => self.accept(),
            _ if pressed & BACK != 0 => self.go_back(),
            _ if pressed & ESCAPE != 0 => {
                self.sheet.hear(click::BOARD_LEAVES);
                Some(if self.naming == Naming::Pig { Wanted::Back } else { Wanted::ToMain })
            }
            _ => None,
        }
    }

    /// A letter from the keyboard: the plain ones and the gap. The cursor stands on the OK afterwards.
    pub fn type_letter(&mut self, letter: char) {
        let count = self.field.letters.len();
        let place = match letter.to_ascii_uppercase() {
            ' ' => Some(count + GAP),
            '.' if self.naming == Naming::Address => Some(count + GAP),
            letter @ '0'..='9' if self.naming == Naming::Address => self.field.letters.iter().position(|&other| char::from(other) == letter),
            letter @ 'A'..='Z' => self.field.letters.iter().position(|&other| char::from(other) == letter),
            _ => None,
        };
        if let Some(place) = place {
            self.field.cursor = place;
            self.accept();
            self.field.cursor = count + DONE;
        }
    }

    /// Takes away what is written, and leaves when nothing is.
    fn go_back(&mut self) -> Option<Wanted> {
        if self.written.as_ref().is_some_and(|written| !written.is_empty()) {
            self.field.cursor = self.field.letters.len() + DELETE;
            return self.accept();
        }
        self.sheet.hear(click::BOARD_LEAVES);
        Some(Wanted::Back)
    }

    fn accept(&mut self) -> Option<Wanted> {
        self.sheet.hear(click::LETTER_TAKEN);
        let cursor = self.field.cursor;
        match cursor.checked_sub(self.field.letters.len()) {
            None => self.add(self.field.letters[cursor]),
            Some(DELETE) => {
                self.written.get_or_insert_default().pop();
            }
            Some(GAP) if self.naming == Naming::Address => self.add(b'.'),
            Some(GAP) => self.add(b' '),
            Some(_) => return self.finish(),
        }
        None
    }

    fn add(&mut self, letter: u8) {
        let longest = self.naming.title_and_longest().1;
        let written = self.written.get_or_insert_default();
        if written.len() < longest {
            written.push(letter);
        }
    }

    /// Everything taken away is no name.
    fn finish(&mut self) -> Option<Wanted> {
        if self.written.as_ref().is_some_and(Vec::is_empty) {
            self.sheet.hear(click::REFUSED);
            return None;
        }
        self.sheet.clicks.extend([click::BOARD_LEAVES, click::ACCEPTED]);
        Some(Wanted::Named(self.written.take()))
    }

    pub fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        const TITLE: [i32; 3] = [208, 36, 600];
        self.sheet.go_on(milliseconds);
        self.sheet.page(window, |brush| {
            self.sheet.move_to(brush, Part::Lines);
            self.sheet.write(brush, Font::Large, self.title.clone().unwrap_or_else(|| words(texts, self.naming.title_and_longest().0)), TITLE, [0; 2]);
            draw_owner(&self.sheet, brush, texts, picture::PAD, self.owner, [700, 152, 200], [570.0, 74.0]);
            self.sheet.move_to(brush, Part::Board);
            if self.sheet.has_words() {
                self.write_name(brush);
                self.write_letters(brush);
                self.write_keys(brush, texts);
            }
            draw_boards(brush, self.sheet.entrance.picture(Part::Board).min(6));
            self.sheet.move_to(brush, Part::Lines);
            draw_title(brush);
        })
    }

    /// The old name blinks. A new one has dots for what may follow.
    fn write_name(&self, brush: &mut Brush) {
        const PLACE: [i32; 3] = [304, 82, 400];
        const OLD_BLINKS: [(u16, u32); 2] = [(0, 21), (1, 20)];
        const DOT: u8 = b'.';
        // In an address they would be read as part of it.
        let dot = if self.naming == Naming::Address { b' ' } else { DOT };
        let name = match &self.written {
            None if self.sheet.is_out(&OLD_BLINKS) => return,
            None => self.old.clone(),
            Some(written) => {
                let dots = self.naming.title_and_longest().1.saturating_sub(written.len());
                [written.clone(), vec![dot; dots]].concat()
            }
        };
        self.sheet.write(brush, Font::Small, name, PLACE, PAGE);
    }

    /// From one letter to the next, how much of that is for the letter, and from one row to the next.
    fn cell(&self) -> [i32; 3] {
        const APART: i32 = 9;
        let [width, height] = self.sheet.fonts.letter_size(Font::Small, CELL_LETTER);
        [width + APART, width, 2 * (height + 1)]
    }

    /// The room of a letter up to those beside it.
    fn around_cell(&self, [left, top]: [i32; 2]) -> [f32; 4] {
        let [column_width, own_width, row_height] = self.cell();
        let [beside, above] = [column_width - own_width, row_height / 2];
        [left - beside / 2, top - above / 2, column_width, row_height].map(|v| v as f32)
    }

    pub fn point_at(&mut self, number: usize) {
        if self.field.cursor != number {
            self.field.cursor = number;
            self.sheet.hear(click::LETTER_MOVES);
        }
    }

    fn write_letters(&self, brush: &mut Brush) {
        let [left, top] = corner(LETTERS, PAGE);
        let [column_width, own_width, row_height] = self.cell();
        for (i, &letter) in self.field.letters.iter().enumerate() {
            let [column, row] = [i % self.field.columns, i / self.field.columns].map(|number| number as i32);
            let own = self.sheet.fonts.letter_size(Font::Small, letter)[0];
            let at = [left + (own_width - own) / 2 + column_width * column, top + row_height * row];
            brush.spot(i, self.around_cell([left + column_width * column, top + row_height * row]));
            if i != self.field.cursor || !self.sheet.is_out(&BLINKS) {
                self.sheet.write_from(brush, Font::Small, vec![letter], at);
            }
        }
    }

    fn write_keys(&self, brush: &mut Brush, texts: &Texts) {
        const OK: i32 = 0x1ce;
        const NEARER: i32 = 12;
        const HIGHER: i32 = 2;
        const PICTURES_BLINK: [(u16, u32); 2] = [(1, 7), (0, 3)];
        let [left, top] = corner(LETTERS, PAGE);
        let [column_width, _, row_height] = self.cell();
        let x = left + column_width * (self.field.columns as i32 + 1) - NEARER;
        let chosen = self.field.cursor.checked_sub(self.field.letters.len());
        for (key, picture) in picture::KEYS.into_iter().enumerate() {
            if chosen == Some(key) && self.sheet.is_out(&PICTURES_BLINK) {
                continue;
            }
            if key == GAP && self.naming == Naming::Address {
                // No address has a gap, but all have dots.
                self.sheet.write_from(brush, Font::Small, b".".to_vec(), [x, top + row_height * key as i32]);
            } else {
                brush.put(picture, [x as f32, (top + row_height * key as i32 - HIGHER) as f32]);
            }
        }
        for key in 0..KEYS as usize {
            brush.spot(self.field.letters.len() + key, self.around_cell([x, top + row_height * key as i32]));
        }
        if chosen != Some(DONE) || !self.sheet.is_out(&BLINKS) {
            self.sheet.write_from(brush, Font::Small, words(texts, OK), [x, top + row_height * DONE as i32]);
        }
    }
}

fn draw_boards(brush: &mut Brush, unfolded: usize) {
    let board = picture::BOARD + unfolded as u16;
    let width = brush.size(board)[0];
    // Its upper edge with the pipes goes on up to the edge of the screen.
    for y in [6.0, -22.0] {
        brush.part(board, [0.0, 2.0, width, 30.0], [168.0, y, width, 28.0], Mirror::NONE);
    }
    brush.put(board, [168.0, 32.0]);
}

/// The plate for the title is laid from pieces of a small one. Its edges are drawn out upwards.
fn draw_title(brush: &mut Brush) {
    const WIDTH: f32 = 20.0;
    let [width, height] = brush.size(picture::TITLE);
    let mut piece = |from: f32, x: f32, [bottom, y, high]: [f32; 3]| {
        brush.part(picture::TITLE, [from, 0.0, from + WIDTH, bottom], [x, y, WIDTH, high], Mirror::NONE);
    };
    let (plate, above) = ([height, 4.0, height], [1.0, -96.0, 100.0]);
    for (from, x) in [(0.0, 184.0), (width - WIDTH, 432.0)] {
        piece(from, x, plate);
        piece(from, x, above);
    }
    for x in (204..444).step_by(20) {
        piece(WIDTH, x as f32, plate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::stage::keys;

    const COUNT: usize = 45;

    fn field(cursor: usize) -> Field {
        let letters = (b'A'..=b'Z').chain(*b"[]\\-*&'+,0123456789").collect();
        Field { cursor, ..Field::new(letters, 10) }
    }

    #[test]
    fn an_address_has_digits_and_dots() {
        let mut page = BoardPage::with(Sheet::for_tests(PICTURES.len(), PageKind::Letters), Naming::Address, b"10.0".to_vec(), &Texts::default());
        "x.0 .255.255.255".chars().for_each(|letter| page.type_letter(letter));
        assert_eq!(page.press(hogs_sim::stage::keys::ACTION), Some(Wanted::Named(Some(b"10.0.0..255.255".to_vec()))));
    }

    #[test]
    fn the_way_over_the_board() {
        let ways = [
            (9, [1, 0], COUNT), (0, [-1, 0], COUNT), (29, [1, 0], COUNT + DONE), (COUNT, [1, 0], 0), (COUNT + DONE, [-1, 0], 29),
            (COUNT + DONE, [0, 1], COUNT), (COUNT, [0, -1], COUNT + DONE),
            // The rows below have no keys, and the last one is shorter.
            (39, [1, 0], 30), (30, [-1, 0], 39), (44, [1, 0], 40), (40, [-1, 0], 44),
            (37, [0, 1], 7), (7, [0, -1], 37), (3, [0, -1], 43), (41, [0, 1], 1),
        ];
        for (from, [aside, down], to) in ways {
            let mut field = field(from);
            field.move_by(aside, down);
            assert_eq!(field.cursor, to, "from {from} by {aside}, {down}");
        }
    }

    #[test]
    fn a_name_is_written() {
        let mut page = BoardPage::with(Sheet::for_tests(PICTURES.len(), PageKind::Letters), Naming::Pig, b"OLD".to_vec(), &Texts::default());
        page.field = field(COUNT + DONE);
        for letter in "ab c?defgh".chars() {
            page.type_letter(letter);
        }
        assert_eq!(page.press(keys::PUT_AWAY), None);
        page.field.cursor = COUNT + DONE;
        assert_eq!(page.press(keys::MENU), Some(Wanted::Named(Some(b"AB CDE".to_vec()))));
    }
}
