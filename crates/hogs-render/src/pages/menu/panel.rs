//! The panel with four lines and a large pointer: main menu, one player, options. The box for the sound pushes it higher.

use hogs_formats::Files;

use crate::hud::list::Mirror;
use crate::hud::text::{Letters, Texts};
use crate::pages::help::Topic;
use crate::pages::entrance::{flattened, flattened_line, Entrance, PageKind, Part};
use crate::pages::menu_text::{on_screen, Font};
use crate::pages::{Brush, Drawing};

use super::sound::{Settings, SoundBox};
use super::{around, click, corner, direction, passes, Piece, joined, leaves, widened, wider, words, Pointer, Sheet, TextBox, Wanted, ACCEPT, BACK, ESCAPE, LIGHT};

/// Numbers of the pictures among those of the menus.
const PICTURES: [usize; 46] = [
    0, 1, 2, 3, 4, // background, panel, lights
    5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, // pointer
    17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, // wheels to the left and to the right
    29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, // rail, line and title, both turning over
    133, 140, 141, 142, // box for the sound, its knobs
];

pub(super) mod picture {
    pub const PANEL: u16 = 1;
    pub const LIGHT: u16 = 2;
    pub const POINTER: u16 = 5;
    pub const LEFT_WHEEL: u16 = 17;
    pub const RIGHT_WHEEL: u16 = 23;
    pub const RAIL: u16 = 29;
    pub const LINE: u16 = 30;
    pub const TITLE: u16 = 36;
    pub const SOUND_BOX: u16 = 42;
    pub const KNOB: u16 = 43;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Main,
    OnePlayer,
    Options,
    /// Before the game, which the original does not have. Its words come from outside.
    Launcher,
}

impl Panel {
    /// Numbers of the menus' texts, the title and the first line, and how many lines there are.
    fn texts(self) -> (i32, i32, usize) {
        match self {
            Panel::Main => (0x08, 0x0d, 4),
            Panel::OnePlayer => (0x36, 0x37, 2),
            Panel::Options => (0x11, 0x15, 3),
            Panel::Launcher => (0, 0, ROWS),
        }
    }

    /// What a line leads to.
    fn leads_to(self, line: usize) -> Option<Wanted> {
        match (self, line) {
            (Panel::Main, 0) => Some(Wanted::Open(Panel::OnePlayer)),
            (Panel::Main, 2) => Some(Wanted::Open(Panel::Options)),
            (Panel::Main, 3) => Some(Wanted::AskToQuit),
            (Panel::OnePlayer, 0) => Some(Wanted::NewGame),
            (Panel::OnePlayer, _) => Some(Wanted::LoadGame),
            (Panel::Main, 1) => Some(Wanted::Several),
            (Panel::Options, 1) => Some(Wanted::Controls),
            (Panel::Options, 2) => Some(Wanted::Credits),
            (Panel::Options, 3) => Some(Wanted::Settings),
            (Panel::Launcher, 0) => Some(Wanted::Play),
            (Panel::Launcher, 1) => Some(Wanted::Style),
            (Panel::Launcher, 2) => Some(Wanted::GameFiles),
            (Panel::Launcher, _) => Some(Wanted::Back),
            _ => None,
        }
    }
}

const ROWS: usize = 4;

#[derive(Clone, Copy)]
struct Turned {
    from: Panel,
    /// When that was, and since when its lamp shone.
    since: u32,
    moved: u32,
}

impl Turned {
    /// The old panel is seen for so many passes, until everything stands edge on. Only then pointer and lamp go on.
    const HALF: u32 = 3;
}

pub struct PanelPage {
    pub sheet: Sheet,
    panel: Panel,
    /// Every panel keeps its line while another one lies in front of it.
    lines: [usize; 4],
    pointer: Pointer,
    settings: Settings,
    sound: Option<SoundBox>,
    /// How the box for the sound comes and goes, and pushes the panel.
    push: Option<Entrance>,
    /// The panel from which one has come: title and lines turn over.
    turned_from: Option<Turned>,
    /// What the fourth line of the options says, which the original does not have. Without it there is none.
    settings_line: Option<Letters>,
    /// Title and lines of [`Panel::Launcher`].
    launcher: [Letters; ROWS + 1],
}

impl PanelPage {
    pub fn load(files: &dyn Files, settings: Settings) -> Result<PanelPage, String> {
        Ok(PanelPage::with(Sheet::load(files, &PICTURES, PageKind::Main)?, settings))
    }

    fn with(sheet: Sheet, settings: Settings) -> PanelPage {
        PanelPage { sheet, panel: Panel::Main, lines: [0; 4], pointer: Pointer::default(), settings, sound: None, push: None, turned_from: None, settings_line: None, launcher: Default::default() }
    }

    /// The panel before the game.
    pub fn launcher(files: &dyn Files, words: [Letters; ROWS + 1]) -> Result<PanelPage, String> {
        Ok(PanelPage { panel: Panel::Launcher, launcher: words, ..PanelPage::load(files, Settings::default())? })
    }

    pub fn set_launcher(&mut self, words: [Letters; ROWS + 1]) {
        self.launcher = words;
    }

    /// The options lead to the page of the settings, too.
    pub fn with_settings(self, line: Letters) -> PanelPage {
        PanelPage { settings_line: Some(line), ..self }
    }

    /// How many lines a panel has.
    fn count(&self, panel: Panel) -> usize {
        panel.texts().2 + usize::from(panel == Panel::Options && self.settings_line.is_some())
    }

    pub fn panel(&self) -> Panel {
        self.panel
    }

    /// Goes to a panel whose first line is chosen then.
    pub fn open(&mut self, panel: Panel) {
        self.lines[panel as usize] = 0;
        self.go_back_to(panel);
    }

    /// Goes to one that has been left before.
    pub fn go_back_to(&mut self, panel: Panel) {
        let Sheet { now, moved, .. } = self.sheet;
        let is_other = panel != self.panel;
        if is_other {
            self.turned_from = Some(Turned { from: self.panel, since: now, moved });
        }
        self.panel = panel;
        self.point_since(if is_other { now + Turned::HALF * 1000 / 60 } else { now });
    }

    fn line(&self) -> usize {
        self.lines[self.panel as usize]
    }

    fn point(&mut self) {
        self.point_since(self.sheet.now);
    }

    fn point_since(&mut self, when: u32) {
        self.sheet.moved = when;
        self.pointer.turn(turned_to(self.lines[self.panel as usize]), when);
    }

    pub fn topic(&self) -> Topic {
        match () {
            _ if self.sound.is_some() => Topic::SOUND,
            _ if matches!(self.panel, Panel::Main | Panel::Launcher) => Topic::CHOOSE,
            _ => Topic::CHOOSE_OR_GO_BACK,
        }
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        if self.push.is_some_and(|push| push.is_over()) {
            return None;
        }
        if let Some(sound) = self.sound.as_mut().filter(|sound| !sound.is_closed) {
            let before = sound.settings;
            let stays = sound.press(pressed, &mut self.sheet);
            self.settings = sound.settings;
            if !stays {
                sound.is_closed = true;
                if let Some(push) = &mut self.push {
                    push.leave();
                }
            }
            return (self.settings != before).then_some(Wanted::Sound(self.settings));
        }
        let [_, down] = direction(pressed);
        if down != 0 {
            self.lines[self.panel as usize] = around(self.line(), down, self.count(self.panel));
            self.point();
            self.sheet.hear(click::TURNS);
        }
        match () {
            _ if pressed & ACCEPT != 0 => self.accept(),
            _ if self.panel == Panel::Launcher => (pressed & (ESCAPE | BACK) != 0).then_some(Wanted::Back),
            _ if self.panel != Panel::Main => leaves(pressed),
            _ => (pressed & ESCAPE != 0).then_some(Wanted::AskToQuit),
        }
    }

    /// A mouse is over one of the lines, or of those of the box for the sound.
    pub fn point_at(&mut self, number: usize) {
        if let Some(sound) = &mut self.sound {
            sound.point_at(number, self.sheet.now);
        } else if self.line() != number && number < self.count(self.panel) {
            self.lines[self.panel as usize] = number;
            self.point();
            self.sheet.hear(click::TURNS);
        }
    }

    /// It was pressed there. Nothing: beside everything, which closes the box for the sound.
    pub fn click(&mut self, number: Option<usize>, at: [f32; 2]) -> Option<Wanted> {
        match (number, &self.sound) {
            (Some(number), Some(sound)) => {
                let key = sound.key_at(number, at[0], self.sheet.now);
                self.press(key)
            }
            (Some(_), None) => self.press(ACCEPT),
            (None, Some(_)) => self.press(BACK),
            (None, None) => None,
        }
    }

    fn accept(&mut self) -> Option<Wanted> {
        let has_sound = self.panel == Panel::Options && self.line() == 0;
        let leads_to = self.panel.leads_to(self.line());
        self.sheet.hear(if has_sound || leads_to.is_some() { click::ACCEPTED } else { click::REFUSED });
        if has_sound {
            self.sheet.hear(click::SOUND_BOX);
            self.sound = Some(SoundBox::new(self.settings));
            self.push = Some(Entrance::new(PageKind::Sound));
        }
        leads_to
    }

    pub fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        let before = self.sheet.passes;
        self.sheet.go_on(milliseconds);
        self.move_box(before.map_or(0, |before| self.sheet.passes.unwrap_or(before) - before));
        self.sheet.page(window, |brush| {
            if let (Some(sound), Some(board), Some(lines)) = (&self.sound, self.pushes(Part::Board), self.pushes(Part::Lines)) {
                sound.draw(brush, &self.sheet, texts, [board, lines]);
            }
            self.draw_panel(brush, texts);
        })
    }

    /// The box is gone first, then the panel comes back.
    fn move_box(&mut self, passes: u32) {
        let Some(push) = &mut self.push else { return };
        (0..passes).for_each(|_| push.step());
        if push.is_over() {
            self.sound = None;
            if push.shift(Part::Menu, 1.0).is_none_or(|shift| shift.at == [0.0; 2]) {
                self.push = None;
            }
        }
    }

    fn pushes(&self, part: Part) -> Option<[f32; 2]> {
        self.push.and_then(|push| push.shift(part, self.sheet.part)).map(|shift| shift.at)
    }

    /// Which picture of title and lines is shown now, and whose words stand on them: they change when everything is edge on.
    fn title(&self) -> (usize, Panel) {
        const PICTURES: u32 = 6;
        let turned = self.turned_from.map(|turned| (turned.from, passes(self.sheet.now).saturating_sub(passes(turned.since))));
        match turned {
            Some((from, pass)) if pass < PICTURES => (pass as usize, if pass <= Turned::HALF { from } else { self.panel }),
            _ => (self.sheet.entrance.picture(Part::Title), self.panel),
        }
    }

    fn draw_panel(&self, brush: &mut Brush, texts: &Texts) {
        const TITLE: TextBox = wider([518, 227, 210]);
        const LINES: [TextBox; ROWS] = [wider([528, 329, 205]), wider([528, 398, 205]), wider([528, 468, 205]), wider([528, 537, 205])];
        const PAGE: [i32; 2] = [-39, 0];
        let [_, came] = self.sheet.entrance.shift(Part::Board, self.sheet.part).map_or([0.0; 2], |shift| shift.at);
        let [_, pushed] = self.pushes(Part::Menu).unwrap_or_default();
        let up = [0.0, came + pushed];
        let [_, came] = self.sheet.entrance.shift(Part::Words, self.sheet.part).map_or([0.0; 2], |shift| shift.at);
        let [_, pushed] = self.pushes(Part::Words).unwrap_or_default();
        brush.moved([0.0, came + pushed]);
        let (turned, panel) = self.title();
        let (first, count) = (panel.texts().1, self.count(panel));
        let is_old = panel != self.panel;
        let letters = [Piece::Letters(if panel == Panel::Launcher { self.launcher[0].clone() } else { words(texts, panel.texts().0) })];
        let ([left, y], room) = (corner([TITLE[0], TITLE[1]], PAGE), on_screen([TITLE[2], 0])[0]);
        self.sheet.fonts.write_pressed(brush, Font::Large, &letters, [left, y], room, |height| flattened(turned, true, height));
        for (i, place) in LINES.into_iter().enumerate().take(count) {
            let font = if i == self.line() && self.sound.is_none() && !is_old && !self.sheet.entrance.is_leaving() { Font::Bright } else { Font::Small };
            let ([left, y], room) = (corner([place[0], place[1]], PAGE), on_screen([place[2], 0])[0]);
            let letters = [Piece::Letters(match &self.settings_line {
                Some(line) if panel == Panel::Options && i == 3 => line.clone(),
                _ if panel == Panel::Launcher => self.launcher[i + 1].clone(),
                _ => words(texts, first + i as i32),
            })];
            self.sheet.fonts.write_pressed(brush, font, &letters, [left, y], room, |height| flattened_line(turned, height));
            if self.sound.is_none() && !is_old {
                self.sheet.spot(brush, i, place, PAGE, 38.0);
            }
        }
        let lit = self.turned_from.filter(|_| is_old).map_or((self.line(), self.sheet.moved), |turned| (self.lines[turned.from as usize], turned.moved));
        brush.moved(up);
        self.draw_lines(brush, turned as u16, lit);
        let wheel = self.push.as_ref().unwrap_or(&self.sheet.entrance).wheels();
        brush.put(picture::POINTER + self.pointer.now(self.sheet.now) as u16, [105.0, 192.0]);
        brush.put(picture::LEFT_WHEEL + wheel.rem_euclid(6) as u16, [9.0, 192.0]);
        brush.put(picture::RIGHT_WHEEL + (-wheel).rem_euclid(6) as u16, [539.0, 160.0]);
        let rails = self.sheet.entrance.shift(Part::Rail, self.sheet.part).map_or(0.0, |shift| shift.at[0]);
        draw_rails(brush, rails);
        brush.moved(up);
        joined(brush, picture::TITLE + turned as u16, [90.0, 40.0], [261.0, 341.0, 112.0]);
        const CUT: f32 = 340.0;
        let height = brush.size(picture::PANEL)[1];
        widened(brush, picture::PANEL, CUT, [0.0, height], [25.0, 0.0]);
        // What it hangs on goes on above it.
        brush.part(picture::PANEL, [0.0, 0.0, CUT, 50.0], [25.0, -48.0, CUT, 50.0], Mirror::NONE);
    }

    /// `lit`: the row whose lamp shines, and since when.
    fn draw_lines(&self, brush: &mut Brush, turned: u16, (lit, since): (usize, u32)) {
        const APART: f32 = 40.0;
        const HIGH: f32 = 38.0;
        for row in 0..ROWS {
            let y = APART * row as f32;
            let light = picture::LIGHT + self.sheet.light_since(&LIGHT, row == lit, since);
            let width = brush.size(light)[0];
            // Each picture of the lights holds all four.
            let top = APART * row as f32;
            brush.part(light, [0.0, top, width, top + HIGH], [493.0, y + 176.0, width, HIGH], Mirror::NONE);
            let aside = if row == 1 || row == 2 { 12.0 } else { 0.0 };
            let lower = if row < 2 { 0.0 } else { 2.0 };
            joined(brush, picture::LINE + turned, [74.0, 24.0], [284.0 + aside, 358.0 + aside, y + 182.0 + lower]);
        }
    }
}

/// Which picture of the pointer points at a line.
fn turned_to(line: usize) -> i32 {
    let turned = 4 * line as i32;
    if turned > 4 { turned - 1 } else { turned }
}

/// The toothed rails at both edges of the screen.
fn draw_rails(brush: &mut Brush, inwards: f32) {
    const LONGER: f32 = 158.0;
    let [width, height] = brush.size(picture::RAIL);
    let part = [1.0, 0.0, width, height];
    brush.moved([inwards, 0.0]);
    brush.part(picture::RAIL, part, [-34.0, -272.0, width, height + LONGER], Mirror::NONE);
    brush.moved([-inwards, 0.0]);
    brush.part(picture::RAIL, part, [681.0 - width, -222.0, width, height + LONGER], Mirror::SIDEWAYS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::stage::keys;

    #[test]
    fn the_cursor_goes_round_and_stays_where_it_was() {
        let mut page = PanelPage::with(Sheet::for_tests(PICTURES.len(), PageKind::Main), Settings::default());
        assert_eq!((page.press(keys::FORWARD), page.press(keys::ACTION)), (None, Some(Wanted::AskToQuit)));
        page.press(keys::FORWARD);
        assert_eq!(page.press(keys::ACTION), Some(Wanted::Open(Panel::Options)));
        page.open(Panel::Options);
        page.press(keys::FORWARD);
        assert_eq!((page.line(), page.press(keys::ACTION)), (2, Some(Wanted::Credits)));
        page.go_back_to(Panel::Main);
        assert_eq!((page.line(), page.press(keys::PUT_AWAY)), (2, None));
        assert_eq!([0, 1, 2, 3].map(turned_to), [0, 4, 7, 11]);
    }

    #[test]
    fn the_panel_before_the_game_leads_to_it_and_out() {
        let mut page = PanelPage { panel: Panel::Launcher, ..PanelPage::with(Sheet::for_tests(PICTURES.len(), PageKind::Main), Settings::default()) };
        let mut went = Vec::new();
        for _ in 0..ROWS {
            went.extend(page.press(keys::ACTION));
            page.press(keys::BACK);
        }
        assert_eq!(went, [Wanted::Play, Wanted::Style, Wanted::GameFiles, Wanted::Back]);
        assert_eq!(page.press(keys::PUT_AWAY), Some(Wanted::Back));
    }

    #[test]
    fn the_options_have_a_fourth_line_only_if_it_has_words() {
        let fourth = |mut page: PanelPage| {
            page.open(Panel::Options);
            page.press(keys::FORWARD);
            (page.line(), page.press(keys::ACTION))
        };
        let page = || PanelPage::with(Sheet::for_tests(PICTURES.len(), PageKind::Main), Settings::default());
        assert_eq!(fourth(page()), (2, Some(Wanted::Credits)));
        assert_eq!(fourth(page().with_settings(vec![1])), (3, Some(Wanted::Settings)));
    }
}
