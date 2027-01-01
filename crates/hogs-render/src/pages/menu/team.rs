//! The choice of the team with which a campaign begins. Beside the list a pig shows its uniform, see [`Stand`].

use hogs_formats::Files;
use hogs_sim::war::NATIONS;

use crate::hud::list::Mirror;
use crate::hud::text::{Letters, Texts};
use crate::pages::entrance::{PageKind, Part};
use crate::pages::menu_text::{on_screen, Font};
use crate::pages::stand::Stand;
use crate::pages::{Brush, Drawing, Order};

use super::{around, click, direction, joined, leaves, widened, wider, words, Frame, Pointer, Sheet, TextBox, Wanted, ACCEPT, BACKGROUND, HANGING, LIGHT};

/// Numbers of the pictures among those of the menus.
pub(super) const PICTURES: [usize; 27] = [
    0, 42, 62, 29, // background, board, wheels, rail
    49, 50, 51, // light
    76, 77, 78, 79, 80, 81, // knob that turns when the band moves
    68, // band
    82, // board of the answers to a question, put away
    54, 55, 56, 57, 58, 59, 60, 61, 43, 52, 53, // arm, its plate turning over
    120, // barrel
];

pub(super) const BAND: u16 = picture::BAND;

mod picture {
    pub const BOARD: u16 = 1;
    pub const WHEELS: u16 = 2;
    pub const RAIL: u16 = 3;
    pub const LIGHT: u16 = 4;
    pub const KNOB: u16 = 7;
    pub const BAND: u16 = 13;
    pub const ANSWERS: u16 = 14;
    pub const BARREL: u16 = 26;
    pub(super) const FRAME: super::Frame = super::Frame { arms: [15, 16], plate: 17, lid: 23, bars: [24, 25] };
}

const TITLE: i32 = 0x18;
const FIRST: i32 = 0x19;
const TITLE_BOX: TextBox = wider([201, 65, 600]);

pub struct TeamPage {
    pub sheet: Sheet,
    nation: usize,
    /// The band goes in steps, five for each line.
    band: Pointer,
}

pub(super) const STEPS: i32 = 5;

impl TeamPage {
    pub fn load(files: &dyn Files) -> Result<TeamPage, String> {
        Ok(TeamPage { sheet: Sheet::load(files, &PICTURES, PageKind::Team)?, nation: 0, band: Pointer::default() })
    }

    /// The one under the cursor, whose clothes the pig beside the list wears.
    pub fn nation(&self) -> usize {
        self.nation
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        let [_, down] = direction(pressed);
        if down != 0 {
            self.turn_to(around(self.nation, down, NATIONS));
        }
        if pressed & ACCEPT != 0 {
            self.sheet.hear(click::ACCEPTED);
            return Some(Wanted::Team(self.nation));
        }
        leaves(pressed)
    }

    /// `stand`: with the pig beside the list. `part`: how much of its pass has gone by.
    pub fn point_at(&mut self, number: usize) {
        if self.nation != number {
            self.turn_to(number);
        }
    }

    fn turn_to(&mut self, nation: usize) {
        (self.nation, self.sheet.moved) = (nation, self.sheet.now);
        self.band.turn(STEPS * nation as i32, self.sheet.now);
        self.sheet.hear(click::SLIDES);
    }

    pub fn draw(&mut self, texts: &Texts, stand: &Stand, part: f32, milliseconds: u32, window: (u32, u32)) -> Drawing {
        self.sheet.go_on(milliseconds);
        let mut brush = Brush::new(&self.sheet.art, window, Order::Down);
        self.draw_all(&mut brush, texts);
        let spots = std::mem::take(&mut brush.spots);
        let mut under = Brush::new(&self.sheet.art, window, Order::Down);
        stand.draw_barrel(&mut under, picture::BARREL, part);
        under.background(BACKGROUND);
        Drawing { under: under.finish(), quads: brush.finish(), light: self.sheet.light_of_flight(window), spots, is_filling: true, ..Drawing::default() }
    }

    fn draw_all(&self, brush: &mut Brush, texts: &Texts) {
        draw_list(brush, &self.sheet, words(texts, TITLE), self.band.now(self.sheet.now), |brush| self.write_names(brush, texts));
    }

    fn write_names(&self, brush: &mut Brush, texts: &Texts) {
        for nation in 0..NATIONS {
            let font = if nation == self.nation && !self.sheet.entrance.is_leaving() { Font::Bright } else { Font::Small };
            self.sheet.write(brush, font, words(texts, FIRST + nation as i32), line_box(nation), HANGING);
            self.sheet.spot(brush, nation, line_box(nation), HANGING, 23.0);
        }
    }
}

/// The box of a line.
pub(super) fn line_box(line: usize) -> TextBox {
    /// One more than there are nations: the page of several players has room for it.
    const ROWS: [i32; NATIONS + 1] = [369, 407, 447, 489, 527, 567, 607];
    wider([687, ROWS[line], 180])
}

/// A list with a band over one of its lines, on the rail by which it comes, and the plate with the title.
pub(super) fn draw_list(brush: &mut Brush, sheet: &Sheet, title: Letters, step: i32, write: impl FnOnce(&mut Brush)) {
    sheet.move_to(brush, Part::Board);
    picture::FRAME.draw_lid(brush);
    brush.put(picture::ANSWERS, [237.0, 345.0]);
    picture::FRAME.draw_bars(brush);
    sheet.move_to(brush, Part::Pointer);
    draw_band(brush, sheet, step);
    sheet.move_to(brush, Part::Lines);
    write(brush);
    sheet.move_to(brush, Part::Column);
    draw_board(brush);
    sheet.move_to(brush, Part::Pipe);
    draw_rail(brush);
    sheet.move_to(brush, Part::Title);
    sheet.write_title(brush, Font::Large, title, TITLE_BOX, HANGING);
    picture::FRAME.draw_plate(brush, sheet.entrance.picture(Part::Title));
}

fn draw_band(brush: &mut Brush, sheet: &Sheet, step: i32) {
    const HIGH: i32 = 4;
    let y = (2 * on_screen([0, HIGH * step])[1]) as f32;
    brush.put(picture::LIGHT + sheet.light(&LIGHT, true), [537.0, y + 202.0]);
    brush.put(picture::KNOB + (step % 6) as u16, [298.0, y + 170.0]);
    joined(brush, picture::BAND, [90.0, 30.0], [362.0, 422.0, y + 186.0]);
}

fn draw_board(brush: &mut Brush) {
    let [width, height] = brush.size(picture::BOARD);
    for y in (450..550).step_by(4) {
        brush.part(picture::BOARD, [0.0, 290.0, width, 294.0], [335.0, y as f32, width, 4.0], Mirror::NONE);
    }
    brush.put(picture::WHEELS, [553.0, 180.0]);
    widened(brush, picture::BOARD, 128.0, [0.0, height], [335.0, 160.0]);
}

/// The toothed rail at the right edge stands on its head here.
fn draw_rail(brush: &mut Brush) {
    const LONGER: f32 = 101.0;
    let [width, height] = brush.size(picture::RAIL);
    let place = [651.0 - width, 742.0 - LONGER - height, width, height + LONGER];
    brush.part(picture::RAIL, [2.0, 2.0, width, height], place, Mirror { sideways: true, upside_down: true });
}
