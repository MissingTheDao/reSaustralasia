//! The page of the squad between two missions: eight pigs, their ranks, what the one under the cursor has done, and the points with
//! which they are promoted. How its pieces come and go, and the pig in the middle, are in [`super::motion`].

use hogs_formats::Files;
use hogs_sim::campaign::CAMPAIGN;
use hogs_sim::war::{steps, War, FIGHTERS, MEMBERS};

use crate::hud::art::{Art, Source};
use crate::hud::list::Mirror;
use crate::hud::text::Texts;

use super::help::Topic;
use super::menu_text::{on_screen, Font, MenuFonts, Piece};
use super::entrance::{Part, PASS};
use super::flight;
use super::motion::Motion;
use super::result::letters;
use super::{Brush, Drawing, Order};

/// Numbers of the pictures among those of the menus.
const PICTURES: [usize; 49] = [
    0, 112, 106, 119, 99, 129, 187, // background, board, name board, profile, options, submenu, behind a face
    92, 93, 94, // lamp
    100, 101, 102, 103, 104, 105, // pointer
    130, 131, 132, // pointer of the submenu
    201, 202, // arrows: enough points
    205, 203, 204, // points, battles, kills
    189, 190, 191, 192, 193, 194, // callings
    197, 198, 200, // stripes, and what is behind the signs
    179, 180, 181, 182, 183, 184, 185, // uniforms, as the menus count the nations
    143, 147, 151, 155, 159, 163, 167, 171, 175, // faces
];
/// The faces have four pictures each. Under the cursor they go to the last one, and back to the first when it leaves.
const FACING: [usize; 9] = [146, 150, 154, 158, 162, 166, 170, 174, 178];

/// The barrel, the title turning over, and the board unfolding.
const MOVING: [usize; 12] = [120, 107, 108, 109, 110, 111, 113, 114, 115, 116, 117, 118];

/// Pictures by their places on the sheet.
mod picture {
    pub const BACKGROUND: u16 = 0;
    pub const BOARD: u16 = 1;
    pub const NAME_BOARD: u16 = 2;
    pub const PROFILE: u16 = 3;
    pub const OPTIONS: u16 = 4;
    pub const SUBMENU: u16 = 5;
    pub const BEHIND: u16 = 6;
    pub const LAMP: u16 = 7;
    pub const POINTER: u16 = 10;
    pub const MARK: u16 = 16;
    pub const ARROW: u16 = 19;
    pub const POINTS: u16 = 21;
    pub const BATTLES: u16 = 22;
    pub const KILLS: u16 = 23;
    pub const CALLING: u16 = 24;
    pub const STRIPE: u16 = 30;
    pub const DARK: u16 = 32;
    pub const UNIFORM: u16 = 33;
    pub const FACE: u16 = 40;
    pub const FACING: u16 = 49;
    pub const BARREL: u16 = FACING + 9;
    pub const TITLE: u16 = BARREL + 1;
    pub const FOLDED: u16 = TITLE + 5;
    pub const FLIGHT: u16 = FOLDED + 6;
    pub const LETTERS: u16 = FLIGHT + 4;
}

/// Numbers of the menus' texts.
mod text {
    pub const BEGIN: i32 = 0x32;
    pub const PROMOTE: i32 = 0x47;
    pub const SWAP: i32 = 0x48;
    pub const RENAME: i32 = 0x49;
    pub const CALLING: i32 = 0x5a;
    pub const NEXT_MISSION: i32 = 0xf7;
    pub const MAPS: i32 = 0xf9;
    pub const PROMOTION_COSTS: i32 = 0x1d2;
    pub const RANKS: i32 = 0x1d3;
}

/// What the cursor stands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Go to the next mission, or keep the campaign in a file.
    Begin,
    Save,
    Pig(usize),
}

/// The three things that can be done with a pig.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    Promote,
    Swap,
    Rename,
}

pub const DEEDS: [Deed; 3] = [Deed::Promote, Deed::Swap, Deed::Rename];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open {
    Nothing,
    /// The submenu for the pig under the cursor, with the line that is chosen.
    Deeds(usize),
    /// Its first rank has to be chosen, one of the four ways [`steps`] gives.
    Calling(usize),
}

/// Where the player is on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub place: Place,
    pub open: Open,
    /// This pig waits for the one it is to change places with.
    pub swaps: Option<usize>,
    /// The rows at which the pointers to the left and to the right column stand.
    rows: [usize; 2],
}

impl Default for Cursor {
    fn default() -> Self {
        Cursor { place: Place::Begin, open: Open::Nothing, swaps: None, rows: [2, 2] }
    }
}

/// What the page wants done. The caller does it to the [`War`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Begin,
    Save,
    /// By one of the ways up from its rank.
    Promote { pig: usize, way: usize },
    Swap(usize, usize),
    Rename(usize),
    /// Not enough points: only a sound.
    Refused,
    /// Back to the main menu, after a question.
    Leave,
}

/// Numbers for a mouse. The pigs come first.
const DEED: usize = 20;
const BEGIN: usize = 30;
const SAVE: usize = 31;
const CALLING: usize = 40;

const ROWS: usize = 5;
/// Rows of the right column with pigs. Below them are the two buttons.
const WAITING_ROWS: usize = MEMBERS - FIGHTERS;

impl Cursor {
    pub fn on(place: Place) -> Cursor {
        let mut cursor = Cursor { place, ..Cursor::default() };
        cursor.point();
        cursor
    }

    /// Column and row of what the cursor stands on.
    fn spot(place: Place) -> [usize; 2] {
        match place {
            Place::Pig(pig) => [pig / ROWS, pig % ROWS],
            Place::Begin => [1, WAITING_ROWS],
            Place::Save => [1, WAITING_ROWS + 1],
        }
    }

    fn point(&mut self) {
        if let (Place::Pig(_), [column, row]) = (self.place, Cursor::spot(self.place)) {
            self.rows[column] = row;
        }
    }

    /// To the side and down, each -1, 0 or 1.
    pub fn move_by(&mut self, aside: i32, down: i32) {
        let around = |value: usize, count: usize| (value as i32 + down).rem_euclid(count as i32) as usize;
        match self.open {
            Open::Nothing => {
                let [column, row] = Cursor::spot(self.place);
                let to = |value: usize, by: i32, most: usize| (value as i32 + by).clamp(0, most as i32) as usize;
                // Nobody goes aside and down at once.
                let (column, row) = if aside != 0 && down == 0 { (to(column, aside, 1), row) } else { (column, to(row, down, ROWS - 1)) };
                self.place = match (column, row) {
                    (1, WAITING_ROWS) => Place::Begin,
                    (1, row) if row > WAITING_ROWS => Place::Save,
                    (column, row) => Place::Pig(column * ROWS + row),
                };
                self.point();
            }
            Open::Deeds(line) => self.open = Open::Deeds(around(line, DEEDS.len())),
            // The callings lie side by side.
            Open::Calling(way) => {
                let count = steps(0).len() as i32;
                self.open = Open::Calling((way as i32 + aside).rem_euclid(count) as usize);
            }
        }
    }

    /// The key for "yes".
    /// A mouse is there: a pig, one of the two buttons, one of the deeds or callings. `false`: that cannot be chosen now.
    pub fn point_at(&mut self, number: usize) -> bool {
        match (number, self.open) {
            (BEGIN, Open::Nothing) => self.place = Place::Begin,
            (SAVE, Open::Nothing) => self.place = Place::Save,
            (pig, Open::Nothing) if pig < MEMBERS => self.place = Place::Pig(pig),
            (DEED..BEGIN, Open::Deeds(_)) => self.open = Open::Deeds((number - DEED).min(DEEDS.len() - 1)),
            (CALLING.., Open::Calling(_)) => self.open = Open::Calling(number - CALLING),
            _ => return false,
        }
        if self.open == Open::Nothing {
            self.point();
        }
        true
    }

    pub fn accept(&mut self, war: &War) -> Option<Wanted> {
        let pig = match self.place {
            Place::Begin => return Some(Wanted::Begin),
            Place::Save => return Some(Wanted::Save),
            Place::Pig(pig) => pig,
        };
        match (self.open, self.swaps) {
            (Open::Nothing, Some(other)) => {
                self.swaps = None;
                Some(Wanted::Swap(other, pig))
            }
            (Open::Nothing, None) => {
                self.open = Open::Deeds(0);
                None
            }
            (Open::Deeds(line), _) => self.do_deed(DEEDS[line.min(DEEDS.len() - 1)], pig, war),
            (Open::Calling(way), _) => {
                self.open = Open::Nothing;
                Some(Wanted::Promote { pig, way })
            }
        }
    }

    fn do_deed(&mut self, deed: Deed, pig: usize, war: &War) -> Option<Wanted> {
        self.open = Open::Nothing;
        match deed {
            Deed::Swap => {
                self.swaps = Some(pig);
                None
            }
            Deed::Rename => Some(Wanted::Rename(pig)),
            Deed::Promote if !war.can_promote(pig) => {
                self.open = Open::Deeds(0);
                // Who has no way up is not even refused.
                let has_step = war.members().get(pig).is_some_and(|soldier| !steps(soldier.rank).is_empty());
                has_step.then_some(Wanted::Refused)
            }
            Deed::Promote if war.members()[pig].rank == 0 => {
                self.open = Open::Calling(0);
                None
            }
            Deed::Promote => Some(Wanted::Promote { pig, way: 0 }),
        }
    }

    pub fn topic(&self) -> Topic {
        match self.open {
            Open::Calling(_) => Topic::CALLING,
            _ if self.swaps.is_some() => Topic::SWAP,
            _ => Topic::SQUAD,
        }
    }

    /// The key for "back".
    pub fn go_back(&mut self) -> Option<Wanted> {
        match self.open {
            Open::Nothing if self.swaps.take().is_some() => None,
            Open::Nothing => Some(Wanted::Leave),
            Open::Deeds(_) | Open::Calling(_) => {
                self.open = Open::Nothing;
                None
            }
        }
    }
}

pub struct SquadPage {
    pub art: Art,
    fonts: MenuFonts,
}

/// Boxes of texts that stand in the menus' tables are all made wider by this, 80 of 1024.
const WIDER: i32 = 50;

/// The menus count pictures; all that blinks goes by them.
fn tick(milliseconds: u32) -> u32 {
    (milliseconds as f32 / PASS) as u32
}

/// The lamp beside what is chosen: half, bright, half, dark.
fn lamp(milliseconds: u32) -> u16 {
    match tick(milliseconds) % 11 {
        0 | 1 | 8 | 9 => 1,
        2..=7 => 2,
        _ => 0,
    }
}

/// The signs of a rank: its calling, and how many stripes.
pub(super) fn signs(rank: i32) -> (Option<u16>, u16) {
    const HEAVY: u16 = 0;
    const SPY: u16 = 1;
    const ENGINEER: u16 = 2;
    const MEDIC: u16 = 3;
    const COMMANDO: u16 = 4;
    const HERO: u16 = 5;
    let stripes = |first: i32| (rank - first) as u16;
    match rank {
        1..=3 => (Some(HEAVY), stripes(1)),
        4 => (Some(COMMANDO), 0),
        5..=7 => (Some(ENGINEER), stripes(5)),
        8..=10 => (Some(SPY), stripes(8)),
        11..=13 => (Some(MEDIC), stripes(11)),
        14..=16 => (Some(HERO), 0),
        _ => (None, 0),
    }
}

impl SquadPage {
    pub fn load(files: &dyn Files) -> Result<SquadPage, String> {
        let numbers = [&PICTURES[..], &FACING, &MOVING].concat();
        let sources: Vec<Source> = [Source::Menu(&numbers), Source::Textures(flight::PICTURES)].into_iter().chain(MenuFonts::SOURCES).collect();
        Ok(SquadPage { art: Art::of_page(files, &sources)?, fonts: MenuFonts::load(files, picture::LETTERS)? })
    }

    /// Only what lies under everything, before the boards come.
    pub fn draw_empty(&self, window: (u32, u32)) -> Drawing {
        let mut under = Brush::new(&self.art, window, Order::Down);
        under.background(picture::BACKGROUND);
        Drawing { under: under.finish(), is_filling: true, ..Drawing::default() }
    }

    /// `motion` has to be where the page is at that moment.
    pub fn draw(&self, war: &War, cursor: &Cursor, motion: &Motion, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        let points = motion.points(war);
        let mut brush = Brush::new(&self.art, window, Order::Down);
        // What is named first lies on top.
        if let (Open::Deeds(line), Some(by)) = (motion.open(), motion.shift_over(Part::Board)) {
            brush.moved(by);
            self.draw_deeds(&mut brush, war, cursor, line, texts, milliseconds);
        }
        let is_calling = matches!(motion.open(), Open::Calling(_));
        if let (Open::Calling(way), Some(_)) = (motion.open(), motion.shift_over(Part::Words)) {
            brush.moved([0.0; 2]);
            self.draw_callings(&mut brush, way, texts, milliseconds);
        }
        let has_words = motion.shift(Part::Words).is_some();
        if let Some(by) = motion.shift(Part::Portraits) {
            draw_pointers(&mut brush, cursor, by[0], milliseconds);
        }
        self.draw_title(&mut brush, war, motion, texts);
        if let Some(by) = motion.shift(Part::Profile).filter(|_| has_words && !is_calling) {
            brush.moved(by);
            self.draw_profile(&mut brush, war, cursor, points, texts);
        }
        if has_words {
            self.draw_names(&mut brush, war, cursor, motion, texts);
        }
        if let Some([x, _]) = motion.shift(Part::Portraits) {
            for pig in 0..MEMBERS {
                brush.moved([if pig < FIGHTERS { x } else { -x }, 0.0]);
                draw_portrait(&mut brush, war, cursor, pig, milliseconds);
            }
        }
        for pig in 0..MEMBERS {
            draw_signs(&mut brush, war, pig, points, motion);
        }
        self.draw_boards(&mut brush, cursor, motion, milliseconds);
        let spots = std::mem::take(&mut brush.spots);
        let mut under = Brush::new(&self.art, window, Order::Down);
        motion.draw_barrel(&mut under, picture::BARREL);
        under.background(picture::BACKGROUND);
        let mut light = Brush::new(&self.art, window, Order::Up);
        motion.draw_flight(&mut light, picture::FLIGHT);
        Drawing { under: under.finish(), quads: brush.finish(), light: light.finish(), spots, is_filling: true, ..Drawing::default() }
    }

    /// The board with the name turns over when it comes, and its words with it.
    fn draw_title(&self, brush: &mut Brush, war: &War, motion: &Motion, texts: &Texts) {
        let Some(by) = motion.shift(Part::Title) else { return };
        brush.moved(by);
        let [left, y] = on_screen([323, 52]);
        self.fonts.write_pressed(brush, Font::Large, &[Piece::Letters(letters(war.squad_name(), texts))], [left, y], 200 + WIDER, |height| motion.page().title_words(height));
    }

    fn line_of(&self, texts: &Texts, number: i32) -> [Piece; 1] {
        [Piece::Letters(texts.of_menus(number).to_vec())]
    }

    fn draw_names(&self, brush: &mut Brush, war: &War, cursor: &Cursor, motion: &Motion, texts: &Texts) {
        const ROOM: i32 = 250;
        let boards = motion.shift(Part::Portraits);
        for (i, soldier) in war.members().iter().enumerate().filter(|_| boards.is_some()) {
            let [column, row] = [i / ROWS, i % ROWS].map(|number| number as i32);
            let x = boards.map_or(0.0, |[x, _]| x);
            brush.moved([if column == 0 { x } else { -x }, 0.0]);
            let font = if cursor.place == Place::Pig(i) && !matches!(cursor.open, Open::Calling(_)) { Font::Bright } else { Font::Small };
            let at = on_screen([102 + 424 * column, 168 + 125 * row]);
            self.fonts.write(brush, font, &[Piece::Letters(letters(&soldier.name, texts))], at, ROOM);
        }
        const BUTTON_ROOM: i32 = 140 + WIDER;
        let Some(by) = motion.shift(Part::Buttons) else { return };
        brush.moved(by);
        for (line, place) in [(0, Place::Begin), (1, Place::Save)] {
            let font = if cursor.place == place { Font::Bright } else { Font::Small };
            let at = on_screen([696, 623 + 96 * line]);
            self.fonts.write(brush, font, &self.line_of(texts, text::BEGIN + line), at, BUTTON_ROOM);
        }
    }

    /// Points, and below them the pig under the cursor, or the next mission.
    fn draw_profile(&self, brush: &mut Brush, war: &War, cursor: &Cursor, points: i16, texts: &Texts) {
        const ROOM: i32 = 234;
        let [left, top] = on_screen([344, 572]);
        let line = self.fonts.line(Font::Small);
        let number = |number: i32| Piece::Letters(format!(" {number}").into_bytes());
        let mut write = |pieces: &[Piece], y: i32| self.fonts.write(brush, Font::Small, pieces, [left, y], ROOM);
        write(&[Piece::Picture(picture::POINTS), number(points.into())], top + 2);
        let below = top + line + 6;
        let Place::Pig(pig) = cursor.place else {
            write(&self.line_of(texts, text::NEXT_MISSION), below + line);
            return write(&self.line_of(texts, text::MAPS + CAMPAIGN[war.place().min(CAMPAIGN.len() - 1)]), below + 2 * line);
        };
        let soldier = &war.members()[pig];
        write(&[Piece::Letters(letters(&soldier.name, texts))], below + 4);
        write(&self.line_of(texts, text::RANKS + soldier.rank), below + 4 + line);
        let mut y = below + 4 + 2 * line;
        if let Some(step) = steps(soldier.rank).first() {
            let words = Piece::Letters(texts.of_menus(text::PROMOTION_COSTS).to_vec());
            write(&[words, Piece::Picture(picture::POINTS), number(step.price.into())], y + 2);
            y += 2 + line + 2;
        }
        let deeds = [
            Piece::Picture(picture::BATTLES),
            number(soldier.battles.into()),
            Piece::Letters(b"   ".to_vec()),
            Piece::Picture(picture::KILLS),
            number(soldier.kills.into()),
        ];
        write(&deeds, y + 2);
    }

    fn draw_deeds(&self, brush: &mut Brush, war: &War, cursor: &Cursor, line: usize, texts: &Texts, milliseconds: u32) {
        const ROOM: i32 = 156 + WIDER;
        const HALF: u32 = 5;
        let Place::Pig(pig) = cursor.place else { return };
        let words = |number: i32| texts.of_menus(number).to_vec();
        let mut promote = vec![Piece::Letters(words(text::PROMOTE))];
        match war.members().get(pig).and_then(|soldier| steps(soldier.rank).first()) {
            Some(step) => promote.extend([Piece::Letters(b"  ".to_vec()), Piece::Picture(picture::POINTS), Piece::Lower, Piece::Letters(format!(" {}", step.price).into_bytes())]),
            None => promote.push(Piece::Letters(b"   -".to_vec())),
        }
        let lines = [(promote, 611), (vec![Piece::Letters(words(text::SWAP))], 666), (vec![Piece::Letters(words(text::RENAME))], 721)];
        for (pieces, y) in lines {
            self.fonts.write(brush, Font::Small, &pieces, on_screen([412, y]), ROOM);
            let [x, y] = on_screen([412, y]).map(|v| v as f32);
            brush.spot(DEED + (y as usize - 357) / 30, [x, y - 8.0, ROOM as f32, 30.0]);
        }
        let shines = 1 + (tick(milliseconds) / HALF % 2) as u16;
        brush.put(picture::MARK + shines, [230.0, 347.0 + 32.0 * line as f32]);
        const PLACE: [f32; 4] = [180.0, 260.0, 320.0, 245.0];
        brush.part(picture::SUBMENU, [0.0, 0.0, PLACE[2], PLACE[3]], PLACE, Mirror::NONE);
    }

    /// The signs of the four callings; the chosen one blinks, and its name stands above them.
    fn draw_callings(&self, brush: &mut Brush, way: usize, texts: &Texts, milliseconds: u32) {
        const ROOM: i32 = 187 + WIDER;
        const BLINKS: u32 = 5;
        for (i, step) in steps(0).iter().enumerate() {
            brush.spot(CALLING + i, [256.0 + 30.0 * i as f32, 402.0, 30.0, 34.0]);
            let (sign, _) = signs(step.to);
            let is_dark = i == way && (tick(milliseconds) / BLINKS).is_multiple_of(2);
            if let Some(sign) = sign.filter(|_| !is_dark) {
                brush.put(picture::CALLING + sign, [260.0 + 30.0 * i as f32, 408.0]);
            }
        }
        self.fonts.write(brush, Font::Small, &self.line_of(texts, text::CALLING), on_screen([335, 580]), ROOM);
        self.fonts.write(brush, Font::Bright, &self.line_of(texts, text::CALLING + 1 + way as i32), on_screen([335, 638]), ROOM);
    }

    fn draw_boards(&self, brush: &mut Brush, cursor: &Cursor, motion: &Motion, milliseconds: u32) {
        // Two columns of the board are cut off.
        const LEFT: [f32; 2] = [-32.0, -12.0];
        /// Where the right half ends. The folded pictures are narrower than the whole one.
        const RIGHT: [f32; 2] = [672.0, -12.0];
        const MOST: f32 = 298.0;
        let (page, last) = (motion.page(), CUT.len() - 1);
        let picture_of = |number: usize| if number == last { picture::BOARD } else { picture::FOLDED + number as u16 };
        if let Some(by) = motion.shift(Part::Board) {
            brush.moved(by);
            let picture = picture_of(page.picture(Part::Board).min(last));
            let [width, height] = brush.size(picture);
            let width = width.min(MOST);
            let line = brush.line();
            brush.part(picture, [line, 0.0, width, height], [LEFT[0] + line, LEFT[1], width - line, height], Mirror::NONE);
        }
        if let Some(by) = motion.shift(Part::RightBoard) {
            brush.moved(by);
            let number = page.picture(Part::RightBoard).min(last);
            let picture = picture_of(number);
            let [width, height] = brush.size(picture);
            let (width, height) = (width.min(MOST), height - CUT[number]);
            let line = brush.line();
            brush.part(picture, [line, 0.0, width, height], [RIGHT[0] - width, RIGHT[1], width - line, height], Mirror::SIDEWAYS);
            // The edge below it is the upper one, turned over.
            let (edge, bottom) = (EDGE[number] + 20.0, RIGHT[1] + height + EDGE_BELOW[number]);
            let turned = Mirror { sideways: true, upside_down: true };
            brush.part(picture, [line, 0.0, EDGE_WIDTH, edge], [RIGHT[0] - EDGE_WIDTH, bottom - edge, EDGE_WIDTH - line, edge], turned);
        }
        if let Some(by) = motion.shift(Part::Title) {
            brush.moved(by);
            let picture = match page.picture(Part::Title) {
                0 => picture::NAME_BOARD,
                turning => picture::TITLE + turning as u16 - 1,
            };
            brush.put(picture, [120.0, -14.0]);
        }
        const POST: f32 = 20.0;
        let [width, height] = brush.size(picture::OPTIONS);
        if let Some(by) = motion.shift(Part::Buttons) {
            brush.moved(by);
            for (place, y) in [(Place::Save, 393.0), (Place::Begin, 337.0)] {
                let shines = if cursor.place == place { lamp(milliseconds) } else { 0 };
                brush.put(picture::LAMP + shines, [429.0, y + 16.0]);
                brush.put(picture::LAMP + shines, [601.0, y + 16.0]);
                brush.put(picture::OPTIONS, [428.0, y]);
                brush.spot(if place == Place::Save { SAVE } else { BEGIN }, [428.0, y, width, 52.0]);
                // Its foot is drawn once more, much longer.
                brush.part(picture::OPTIONS, [0.0, height - POST, width, height], [428.0, y + 100.0, width, 120.0], Mirror::NONE);
            }
        }
        if let Some(by) = motion.shift(Part::Profile) {
            brush.moved(by);
            brush.put(picture::PROFILE, [232.0, 304.0]);
        }
    }
}

/// For each picture of the board, folded first: how much of the right half is cut off below, how high the edge below it is, less
/// twenty, and how far down that reaches.
const CUT: [f32; 7] = [179.0, 165.0, 169.0, 176.0, 179.0, 179.0, 179.0];
const EDGE: [f32; 7] = [80.0, 80.0, 31.0, 33.0, 38.0, 32.0, 80.0];
const EDGE_BELOW: [f32; 7] = [80.0, 80.0, 30.0, 45.0, 48.0, 48.0, 80.0];
const EDGE_WIDTH: f32 = 120.0;

/// The two pointers with their lamps, which go up and down beside the columns.
fn draw_pointers(brush: &mut Brush, cursor: &Cursor, aside: f32, milliseconds: u32) {
    const ROW: f32 = 74.0;
    const WHEEL: usize = 5;
    let column = match cursor.place {
        Place::Pig(pig) => Some(pig / ROWS),
        _ => None,
    };
    let lamp = |side: usize| picture::LAMP + if column == Some(side) { lamp(milliseconds) } else { 0 };
    let wheel = |side: usize| picture::POINTER + (cursor.rows[side] * WHEEL % 6) as u16;
    let [left, right] = cursor.rows.map(|row| row as f32 * ROW);
    brush.moved([-aside, 0.0]);
    brush.put(lamp(1), [582.0, right + 85.0]);
    brush.put(lamp(1), [501.0, right + 84.0]);
    let [width, height] = brush.size(wheel(1));
    brush.part(wheel(1), [0.0, 0.0, width, height], [672.0 - width, right + 63.0, width, height], Mirror::SIDEWAYS);
    brush.moved([aside, 0.0]);
    brush.put(lamp(0), [111.0, left + 85.0]);
    brush.put(lamp(0), [30.0, left + 85.0]);
    brush.put(wheel(0), [-32.0, left + 64.0]);
}

/// Face, uniform, and what is behind them. One that is to change its place turns round and round.
fn draw_portrait(brush: &mut Brush, war: &War, cursor: &Cursor, pig: usize, milliseconds: u32) {
    const SIZE: [f32; 2] = [64.0, 53.0];
    /// A picture of the original turned it by this much, of 4096; we count sixty pictures a second.
    const TURN: f32 = 100.0 * 60.0 / 1000.0;
    let Some(soldier) = war.members().get(pig) else { return };
    let (column, row) = (pig / ROWS, pig % ROWS);
    let y = (74 * row + 2 * usize::from(row < 4) + usize::from(row < 3)) as f32;
    let across = if cursor.swaps == Some(pig) { (milliseconds as f32 * TURN / 4096.0 * std::f32::consts::TAU).cos() } else { 1.0 };
    let width = SIZE[0] * across.abs();
    let x = 57.0 + 462.0 * column as f32 + (SIZE[0] - width) / 2.0;
    let mirror = if across < 0.0 { Mirror::SIDEWAYS } else { Mirror::NONE };
    let faces = if cursor.place == Place::Pig(pig) { picture::FACING } else { picture::FACE };
    let layers = [(faces + u16::from(soldier.face).min(8), 72.0), (picture::UNIFORM + war.nation() as u16, 75.0), (picture::BEHIND, 74.0)];
    if cursor.open == Open::Nothing {
        brush.spot(pig, [if column == 0 { 57.0 } else { 383.0 }, y + 70.0, 200.0, 60.0]);
    }
    for (picture, below) in layers {
        brush.part(picture, [0.0, 0.0, SIZE[0], SIZE[1]], [x, y + below, width, SIZE[1]], mirror);
    }
}

/// Calling and stripes, and an arrow if the points are enough for the next step.
fn draw_signs(brush: &mut Brush, war: &War, pig: usize, points: i16, motion: &Motion) {
    let Some(soldier) = war.members().get(pig) else { return };
    let (column, row) = (pig / ROWS, pig % ROWS);
    let to_side = |[x, y]: [f32; 2]| [if column == 0 { x } else { -x }, y];
    let Some(signs_by) = motion.shift(Part::Signs) else { return };
    brush.moved(to_side(signs_by));
    let x = |left: f32, right: f32| if column == 0 { left } else { right };
    let y = (74 * row + 2 * usize::from(row < 2) + usize::from(row == 4)) as f32;
    let (calling, stripes) = signs(soldier.rank);
    let has_stripes = stripes > 0;
    let nearer = if has_stripes { 10.0 } else { 0.0 };
    if has_stripes {
        /// Only the end of what is behind the stripes is seen.
        const FROM: f32 = 22.0;
        brush.put(picture::STRIPE + stripes - 1, [x(181.0, 447.0), y + 116.0]);
        let [width, height] = brush.size(picture::DARK);
        brush.part(picture::DARK, [FROM, 0.0, width, height], [x(189.0, 455.0), y + 116.0, width - FROM, height], Mirror::NONE);
    }
    if let Some(calling) = calling {
        brush.put(picture::CALLING + calling, [x(161.0, 427.0) - nearer, y + 116.0]);
    }
    brush.put(picture::DARK, [x(157.0, 423.0) - nearer, y + 116.0]);
    let arrows_by = motion.shift(Part::Arrows).filter(|_| points > 0 && steps(soldier.rank).iter().any(|step| step.price <= points));
    if let Some(by) = arrows_by {
        brush.moved(to_side(by));
        let at = if column == 0 { 203.0 + nearer } else { 406.0 - nearer };
        brush.put(picture::ARROW + column as u16, [at, y + 122.0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::art::Picture;
    use hogs_sim::random::Random;
    use hogs_sim::war::Secrets;

    fn page() -> SquadPage {
        let sizes: Vec<_> = (0..picture::LETTERS + 300).map(|i| (Picture::Page(i), 60, 24)).collect();
        SquadPage { art: Art::for_tests(&sizes), fonts: MenuFonts::for_tests(picture::LETTERS) }
    }

    fn war() -> War {
        War::new(3, &mut Random(1))
    }

    #[test]
    fn every_picture_has_its_place() {
        assert_eq!(PICTURES.len(), usize::from(picture::FACING));
        let at = |place: u16| PICTURES[usize::from(place)];
        assert_eq!([picture::LAMP, picture::POINTER, picture::MARK, picture::ARROW, picture::POINTS].map(at), [92, 100, 130, 201, 205]);
        assert_eq!([picture::CALLING, picture::STRIPE, picture::DARK, picture::UNIFORM, picture::FACE].map(at), [189, 197, 200, 179, 143]);
    }

    #[test]
    fn the_cursor_goes_through_two_columns() {
        let mut cursor = Cursor::default();
        let mut to = |aside, down| {
            cursor.move_by(aside, down);
            cursor.place
        };
        assert_eq!([to(0, -1), to(0, -1), to(-1, 0), to(0, 1), to(0, 1)], [7, 6, 1, 2, 3].map(Place::Pig));
        assert_eq!([to(1, 0), to(0, 1), to(0, 1), to(1, 0)], [Place::Begin, Place::Save, Place::Save, Place::Save]);
        assert_eq!(to(-1, 1), Place::Save, "down counts, and there is nothing below");
        assert_eq!(to(-1, 0), Place::Pig(4));
        assert_eq!(cursor.rows, [4, 1]);
    }

    #[test]
    fn what_can_be_done_with_a_pig() {
        let war = war();
        let mut cursor = Cursor::on(Place::Pig(2));
        assert_eq!((cursor.accept(&war), cursor.open), (None, Open::Deeds(0)));
        assert_eq!((cursor.accept(&war), cursor.open), (Some(Wanted::Refused), Open::Deeds(0)));
        cursor.move_by(0, 1);
        assert_eq!((cursor.accept(&war), cursor.swaps), (None, Some(2)));
        cursor.move_by(0, 1);
        assert_eq!((cursor.accept(&war), cursor.swaps), (Some(Wanted::Swap(2, 3)), None));
        cursor.accept(&war);
        cursor.move_by(0, -1);
        assert_eq!(cursor.accept(&war), Some(Wanted::Rename(3)));
        assert_eq!((cursor.go_back(), Cursor::default().accept(&war)), (Some(Wanted::Leave), Some(Wanted::Begin)));
    }

    #[test]
    fn a_portrait_and_its_background() {
        let page = page();
        let drawing = page.draw(&war(), &Cursor::default(), &Motion::at_rest(), &Texts::default(), 0, (640, 480));
        let sheet = |picture: u16| page.art.place(Picture::Page(picture)).map(|[x, y, ..]| [x as f32, y as f32]).unwrap();
        // The background is drawn first, and the uniform under the face.
        assert_eq!(drawing.under[0].corners[0].from, sheet(picture::BACKGROUND));
        let at = |picture: u16| -> Vec<[f32; 2]> {
            drawing.quads.iter().filter(|quad| quad.corners[0].from == sheet(picture)).map(|quad| quad.corners[0].at).collect()
        };
        let uniforms = at(picture::UNIFORM + 3);
        assert_eq!((uniforms.len(), uniforms[MEMBERS - 1], uniforms[3]), (MEMBERS, [57.0, 78.0], [57.0, 74.0 * 4.0 + 75.0]));
        assert_eq!(at(picture::DARK).len(), MEMBERS);
        assert!(at(picture::ARROW).is_empty() && at(picture::CALLING).is_empty());
    }

    #[test]
    fn the_arrow_needs_enough_points() {
        let page = page();
        let mut war = war();
        let secrets = Secrets { rich: b"", makers: &[1], films: &[2] };
        war.heed_name(&secrets, |_| b"", &mut Random(1));
        let drawing = page.draw(&war, &Cursor::default(), &Motion::at_rest(), &Texts::default(), 0, (640, 480));
        let arrows = |picture: u16| {
            let from = page.art.place(Picture::Page(picture)).map(|[x, y, ..]| [x as f32, y as f32]);
            drawing.quads.iter().filter(|quad| Some(quad.corners[0].from) == from).count()
        };
        assert_eq!([picture::ARROW, picture::ARROW + 1].map(arrows), [5, 3]);
    }

    #[test]
    fn lamps_blink() {
        let row: Vec<u16> = (0..12).map(|tick| lamp((tick as f32 * PASS).ceil() as u32)).collect();
        assert_eq!(row, [1, 1, 2, 2, 2, 2, 2, 2, 1, 1, 0, 1]);
        assert_eq!([0, 1, 3, 4, 7, 10, 13, 16].map(signs), [(None, 0), (Some(0), 0), (Some(0), 2), (Some(4), 0), (Some(2), 2), (Some(1), 2), (Some(3), 2), (Some(5), 0)]);
    }
}
