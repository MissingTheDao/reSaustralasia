//! The pages for playing with other PCs, which the original does not have: rooms near by, and a room from inside. They stand on the board of the levels,
//! as the settings do. What stands on them is told from outside before every picture, because others change it, too.

use hogs_formats::Files;

use crate::hud::text::Letters;
use crate::pages::entrance::{PageKind, Part};
use crate::pages::menu_text::{on_screen, Font};
use crate::pages::Drawing;

use super::levels::{self, font_of, STEPS};
use super::{around, click, direction, wider, Piece, Pointer, Sheet, TextBox, Wanted, ACCEPT, BACK, ESCAPE};

/// A row at the right.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub name: Letters,
    pub value: Letters,
    /// It can be chosen or changed. All others are only there to be read.
    pub is_open: bool,
    /// It belongs to the row above and shines with it.
    pub goes_with: bool,
}

/// A line at the left and what it shows at the right.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Section {
    pub name: Letters,
    pub lines: Vec<Line>,
    /// To another page, when it is chosen.
    pub leads_away: bool,
    /// It cannot be chosen now.
    pub is_dark: bool,
}

pub struct LobbyPage {
    pub sheet: Sheet,
    title: Letters,
    /// As many as the board has lines; the last one stands by itself. Those without a name are empty.
    sections: Vec<Section>,
    line: usize,
    row: usize,
    is_right: bool,
    mark: Pointer,
}

/// Where names begin and values end, on the menus' screen.
const ROOM: [i32; 2] = [552, 828];

impl LobbyPage {
    pub const SECTIONS: usize = levels::LINES;
    pub const LINES: usize = levels::LEVELS;

    pub fn load(files: &dyn Files, title: Letters) -> Result<LobbyPage, String> {
        Ok(LobbyPage::with(Sheet::load(files, &levels::PICTURES, PageKind::Levels)?, title))
    }

    fn with(sheet: Sheet, title: Letters) -> LobbyPage {
        LobbyPage { sheet, title, sections: Vec::new(), line: 0, row: 0, is_right: false, mark: Pointer::default() }
    }

    pub fn set_title(&mut self, title: Letters) {
        self.title = title;
    }

    /// How it stands now. Where the pointer is stays as it was, if there still is something.
    pub fn set(&mut self, mut sections: Vec<Section>) {
        sections.iter_mut().for_each(|section| section.lines.truncate(LobbyPage::LINES));
        sections.truncate(LobbyPage::SECTIONS);
        self.sections = sections;
        if self.is_right && !self.is_open(self.row) {
            match self.next_open(self.row, -1) {
                Some(row) => self.row = row,
                None => self.is_right = false,
            }
            self.point();
        }
    }

    /// The line at the left that is chosen.
    pub fn line(&self) -> usize {
        self.line
    }

    fn lines(&self) -> &[Line] {
        self.sections.get(self.line).map_or(&[], |section| &section.lines)
    }

    fn is_open(&self, row: usize) -> bool {
        self.lines().get(row).is_some_and(|line| line.is_open)
    }

    fn next_open(&self, from: usize, by: i32) -> Option<usize> {
        let count = self.lines().len();
        (1..=count as i32).map(|far| around(from, by * far, count)).find(|&row| self.is_open(row))
    }

    fn can_choose(&self, line: usize) -> bool {
        self.sections.get(line).is_some_and(|section| !section.name.is_empty())
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        let [aside, down] = direction(pressed);
        if down != 0 {
            if self.is_right {
                self.row = self.next_open(self.row, down).unwrap_or(self.row);
            } else {
                let count = self.sections.len();
                self.line = (1..=count as i32).map(|far| around(self.line, down * far, count)).find(|&line| self.can_choose(line)).unwrap_or(self.line);
                self.row = 0;
            }
            self.point();
            self.sheet.hear(click::LEVEL_MOVES);
            return None;
        }
        match () {
            _ if pressed & ACCEPT != 0 && !self.is_right => self.accept(),
            _ if aside > 0 && !self.is_right && self.next_open(self.lines().len().max(1) - 1, 1).is_some() => self.accept(),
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

    /// To the right if there is something to choose, or what the line itself does.
    fn accept(&mut self) -> Option<Wanted> {
        let section = self.sections.get(self.line)?;
        if section.is_dark {
            self.sheet.hear(click::REFUSED);
            return None;
        }
        let leads_away = section.leads_away;
        self.sheet.hear(click::ACCEPTED);
        if leads_away {
            return Some(Wanted::Go(self.line));
        }
        match self.next_open(self.lines().len().max(1) - 1, 1) {
            Some(row) => {
                (self.is_right, self.row) = (true, row);
                self.point();
                None
            }
            None => Some(Wanted::Pick { section: self.line, line: None, by: 1 }),
        }
    }

    fn change(&mut self, by: i32) -> Option<Wanted> {
        self.sheet.hear(click::TURNS);
        Some(Wanted::Pick { section: self.line, line: Some(self.row), by })
    }

    pub fn point_at(&mut self, number: usize) {
        match number.checked_sub(levels::RIGHT) {
            None if !self.is_right && self.line != number && self.can_choose(number) => (self.line, self.row) = (number, 0),
            // A row that belongs to the one above stands for that one.
            Some(row) => {
                let row = (0..=row).rev().find(|&row| self.lines().get(row).is_some_and(|line| !line.goes_with)).unwrap_or(row);
                if !self.is_open(row) || self.is_right && self.row == row { return }
                (self.row, self.is_right) = (row, true);
            }
            None => return,
        }
        self.point();
        self.sheet.hear(click::LEVEL_MOVES);
    }

    pub fn click(&mut self, number: Option<usize>) -> Option<Wanted> {
        let number = number?;
        if number < levels::RIGHT {
            if !self.can_choose(number) { return None }
            self.is_right = false;
            self.point_at(number);
            return self.accept();
        }
        self.point_at(number);
        if self.is_right { self.change(1) } else { None }
    }

    fn point(&mut self) {
        self.sheet.moved = self.sheet.now;
        self.mark.turn(STEPS * self.row as i32, self.sheet.now);
    }

    pub fn draw(&mut self, milliseconds: u32, window: (u32, u32)) -> Drawing {
        let is_new = self.sheet.passes.is_none();
        self.sheet.go_on(milliseconds);
        if is_new {
            self.mark = Pointer::at(0);
            self.point();
        }
        self.sheet.page(window, |brush| {
            self.sheet.move_to(brush, Part::Lines);
            levels::draw_mark(brush, &self.sheet, self.mark.now(self.sheet.now), self.is_right);
            if self.sheet.has_words() {
                for (line, (section, y)) in self.sections.iter().zip(levels::LEFT_ROWS).enumerate() {
                    let font = if section.is_dark { Font::Dark } else { font_of(!self.is_right, line == self.line) };
                    self.sheet.write(brush, font, section.name.clone(), wider([196, y, 180]), [0; 2]);
                }
                self.sheet.move_behind(brush, Part::Lines);
                let mut shines = false;
                for (number, (line, y)) in self.lines().iter().zip(levels::RIGHT_ROWS).enumerate() {
                    shines = if line.goes_with { shines } else { self.is_right && number == self.row };
                    let font = if shines { Font::Bright } else { Font::Small };
                    let [[left, y], [right, _]] = ROOM.map(|x| on_screen([x, y]));
                    let width = self.sheet.fonts.width(font, &[Piece::Letters(line.value.clone())]);
                    self.sheet.write_from(brush, font, self.cut(&line.name, right - left - width), [left, y]);
                    self.sheet.write_from(brush, font, line.value.clone(), [right - width, y]);
                }
                self.sheet.move_to(brush, Part::Board);
                levels::give_spots(brush, &self.sheet, self.sections.len(), self.lines().len());
            }
            self.sheet.move_to(brush, Part::Board);
            levels::draw_board(brush, &self.sheet, self.line, self.is_right);
            self.sheet.move_to(brush, Part::Title);
            const TITLE: TextBox = wider([201, 65, 600]);
            self.sheet.write(brush, Font::Small, self.title.clone(), TITLE, [0; 2]);
            levels::draw_title(brush);
        })
    }

    /// As much of it as there is room for. Names from elsewhere can be longer than ours.
    fn cut(&self, name: &Letters, room: i32) -> Letters {
        let width = |letters: &[u8]| self.sheet.fonts.width(Font::Bright, &[Piece::Letters(letters.to_vec())]);
        if width(name) <= room {
            return name.clone();
        }
        let cut = |count: usize| [&name[..count], b"."].concat();
        (0..name.len()).rev().map(cut).find(|cut| width(cut) <= room).unwrap_or_default()
    }

    /// Names and values that do not fit beside each other, for tests.
    pub fn too_wide(&self) -> Vec<(Letters, Letters)> {
        const BETWEEN: i32 = 4;
        let width = |letters: &Letters| self.sheet.fonts.width(Font::Bright, &[Piece::Letters(letters.clone())]);
        let room = on_screen([ROOM[1], 0])[0] - on_screen([ROOM[0], 0])[0];
        let lines = self.sections.iter().flat_map(|section| &section.lines);
        lines.filter(|line| width(&line.name) + width(&line.value) + if line.value.is_empty() { 0 } else { BETWEEN } > room).map(|line| (line.name.clone(), line.value.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::stage::keys;

    fn line(is_open: bool) -> Line {
        Line { name: vec![65], is_open, ..Line::default() }
    }

    fn section(lines: Vec<Line>) -> Section {
        Section { name: vec![66], lines, ..Section::default() }
    }

    fn page() -> LobbyPage {
        let mut page = LobbyPage::with(Sheet::for_tests(levels::PICTURES.len(), PageKind::Levels), vec![67]);
        page.set(vec![section(vec![line(true), line(false), line(true)]), Section::default(), section(vec![line(false)]), Section { leads_away: true, ..section(vec![]) }, Section { is_dark: true, ..section(vec![]) }]);
        page
    }

    #[test]
    fn only_what_is_open_can_be_chosen() {
        let mut page = page();
        assert_eq!(page.press(keys::ACTION), None, "to the right");
        assert_eq!(page.press(keys::ACTION), Some(Wanted::Pick { section: 0, line: Some(0), by: 1 }));
        page.press(keys::BACK);
        assert_eq!(page.press(keys::LEFT), Some(Wanted::Pick { section: 0, line: Some(2), by: -1 }));
        assert_eq!(page.press(keys::PUT_AWAY), None, "back to the left");
        page.press(keys::BACK);
        assert_eq!((page.line(), page.press(keys::RIGHT)), (2, None), "the empty line is passed over, and nothing is open at the right");
        assert_eq!(page.press(keys::ACTION), Some(Wanted::Pick { section: 2, line: None, by: 1 }));
        page.press(keys::BACK);
        assert_eq!(page.press(keys::ACTION), Some(Wanted::Go(3)));
        page.press(keys::BACK);
        assert_eq!((page.line(), page.press(keys::ACTION), page.press(keys::PUT_AWAY)), (4, None, Some(Wanted::Back)));
    }

    /// Others leave while somebody points at them.
    #[test]
    fn the_pointer_survives_what_goes() {
        let mut page = page();
        page.press(keys::ACTION);
        page.press(keys::BACK);
        page.set(vec![section(vec![line(true), line(false)])]);
        assert_eq!(page.press(keys::ACTION), Some(Wanted::Pick { section: 0, line: Some(0), by: 1 }));
        page.set(vec![section(vec![line(false)])]);
        assert_eq!(page.press(keys::PUT_AWAY), Some(Wanted::Back), "it is at the left again");
        page.set(Vec::new());
        assert_eq!([keys::ACTION, keys::BACK, keys::RIGHT].map(|key| page.press(key)), [None, None, None]);
    }
}
