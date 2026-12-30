//! The page of the files: eight places in which a squad can be kept, and what is known of the one under the cursor.

use hogs_formats::Files;
use hogs_sim::war::{Condition, War, MEMBERS};

use crate::hud::text::{Letters, Texts};
use crate::pages::entrance::{PageKind, Part};
use crate::pages::menu_text::{on_screen, Font};
use crate::pages::result::letters;
use crate::pages::squad::signs;
use crate::pages::{Brush, Drawing};

use super::{around, click, direction, leaves, wider, with_number, words, Sheet, TextBox, Wanted, ACCEPT, ESCAPE, GLOW};

/// Numbers of the pictures among those of the menus.
const PICTURES: [usize; 18] = [
    0, 216, 217, 218, 219, 220, 221, // background, board, board beside it unfolding
    213, 214, 215, // lamp
    189, 190, 191, 192, 193, 194, // callings
    197, 198, // stripes
];

mod picture {
    pub const BOARD: u16 = 1;
    pub const BESIDE: u16 = 2;
    pub const LAMP: u16 = 7;
    pub const CALLING: u16 = 10;
    pub const STRIPE: u16 = 16;
}

pub const PLACES: usize = 8;

/// What the page shows of a squad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub name: Letters,
    /// Of each living pig.
    pub ranks: [Option<i32>; MEMBERS],
    /// The place of the campaign that comes next, counted from the camp as 0.
    pub place: usize,
}

impl Kept {
    pub fn of(war: &War, texts: &Texts) -> Kept {
        let living = |i: usize| war.members().get(i).filter(|soldier| soldier.condition != Condition::Dead);
        Kept { name: letters(war.squad_name(), texts), ranks: std::array::from_fn(|i| living(i).map(|soldier| soldier.rank)), place: war.place() }
    }
}

pub struct FilesPage {
    pub sheet: Sheet,
    saves: bool,
    places: [Option<Kept>; PLACES],
    line: usize,
}

impl FilesPage {
    /// `saves`: a squad is to be put into one of them. `places`: what lies in each file, nothing where none is or where it cannot be read.
    pub fn load(files: &dyn Files, saves: bool, places: [Option<Kept>; PLACES]) -> Result<FilesPage, String> {
        let first = places.iter().position(Option::is_some);
        let line = if saves { 0 } else { first.unwrap_or(0) };
        Ok(FilesPage { sheet: Sheet::load(files, &PICTURES, PageKind::Files)?, saves, places, line })
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        let [_, down] = direction(pressed);
        if down != 0 {
            self.move_by(down);
        }
        match () {
            // Out of a campaign nobody goes without a question.
            _ if pressed & ESCAPE != 0 && self.saves => Some(Wanted::AskToLeave),
            _ if pressed & ACCEPT != 0 => Some(self.accept()),
            _ => leaves(pressed),
        }
    }

    /// Whoever wants to load passes over the empty places.
    /// `false`: there is nothing to load.
    pub fn point_at(&mut self, number: usize) -> bool {
        let can = self.saves || self.places[number].is_some();
        if can && self.line != number {
            (self.line, self.sheet.moved) = (number, self.sheet.now);
            self.sheet.hear(click::SLIDES);
        }
        can
    }

    pub fn click(&mut self, number: Option<usize>) -> Option<Wanted> {
        number.filter(|&number| self.point_at(number)).and_then(|_| self.press(ACCEPT))
    }

    fn move_by(&mut self, down: i32) {
        self.sheet.moved = self.sheet.now;
        let can_stand = |line: usize| self.saves || self.places[line].is_some();
        let ways = (1..=PLACES as i32).map(|steps| around(self.line, down * steps, PLACES));
        let next = ways.into_iter().find(|&line| can_stand(line));
        self.line = next.unwrap_or(self.line);
    }

    fn accept(&mut self) -> Wanted {
        self.sheet.hear(click::ACCEPTED);
        match () {
            _ if self.saves => Wanted::Save(self.line),
            _ if self.places[self.line].is_some() => Wanted::Load(self.line),
            // Only if there is no file at all.
            _ => Wanted::Back,
        }
    }

    pub fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        self.sheet.go_on(milliseconds);
        self.sheet.page(window, |brush| {
            self.sheet.move_to(brush, Part::Board);
            if self.sheet.has_words() {
                self.write_lines(brush, texts);
            }
            self.draw_lamps(brush);
            brush.put(picture::BOARD, [0.0, 43.0]);
            brush.put(picture::BESIDE + self.sheet.entrance.picture(Part::Board).min(4) as u16, [474.0, 73.0]);
        })
    }

    fn write_lines(&self, brush: &mut Brush, texts: &Texts) {
        const PAGE: [i32; 2] = [0, 1];
        const TITLE: TextBox = wider([214, 96, 250]);
        const ROWS: [i32; PLACES] = [193, 247, 302, 363, 420, 475, 529, 590];
        const EMPTY: &[u8] = b"---";
        let title = if self.saves { 0x4f } else { 0x2d };
        self.sheet.write(brush, Font::Small, words(texts, title), TITLE, PAGE);
        if let Some(kept) = self.places[self.line].as_ref().filter(|_| self.sheet.entrance.picture(Part::Board) >= 4) {
            self.draw_kept(brush, kept, texts);
        }
        for (number, (place, y)) in self.places.iter().zip(ROWS).enumerate() {
            let name = place.as_ref().map_or_else(|| EMPTY.to_vec(), |kept| kept.name.clone());
            self.sheet.write(brush, Font::Small, name, wider([200, y, 270]), PAGE);
            self.sheet.spot(brush, number, [130, y, 500], PAGE, 32.0);
        }
    }

    /// Beside the list: stripes and callings of the pigs, and which mission is next. Who fell leaves a gap, and so does a recruit.
    fn draw_kept(&self, brush: &mut Brush, kept: &Kept, texts: &Texts) {
        const MISSION: i32 = 0xf8;
        const TOP: usize = 110;
        const APART: usize = 29;
        for (i, rank) in kept.ranks.iter().enumerate() {
            let Some((calling, stripes)) = rank.map(signs) else { continue };
            let y = (TOP + APART * i) as f32;
            let has_stripes = stripes > 0;
            if has_stripes {
                brush.put(picture::STRIPE + stripes - 1, [527.0, y]);
            }
            if let Some(calling) = calling {
                brush.put(picture::CALLING + calling, [if has_stripes { 499.0 } else { 513.0 }, y]);
            }
        }
        self.sheet.write_from(brush, Font::Small, with_number(texts, MISSION, kept.place), on_screen([801, 600]));
    }

    fn draw_lamps(&self, brush: &mut Brush) {
        /// While the page goes, all are the same.
        const FAINT: u16 = 1;
        for line in 0..PLACES {
            let light = if self.sheet.entrance.is_leaving() { FAINT } else { self.sheet.light(&GLOW, line == self.line) };
            // Two of the lines on the board stand a little higher.
            let higher = if line == 2 || line == 6 { 2.0 } else { 0.0 };
            let y = (143.0 - higher + 33.5 * line as f32 - 39.0).trunc();
            brush.put(picture::LAMP + light, [385.0, y]);
        }
    }
}
