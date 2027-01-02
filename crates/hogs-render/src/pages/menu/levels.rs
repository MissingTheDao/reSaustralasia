//! The choice of the level when several play: its groups at the left, their levels at the right, or the rules.

use hogs_formats::Files;
use hogs_sim::chance::{Feature, Features};
use hogs_sim::several::{Group, Level, PartyRules, Rule};

use crate::hud::list::Mirror;
use crate::hud::text::Texts;
use crate::pages::entrance::{PageKind, Part};
use crate::pages::menu_text::{on_screen, Font};
use crate::pages::{Brush, Drawing};

use super::{around, click, direction, wider, words, Pointer, Sheet, TextBox, Wanted, ACCEPT, BACK, ESCAPE, GLOW};

/// Numbers of the pictures among those of the menus.
pub(super) const PICTURES: [usize; 16] = [
    0, 235, 106, // background, board, title
    49, 50, 51, // lights beside the lines at the left
    234, // arrow that shines
    231, 232, 233, // arrow beside the lines at the right
    76, 77, 78, 79, 80, 81, // knob behind it
];

mod picture {
    pub const BOARD: u16 = 1;
    pub const TITLE: u16 = 2;
    pub const LIGHT: u16 = 3;
    pub const ARROW: u16 = 6;
    pub const MARK: u16 = 7;
    pub const KNOB: u16 = 10;
}

/// The menus' text for the first value of each rule.
const VALUES: [i32; 6] = [0x13a, 0x134, 0x141, 0x12f, 0x13d, 0x132];

/// The lines at the left: the four groups, levels made by lot, and the rules.
pub(super) const LINES: usize = 6;
const RANDOM: usize = 4;
const RULES: usize = 5;

/// Rows at the right. A group has room for ten levels, and the pointer can also stand where there is none.
pub(super) const LEVELS: usize = 10;
const OTHERS: usize = 6;
/// What can be wished of a level made by lot, and the line that makes it.
const WISHES: usize = Feature::ALL.len() + 1;

/// How a level is made by lot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Wishes,
    Luck,
    Code,
}

pub struct LevelsPage {
    pub sheet: Sheet,
    pub rules: PartyRules,
    pub features: Features,
    /// The level is to be made: in a slaughter or not, and how.
    pub made: Option<(Group, By)>,
    /// The wishes are shown at the right.
    is_wishing: bool,
    players: usize,
    line: usize,
    /// All lists at the right share it.
    row: usize,
    is_right: bool,
    /// The mark at the right goes in steps, three for each row.
    mark: Pointer,
}

pub(super) const STEPS: i32 = 3;

/// How far down the lines at the left stand, and the rows at the right.
pub(super) const LEFT_ROWS: [i32; LINES] = [242, 321, 400, 479, 555, 665];
pub(super) const RIGHT_ROWS: [i32; LEVELS] = [257, 299, 343, 389, 431, 475, 519, 563, 607, 651];

/// A rule and its value, in the words of the page.
pub fn rule_words(texts: &Texts, rules: PartyRules, rule: Rule) -> [crate::hud::text::Letters; 2] {
    let row = rule as usize;
    [words(texts, 0x129 + row as i32), words(texts, VALUES[row] + rules.value(rule) as i32)]
}

impl LevelsPage {
    pub fn load(files: &dyn Files, players: usize, rules: PartyRules, features: Features) -> Result<LevelsPage, String> {
        Ok(LevelsPage { features, ..LevelsPage::with(Sheet::load(files, &PICTURES, PageKind::Levels)?, players, rules) })
    }

    fn with(sheet: Sheet, players: usize, rules: PartyRules) -> LevelsPage {
        LevelsPage { sheet, rules, features: Features::default(), made: None, is_wishing: false, players, line: 0, row: 0, is_right: false, mark: Pointer::default() }
    }

    fn group(&self) -> Option<Group> {
        Group::ALL.get(self.line).copied()
    }

    /// The one under the pointer, if so many can play on it.
    pub fn level(&self) -> Option<(Group, Level)> {
        let group = self.group()?;
        let level = group.levels().get(self.row).filter(|level| level.is_for(self.players))?;
        Some((group, *level))
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        let [aside, down] = direction(pressed);
        if down != 0 {
            self.move_by(down);
            self.sheet.hear(click::LEVEL_MOVES);
        }
        if aside != 0 && self.is_right {
            self.change(aside);
        }
        match () {
            _ if pressed & ACCEPT != 0 => self.accept(),
            // From the right one only comes to the left, by either key.
            _ if pressed & (ESCAPE | BACK) != 0 && self.is_right => {
                (self.is_right, self.is_wishing) = (false, false);
                self.row = self.row.min(self.rows() - 1);
                self.point();
                None
            }
            _ if pressed & ESCAPE != 0 => Some(Wanted::ToMain),
            _ => (pressed & BACK != 0).then_some(Wanted::Back),
        }
    }

    fn rows(&self) -> usize {
        match () {
            _ if self.group().is_some() => LEVELS,
            _ if self.is_wishing => WISHES,
            _ => OTHERS,
        }
    }

    fn move_by(&mut self, down: i32) {
        if self.is_right {
            self.row = around(self.row, down, self.rows());
            self.pass_over(down);
        } else {
            self.line = around(self.line, down, LINES);
            self.row = self.row.min(self.rows() - 1);
        }
        self.point();
    }

    /// Goes on to the next level on which so many can play.
    fn pass_over(&mut self, by: i32) {
        let mut left = if self.group().is_some() { LEVELS } else { 0 };
        while left > 0 && self.level().is_none() {
            self.row = around(self.row, by, LEVELS);
            left -= 1;
        }
    }

    /// A mouse is there. From the left side it goes to the right one by itself, back only by a press: on its way over it crosses other
    /// lines.
    pub fn point_at(&mut self, number: usize) {
        match number.checked_sub(RIGHT) {
            None if !self.is_right && self.line != number => {
                self.line = number;
                self.row = self.row.min(self.rows() - 1);
            }
            Some(row) if row < self.rows() && (self.row != row || !self.is_right) => {
                let before = std::mem::replace(&mut self.row, row);
                if self.group().is_some() && self.level().is_none() {
                    self.row = before;
                    return;
                }
                self.is_right = true;
            }
            _ => return,
        }
        self.point();
        self.sheet.hear(click::LEVEL_MOVES);
    }

    pub fn click(&mut self, number: Option<usize>) -> Option<Wanted> {
        let number = number?;
        if number < RIGHT {
            (self.is_right, self.is_wishing) = (false, false);
            self.point_at(number);
        }
        self.accept()
    }

    fn point(&mut self) {
        self.sheet.moved = self.sheet.now;
        self.mark.turn(STEPS * self.row as i32, self.sheet.now);
    }

    /// Of the rules and the wishes.
    fn change(&mut self, by: i32) {
        match (Rule::ALL.get(self.row), Feature::ALL.get(self.row)) {
            (Some(&rule), _) if self.line == RULES => self.rules.change(rule, by),
            (_, Some(&feature)) if self.is_wishing => self.features.change(feature, by),
            _ => return,
        }
        self.sheet.hear(click::TURNS);
    }

    /// Two times three ways to make a level, the last three for a slaughter.
    fn make(&mut self) -> Option<Wanted> {
        if self.is_wishing {
            if self.row + 1 < WISHES {
                return None;
            }
            self.is_wishing = false;
            self.row = if self.made.is_some_and(|(group, _)| group == Group::Slaughter) { 3 } else { 0 };
            self.point();
            return Some(Wanted::LevelChosen);
        }
        let by = [By::Wishes, By::Luck, By::Code][self.row % 3];
        self.made = Some((if self.row < 3 { Group::Rookies } else { Group::Slaughter }, by));
        match by {
            By::Luck => return Some(Wanted::LevelChosen),
            By::Code => return Some(Wanted::EnterCode),
            By::Wishes => (self.is_wishing, self.row) = (true, 0),
        }
        self.point();
        None
    }

    fn accept(&mut self) -> Option<Wanted> {
        let was_right = std::mem::replace(&mut self.is_right, true);
        if was_right {
            self.change(1);
        }
        self.sheet.hear(click::ACCEPTED);
        if !was_right {
            self.pass_over(1);
            if let Some(group) = self.group().filter(|_| self.players == 0) {
                self.row = group.levels().len() - 1;
            }
            self.point();
            return None;
        }
        if self.line == RANDOM {
            return self.make();
        }
        self.made = None;
        // Without players no level fits, and any is chosen all the same.
        let is_any = self.players == 0 && self.group().is_some_and(|group| self.row < group.levels().len());
        (is_any || self.level().is_some()).then_some(Wanted::LevelChosen)
    }

    pub fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        let is_new = self.sheet.passes.is_none();
        self.sheet.go_on(milliseconds);
        if is_new {
            self.mark = Pointer::at(0);
            self.point();
        }
        self.sheet.page(window, |brush| {
            // Words and mark come twice as far as the board: a fault of the original.
            self.sheet.move_to(brush, Part::Lines);
            draw_mark(brush, &self.sheet, self.mark.now(self.sheet.now), self.is_right);
            if self.sheet.has_words() {
                self.write_left(brush, texts);
                self.sheet.move_behind(brush, Part::Lines);
                self.write_right(brush, texts);
                self.sheet.move_to(brush, Part::Board);
                give_spots(brush, &self.sheet, LINES, self.rows());
            }
            self.sheet.move_to(brush, Part::Board);
            draw_board(brush, &self.sheet, self.line, self.is_right);
            self.sheet.move_to(brush, Part::Title);
            const TITLE: TextBox = wider([201, 65, 600]);
            self.sheet.write(brush, Font::Small, words(texts, 0x69), TITLE, [0; 2]);
            draw_title(brush);
        })
    }

    fn write_left(&self, brush: &mut Brush, texts: &Texts) {
        for (line, y) in LEFT_ROWS.into_iter().enumerate() {
            let font = font_of(!self.is_right, line == self.line);
            self.sheet.write(brush, font, words(texts, 0x6a + line as i32), wider([196, y, 180]), [0; 2]);
        }
    }

    fn write_right(&self, brush: &mut Brush, texts: &Texts) {
        let levels = self.group().map(Group::levels);
        for (row, y) in RIGHT_ROWS.into_iter().enumerate().take(self.rows()) {
            let font = font_of(self.is_right, row == self.row);
            let place = wider([570, y, 180]);
            match (levels, Rule::ALL.get(row)) {
                (Some(levels), _) => {
                    let Some(level) = levels.get(row) else { continue };
                    let is_any = self.players == 0 && self.is_right && row == self.row;
                    let font = if is_any || level.is_for(self.players) { font } else { Font::Dark };
                    self.sheet.write(brush, font, words(texts, level.name), place, [0; 2]);
                }
                (None, Some(&rule)) if self.line == RULES => {
                    let letters = rule_words(texts, self.rules, rule).join(&b' ');
                    self.sheet.write_from(brush, font, letters, on_screen([570, y]));
                }
                _ if self.is_wishing => self.write_wish(brush, texts, row, font, [570, y]),
                _ => self.sheet.write(brush, font, words(texts, 0x71 + row as i32), place, [0; 2]),
            }
        }
    }

    fn write_wish(&self, brush: &mut Brush, texts: &Texts, row: usize, font: Font, at @ [x, y]: [i32; 2]) {
        const MAKE: i32 = 0x9a;
        const FIRST: [i32; 8] = [0x122, 0x1f1, 0x11f, 0x11c, 0x11f, 0x132, 0x125, 0x11f];
        let Some(&feature) = Feature::ALL.get(row) else {
            return self.sheet.write(brush, font, words(texts, MAKE), wider([x, y, 180]), [0; 2]);
        };
        let [left, top] = on_screen(at);
        let behind = self.sheet.write_from(brush, font, [b"  ".to_vec(), words(texts, 0x114 + row as i32), b" ".to_vec()].concat(), [left, top]);
        // The value never shines.
        self.sheet.write_from(brush, Font::Small, words(texts, FIRST[row] + self.features.value(feature) as i32), [behind, top]);
    }
}

pub(super) fn draw_title(brush: &mut Brush) {
    brush.put(picture::TITLE, [124.0, -12.0]);
}

/// The arrow beside the rows at the right, so many steps down.
pub(super) fn draw_mark(brush: &mut Brush, sheet: &Sheet, step: i32, is_right: bool) {
    let y = (68 + step * 856 / 100) as f32;
    put_narrower(brush, picture::MARK + sheet.light(&GLOW, is_right), [542.0, y + 70.0]);
    let knob = picture::KNOB + (step % 6) as u16;
    let [width, height] = brush.size(knob);
    brush.part(knob, [0.0, 0.0, width, height], [631.0 - width, y + 40.0, width, height], Mirror::SIDEWAYS);
}

/// The board itself, with the lights beside its lines.
pub(super) fn draw_board(brush: &mut Brush, sheet: &Sheet, chosen: usize, is_right: bool) {
    const CUT: f32 = 8.0;
    // The last line stands by itself.
    let below = |line: usize| (46 * line + if line == RULES { 18 } else { 0 }) as f32;
    for line in 0..LINES {
        let light = picture::LIGHT + sheet.light(&GLOW, line == chosen && !is_right);
        let [width, height] = brush.size(light);
        for x in [101.0, 288.0] {
            brush.part(light, [CUT, 0.0, width, height], [x, below(line) + 128.0, width - CUT, height], Mirror::NONE);
        }
    }
    put_narrower(brush, picture::ARROW, [303.0, below(chosen) + 130.0]);
    brush.put(picture::BOARD, [8.0, 53.0]);
}

/// The rows at the right have numbers from here on, for a mouse.
pub(super) const RIGHT: usize = 10;

/// Where a mouse chooses the lines at the left and so many rows at the right.
pub(super) fn give_spots(brush: &mut Brush, sheet: &Sheet, lines: usize, rows: usize) {
    for (line, y) in LEFT_ROWS.into_iter().enumerate().take(lines) {
        sheet.spot(brush, line, wider([196, y, 180]), [0; 2], 36.0);
    }
    for (row, y) in RIGHT_ROWS.into_iter().enumerate().take(rows) {
        sheet.spot(brush, RIGHT + row, [540, y, 300], [0; 2], 25.0);
    }
}

pub(super) fn font_of(is_active: bool, is_chosen: bool) -> Font {
    match () {
        _ if !is_active => Font::Dark,
        _ if is_chosen => Font::Bright,
        _ => Font::Small,
    }
}

/// Less its last column.
fn put_narrower(brush: &mut Brush, picture: u16, [x, y]: [f32; 2]) {
    let [width, height] = brush.size(picture);
    brush.part(picture, [0.0, 0.0, width - 1.0, height], [x, y, width - 1.0, height], Mirror::NONE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::stage::keys;

    /// After these keys, none of which ends the page.
    fn page(pressed: &[u32]) -> LevelsPage {
        let mut page = LevelsPage::with(Sheet::for_tests(PICTURES.len(), PageKind::Levels), 3, PartyRules::default());
        pressed.iter().for_each(|&key| assert_eq!(page.press(key), None));
        page
    }

    #[test]
    fn levels_that_are_not_for_so_many_are_passed_over() {
        assert_eq!(page(&[keys::BACK, keys::BACK, keys::ACTION]).row, 3);
        let mut page = page(&[keys::BACK, keys::BACK, keys::ACTION, keys::FORWARD]);
        assert_eq!((page.row, page.press(keys::ACTION)), (5, Some(Wanted::LevelChosen)));
        assert_eq!((page.press(keys::PUT_AWAY), page.press(keys::PUT_AWAY)), (None, Some(Wanted::Back)));
    }

    /// As the shipped game has it after a campaign that was won too dearly.
    #[test]
    fn without_players_any_level_is_chosen_but_no_rule() {
        let mut page = page(&[]);
        page.players = 0;
        assert_eq!((page.press(keys::ACTION), page.press(keys::ACTION)), (None, Some(Wanted::LevelChosen)));
        page.row = LEVELS - 1;
        assert_eq!(page.press(keys::ACTION), None, "there is none");
        (page.line, page.row) = (RULES, 0);
        assert_eq!(page.press(keys::ACTION), None);
        assert_eq!(page.press(keys::PUT_AWAY), None);
        assert_eq!(page.press(keys::PUT_AWAY), Some(Wanted::Back));
    }

    #[test]
    fn levels_are_made_by_lot() {
        let down = |count: usize| vec![keys::BACK; count];
        let mut page = page(&[down(4), vec![keys::ACTION], down(3), vec![keys::ACTION, keys::BACK, keys::RIGHT], down(7)].concat());
        assert_eq!((page.press(keys::ACTION), page.made, page.row), (Some(Wanted::LevelChosen), Some((Group::Slaughter, By::Wishes)), 3));
        assert_eq!(page.features.value(Feature::Theme), 1);
        assert_eq!((page.press(keys::FORWARD), page.press(keys::ACTION)), (None, Some(Wanted::EnterCode)));
    }

    #[test]
    fn rules_change_to_both_sides() {
        let to_turn = [keys::FORWARD, keys::RIGHT, keys::ACTION, keys::BACK];
        let turn = |more: &[u32]| page(&[&to_turn[..], more].concat()).rules.value(Rule::Turn);
        assert_eq!([turn(&[]), turn(&[keys::LEFT]), turn(&[keys::ACTION, keys::ACTION])], [3, 2, 5]);
    }
}
