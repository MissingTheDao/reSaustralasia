//! The menus outside the campaign, each page with its cursor. How the boards come and go is told by [`Entrance`].
//!
//! `press` says what the keys that went down want. `draw` also tells a page the time in milliseconds since it opened. What is to be
//! heard waits in the `clicks` of its sheet.

pub mod board;
pub mod controls;
pub mod credits;
pub mod files;
pub mod levels;
pub mod lobby;
pub mod panel;
pub mod party_squad;
pub mod players;
pub mod question;
pub mod settings;
pub mod sound;
pub mod team;

use hogs_formats::Files;
use hogs_sim::random::Random;
use hogs_sim::stage::keys;

use crate::hud::art::{Art, Source};
use crate::hud::list::{Mirror, Quad};
use crate::hud::text::{Letters, Texts};

use super::entrance::{Entrance, PageKind, Part, PASS};
use super::flight::{self, Flight};
use super::menu_text::{on_screen, Font, MenuFonts, Piece};
use super::{Brush, Drawing, Order};
use controls::Assignment;
use panel::Panel;
use sound::Settings;

pub const ACCEPT: u32 = keys::ACTION | keys::MENU;
/// One page back.
pub const BACK: u32 = keys::PUT_AWAY;
/// To the next answer.
const RIGHT_KEY: u32 = keys::RIGHT;
/// Leaves at once: from most pages to the main menu.
pub const ESCAPE: u32 = keys::START;

/// A sound of the menus: number and volume.
pub type Click = (i32, i16);

pub mod click {
    use super::Click;

    pub const ACCEPTED: Click = (13, 60);
    pub const REFUSED: Click = (21, 100);
    pub const TURNS: Click = (0, 50);
    pub const PLACE_CHANGES: Click = (12, 100);
    pub const LEVEL_MOVES: Click = (15, 40);
    pub const SLIDES: Click = (4, 60);
    pub const LETTER_MOVES: Click = (13, 10);
    pub const LETTER_TAKEN: Click = (4, 40);
    pub const BOARD_LEAVES: Click = (14, 100);
    pub const SOUND_BOX: Click = (18, 100);
    pub const KEYS_MOVE: Click = (4, 100);
    pub const KEYS_SCROLL: Click = (17, 100);
    /// How loud the effects are now: one of four, in turn.
    pub const EFFECTS: [Click; 4] = [(22, 99), (23, 99), (24, 99), (25, 99)];
    /// Speech is on again. The original plays it with the effects at their loudest.
    pub const SPEECH: Click = (26, 99);
}

/// What a page wants done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    /// Another panel, see [`panel::PanelPage::open`].
    Open(Panel),
    NewGame,
    LoadGame,
    Controls,
    Credits,
    /// Several players: they want to begin, have taken their places, have chosen the level.
    Several,
    Seated,
    LevelChosen,
    /// The word of a level made by lot is to be written.
    EnterCode,
    /// Of the squad that is shown, or of one of its pigs.
    NameSquad,
    NamePig(usize),
    /// This squad is ready.
    NextSquad,
    /// How the game looks and behaves: to that page, and what is chosen there.
    Settings,
    Set { topic: usize, row: usize, value: usize },
    /// The line for other PCs, and on their pages: to the page behind a line, and something chosen or changed by so much, which leaves the page where it is.
    Network,
    Go(usize),
    Pick { section: usize, line: Option<usize>, by: i32 },
    /// Something has come from another PC that ends the page.
    News,
    /// From the panel before the game: to the game, the other style, other files of the game.
    Play,
    Style,
    GameFiles,
    /// The question whether to leave the program, and the one whether to give up the campaign.
    AskToQuit,
    AskToLeave,
    Sound(Settings),
    Assign(Assignment),
    /// A campaign with this nation.
    Team(usize),
    /// Take this name. `None`: nothing was written, the old one stays.
    Named(Option<Letters>),
    /// Out of the file with this number, or into it.
    Load(usize),
    Save(usize),
    Yes,
    No,
    /// One page back.
    Back,
    ToMain,
}

/// What the keys for leaving do on most pages.
fn leaves(pressed: u32) -> Option<Wanted> {
    if pressed & ESCAPE != 0 { Some(Wanted::ToMain) } else { (pressed & BACK != 0).then_some(Wanted::Back) }
}

/// To the side and down, from the keys that went down.
fn direction(pressed: u32) -> [i32; 2] {
    let by = |less: u32, more: u32| i32::from(pressed & more != 0) - i32::from(pressed & less != 0);
    [by(keys::LEFT, keys::RIGHT), by(keys::FORWARD, keys::BACK)]
}

/// One step on in a list that goes round.
fn around(value: usize, by: i32, count: usize) -> usize {
    (value as i32 + by).rem_euclid(count.max(1) as i32) as usize
}

/// The original counts how often it has drawn: on the clock of the pages it does so sixty times a second.
fn passes(milliseconds: u32) -> u32 {
    (u64::from(milliseconds) * 60 / 1000) as u32
}

fn a_pass_before(milliseconds: u32) -> u32 {
    (passes(milliseconds).saturating_sub(1) * 1000).div_ceil(60)
}

/// What is shown in a row that begins again and again: each value with the number of passes it stays.
fn in_turn(row: &[(u16, u32)], passes: u32) -> u16 {
    let whole: u32 = row.iter().map(|&(_, lasts)| lasts).sum();
    let mut left = passes % whole.max(1);
    let shown = row.iter().find(|&&(_, lasts)| {
        let is_now = left < lasts;
        left = left.saturating_sub(lasts);
        is_now
    });
    shown.map_or(0, |&(value, _)| value)
}

/// The light beside a chosen line: half, bright, half, dark.
const LIGHT: [(u16, u32); 4] = [(1, 1), (2, 10), (1, 1), (0, 5)];
/// The quieter one of the files and of the volumes.
const GLOW: [(u16, u32); 2] = [(1, 5), (2, 5)];

/// Something that turns or slides to its new place, one picture each pass.
#[derive(Clone, Copy, Default)]
struct Pointer {
    from: i32,
    to: i32,
    since: u32,
}

impl Pointer {
    fn at(value: i32) -> Pointer {
        Pointer { from: value, to: value, since: 0 }
    }

    fn turn(&mut self, to: i32, now: u32) {
        *self = Pointer { from: self.now(now), to, since: now };
    }

    fn now(&self, now: u32) -> i32 {
        let way = self.to - self.from;
        let done = passes(now).saturating_sub(passes(self.since)).min(way.unsigned_abs());
        self.from + way.signum() * done as i32
    }
}

/// Pictures and letters of a page, the moment that was drawn last, the one in which the cursor moved, and the sounds that wait.
pub struct Sheet {
    pub art: Art,
    fonts: MenuFonts,
    now: u32,
    moved: u32,
    pub clicks: Vec<Click>,
    kind: PageKind,
    entrance: Entrance,
    flight: Flight,
    random: Random,
    /// Up to where the boards have moved, and how much of the next pass has gone by.
    passes: Option<u32>,
    part: f32,
    /// Between two passes everything is on its way from one place to the next. The original jumps.
    pub glides: bool,
    first_of_flight: u16,
    /// Those of its pictures among the menus' ones.
    numbers: Vec<usize>,
}

/// The first picture of every sheet.
const BACKGROUND: u16 = 0;

/// Boxes from the menus' tables are all wider by this, of 1024.
const WIDER: i32 = 80;

/// A box for a text: left, top and width, on the menus' screen of 1024 x 820.
type TextBox = [i32; 3];

const fn wider([x, y, width]: TextBox) -> TextBox {
    [x, y, width + WIDER]
}

/// Points, sparks and steam.
const OF_FLIGHT: u16 = 4;

fn art_of(files: &dyn Files, numbers: &[usize]) -> Result<Art, String> {
    let sources: Vec<Source> = [Source::Menu(numbers), Source::Textures(flight::PICTURES)].into_iter().chain(MenuFonts::SOURCES).collect();
    Art::of_page(files, &sources)
}

impl Sheet {
    /// `numbers`: those of the pictures among the menus' ones.
    fn load(files: &dyn Files, numbers: &[usize], kind: PageKind) -> Result<Sheet, String> {
        let count = numbers.len() as u16;
        let fonts = MenuFonts::load(files, count + OF_FLIGHT)?;
        Ok(Sheet { first_of_flight: count, numbers: numbers.to_vec(), ..Sheet::with(art_of(files, numbers)?, fonts, kind) })
    }

    /// After a change of the settings its pictures may have to be drawn anew.
    pub fn renew(&mut self, files: &dyn Files) -> Result<(), String> {
        if !self.art.is_current() {
            self.art = art_of(files, &self.numbers)?;
        }
        Ok(())
    }

    fn with(art: Art, fonts: MenuFonts, kind: PageKind) -> Sheet {
        let (entrance, flight, random) = (Entrance::new(kind), Flight::default(), Random(kind as u32 + 1));
        Sheet { art, fonts, now: 0, moved: 0, clicks: Vec::new(), kind, entrance, flight, random, passes: None, part: 0.0, glides: true, first_of_flight: 0, numbers: Vec::new() }
    }

    /// To be told before the page is drawn.
    pub fn in_window(&mut self, window: (u32, u32)) {
        self.entrance.in_window(window);
    }

    /// The boards come in anew.
    pub fn enter(&mut self) {
        (self.entrance, self.passes) = (Entrance::new(self.kind), None);
    }

    pub fn leave(&mut self) {
        self.entrance.leave();
    }

    pub fn has_left(&self) -> bool {
        self.entrance.is_over()
    }

    /// While something turns over no key counts.
    pub fn takes_keys(&self) -> bool {
        self.entrance.is_calm()
    }

    /// Up to this moment. The time may begin anew with [`Sheet::enter`].
    /// Gives back how many passes have gone by since the last time.
    fn go_on(&mut self, milliseconds: u32) -> u32 {
        self.now = milliseconds;
        // The lamps begin anew with every page, and are a pass further when it is seen first.
        if self.passes.is_none() {
            self.moved = a_pass_before(milliseconds);
        }
        let passes = milliseconds as f32 / PASS;
        let mut done = *self.passes.get_or_insert((passes as u32).saturating_sub(1));
        let first = done;
        while done < passes as u32 {
            done += 1;
            self.entrance.step();
            self.clicks.extend(self.entrance.heard());
            self.clicks.extend(self.flight.step(self.kind, self.entrance.is_calm(), self.entrance.strikes_sparks(), &mut self.random));
        }
        (self.passes, self.part) = (Some(done), if self.glides { passes.fract() } else { 1.0 });
        done - first
    }

    /// Moves what follows to where a part of the page is. `false`: it is not to be seen.
    fn move_to(&self, brush: &mut Brush, part: Part) -> bool {
        let shift = self.entrance.shift(part, self.part);
        brush.moved(shift.map_or([0.0; 2], |shift| shift.at));
        shift.is_some()
    }

    /// The same for words that are always a pass behind the board they stand on, as in the original.
    fn move_behind(&self, brush: &mut Brush, part: Part) {
        brush.moved(self.entrance.shift(part, 0.0).map_or([0.0; 2], |shift| shift.at));
    }

    fn has_words(&self) -> bool {
        self.entrance.shift(Part::Words, self.part).is_some()
    }

    /// A title is pressed flat while its plate turns over.
    fn write_title(&self, brush: &mut Brush, font: Font, letters: Letters, [x, y, width]: TextBox, page: [i32; 2]) {
        let pressed = |height| self.entrance.title_words(height);
        self.fonts.write_pressed(brush, font, &[Piece::Letters(letters)], corner([x, y], page), on_screen([width, 0])[0], pressed);
    }

    /// Everything that `draw` lays down, on the background. What is named first lies on top.
    fn page(&self, window: (u32, u32), draw: impl FnOnce(&mut Brush)) -> Drawing {
        let mut brush = Brush::new(&self.art, window, Order::Down);
        draw(&mut brush);
        brush.background(BACKGROUND);
        Drawing { spots: std::mem::take(&mut brush.spots), quads: brush.finish(), light: self.light_of_flight(window), is_filling: true, ..Drawing::default() }
    }

    fn light_of_flight(&self, window: (u32, u32)) -> Vec<Quad> {
        let mut brush = Brush::new(&self.art, window, Order::Up);
        self.flight.draw(&mut brush, self.first_of_flight, self.part);
        brush.finish()
    }

    fn hear(&mut self, click: Click) {
        self.clicks.push(click);
    }

    /// Which picture of a light is shown. It begins anew whenever the cursor moves.
    fn light(&self, row: &[(u16, u32)], is_chosen: bool) -> u16 {
        self.light_since(row, is_chosen, self.moved)
    }

    fn light_since(&self, row: &[(u16, u32)], is_chosen: bool, since: u32) -> u16 {
        if is_chosen { in_turn(row, passes(self.now).saturating_sub(passes(since))) } else { 0 }
    }

    /// Whether something that blinks cannot be seen just now.
    fn is_out(&self, row: &[(u16, u32)]) -> bool {
        in_turn(row, passes(self.now)) == 0
    }

    /// Writes into the middle of a box. `page`: how far the page is shifted.
    fn write(&self, brush: &mut Brush, font: Font, letters: Letters, [x, y, width]: TextBox, page: [i32; 2]) {
        self.fonts.write(brush, font, &[Piece::Letters(letters)], corner([x, y], page), on_screen([width, 0])[0]);
    }

    /// Writes from a place of the screen to the right, and gives back where the next letter would stand.
    /// A mouse chooses this line, which is written in this box and is so high on the screen of 640 x 480.
    fn spot(&self, brush: &mut Brush, number: usize, [x, y, width]: TextBox, page: [i32; 2], height: f32) {
        const TEXT: f32 = 15.0;
        let [left, top] = corner([x, y], page).map(|v| v as f32);
        brush.spot(number, [left, top - (height - TEXT) / 2.0, on_screen([width, 0])[0] as f32, height]);
    }

    fn write_from(&self, brush: &mut Brush, font: Font, letters: Letters, at: [i32; 2]) -> i32 {
        self.fonts.write_from(brush, font, &[Piece::Letters(letters)], at)
    }

    #[cfg(test)]
    fn for_tests(pictures: usize, kind: PageKind) -> Sheet {
        use crate::hud::art::Picture;
        let sizes: Vec<_> = (0..pictures as u16 + 400).map(|i| (Picture::Page(i), 60, 24)).collect();
        Sheet::with(Art::for_tests(&sizes), MenuFonts::for_tests(pictures as u16), kind)
    }
}

/// Both are brought to the screen by themselves, each cut off.
fn corner(at: [i32; 2], page: [i32; 2]) -> [i32; 2] {
    let (at, page) = (on_screen(at), on_screen(page));
    [at[0] + page[0], at[1] + page[1]]
}

/// A text as it is written.
fn words(texts: &Texts, number: i32) -> Letters {
    texts.of_page(number)
}

fn with_number(texts: &Texts, number: i32, value: usize) -> Letters {
    [words(texts, number), format!(" {value}").into_bytes()].concat()
}

/// Two rows of a picture and what is between them, 50 pixels wider than it is: the two columns at `cut` come again and again.
fn widened(brush: &mut Brush, picture: u16, cut: f32, [top, bottom]: [f32; 2], [x, y]: [f32; 2]) {
    const MORE: usize = 25;
    let width = brush.size(picture)[0];
    let mut piece = |left: f32, right: f32, x: f32| {
        brush.part(picture, [left, top, right, bottom], [x, y, right - left, bottom - top], Mirror::NONE);
    };
    piece(0.0, cut, x);
    for i in 0..MORE {
        piece(cut, cut + 2.0, x + cut + 2.0 * i as f32);
    }
    piece(cut, width, x + cut + 2.0 * MORE as f32);
}

/// By how much [`widened`] makes a picture wider.
const WIDENED: f32 = 50.0;

/// A picture made wider by laying its right part, from `from` on, beside the left one, which goes to `cut`.
fn joined(brush: &mut Brush, picture: u16, [cut, from]: [f32; 2], [left, right, y]: [f32; 3]) {
    let [width, height] = brush.size(picture);
    brush.part(picture, [0.0, 0.0, cut, height], [left, y, cut, height], Mirror::NONE);
    brush.part(picture, [from, 0.0, width, height], [right, y, width - from, height], Mirror::NONE);
}

/// The arm from above that carries a question and the board of the teams, and the plate for the title. The numbers are places on the
/// sheet.
struct Frame {
    arms: [u16; 2],
    /// Six, one for each way it turns.
    plate: u16,
    lid: u16,
    bars: [u16; 2],
}

impl Frame {
    fn draw_lid(&self, brush: &mut Brush) {
        let height = brush.size(self.lid)[1];
        const PLACE: [f32; 2] = [325.0, 98.0];
        if brush.beside() > 0.0 {
            // The original's screen ends before it does. Here its other end is seen, too: the same as the left one.
            // The lid leans a little, and what is below its edge is the pipe.
            const END: f32 = 40.0;
            const EDGE: f32 = 49.0;
            const LOWER: f32 = 2.0;
            let right = PLACE[0] + brush.size(self.lid)[0] + WIDENED;
            brush.part(self.lid, [0.0, 0.0, END, EDGE], [right, PLACE[1] + LOWER, END, EDGE], Mirror::SIDEWAYS);
        }
        widened(brush, self.lid, 170.0, [0.0, height], PLACE);
    }

    fn draw_bars(&self, brush: &mut Brush) {
        let [upright, hook] = self.bars;
        let [width, height] = brush.size(upright);
        for ([left, top, bottom], x, y) in [([0.0, 0.0, 160.0], 269.0, 130.0), ([35.0, 0.0, height], 316.0, 130.0), ([0.0, 100.0, 160.0], 269.0, 290.0)] {
            brush.part(upright, [left, top, width, bottom], [x, y, width - left, bottom - top], Mirror::NONE);
        }
        let width = brush.size(hook)[0];
        // Its first two rows go on up to the edge of the screen.
        for (y, height) in [(72, 39.0)].into_iter().chain((0..74).step_by(2).map(|y| (y, 2.0))) {
            brush.part(hook, [0.0, 0.0, width, height], [615.0, y as f32, width, height], Mirror::NONE);
        }
    }

    fn draw_plate(&self, brush: &mut Brush, turned: usize) {
        let plate = self.plate + turned as u16;
        brush.put(self.arms[0], [55.0, 0.0]);
        brush.put(self.arms[1], [460.0, 0.0]);
        let height = brush.size(plate)[1];
        /// Edge on it is so much narrower.
        const EDGE_ON: usize = 3;
        let top = if turned == EDGE_ON { 24.0 } else { 16.0 };
        widened(brush, plate, 200.0, [0.0, height], [98.0, top]);
    }
}

/// Texts of pages that hang on such an arm are shifted by this.
const HANGING: [i32; 2] = [-WIDER, 0];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_moves() {
        let shown = [0, 1, 10, 11, 12, 16, 17].map(|pass: u32| in_turn(&LIGHT, pass));
        assert_eq!(shown, [1, 2, 2, 1, 0, 0, 1]);
        let mut pointer = Pointer::at(0);
        pointer.turn(4, 100);
        pointer.turn(0, 134);
        assert_eq!([134, 151, 168, 900].map(|now| pointer.now(now)), [2, 1, 0, 0]);
    }
}
