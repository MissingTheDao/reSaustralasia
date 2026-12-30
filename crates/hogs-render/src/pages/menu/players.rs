//! Who plays when several sit at one PC: a list with four places, and beside it a sign for each that is taken.

use hogs_formats::Files;
use hogs_sim::several::{can_begin, Place, PLACES};

use crate::hud::list::{Mirror, WHITE};
use crate::hud::text::Texts;
use crate::pages::entrance::{PageKind, Slide};
use crate::pages::menu_text::Font;
use crate::pages::{Brush, Drawing};

use crate::pages::from_beside;
use super::{a_pass_before, around, click, direction, leaves, team, with_number, words, Pointer, Sheet, Wanted, ACCEPT, HANGING};

/// Numbers of the pictures of the signs among those of the menus. They come behind those of the choice of the team.
const SIGNS: [usize; 3] = [89, 90, 91];

const CHIP: u16 = team::PICTURES.len() as u16;
const PAD: u16 = CHIP + 1;
const FRAME: u16 = CHIP + 2;

/// The menus' texts for person, computer and nobody.
const NAMES: i32 = 0x14a;

/// The two lines below the places.
const READY: usize = PLACES;
const NETWORK: usize = PLACES + 1;

/// Beside a place: what sits there. It goes away to the left before another one comes.
#[derive(Clone, Copy)]
struct Sign {
    picture: u16,
    way: Slide,
    was: i32,
}

impl Sign {
    const AWAY: i32 = -250;

    fn new() -> Sign {
        Sign { picture: CHIP, way: Slide::new(Sign::AWAY), was: Sign::AWAY }
    }

    fn step(&mut self, place: Place, is_leaving: bool) {
        const FAR_AWAY: i32 = -300;
        const SPRING: [i32; 3] = [6, 15, 10];
        let wanted = match place {
            Place::Person => Some(PAD),
            Place::Computer => Some(CHIP),
            Place::Nobody => None,
        };
        self.was = self.way.at;
        match wanted {
            _ if is_leaving => self.way.swing(FAR_AWAY, SPRING),
            Some(picture) if picture == self.picture => self.way.swing(0, SPRING),
            Some(picture) if self.way.at <= Sign::AWAY => self.picture = picture,
            _ => self.way.swing(Sign::AWAY, SPRING),
        }
    }
}

pub struct PlayersPage {
    pub sheet: Sheet,
    places: [Place; PLACES],
    line: usize,
    band: Pointer,
    signs: [Sign; PLACES],
    /// By which the signs swing, of [`STEPS`].
    course: i32,
}

const STEPS: i32 = 4096;

impl PlayersPage {
    /// `places`: as they were left, and at first [`hogs_sim::several::AT_FIRST`].
    pub fn load(files: &dyn Files, places: [Place; PLACES]) -> Result<PlayersPage, String> {
        let numbers = [&team::PICTURES[..], &SIGNS].concat();
        Ok(PlayersPage::with(Sheet::load(files, &numbers, PageKind::Team)?, places))
    }

    fn with(sheet: Sheet, places: [Place; PLACES]) -> PlayersPage {
        PlayersPage { sheet, places, line: READY, band: Pointer::default(), signs: [Sign::new(); PLACES], course: 0 }
    }

    pub fn places(&self) -> &[Place; PLACES] {
        &self.places
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        let [aside, down] = direction(pressed);
        if down != 0 {
            self.line = around(self.line, down, NETWORK + 1);
            self.point();
            self.sheet.hear(click::SLIDES);
        }
        if aside != 0 {
            self.change(aside);
        }
        if pressed & ACCEPT != 0 { self.accept() } else { leaves(pressed) }
    }

    pub fn click(&mut self, number: Option<usize>) -> Option<Wanted> {
        number.and_then(|_| self.press(ACCEPT))
    }

    pub fn point_at(&mut self, number: usize) {
        if self.line != number {
            self.line = number;
            self.point();
            self.sheet.hear(click::SLIDES);
        }
    }

    fn point(&mut self) {
        self.sheet.moved = self.sheet.now;
        self.band.turn(team::STEPS * self.line as i32, self.sheet.now);
    }

    /// It is heard on the last two lines as well.
    fn change(&mut self, by: i32) {
        self.sheet.moved = self.sheet.now;
        self.sheet.clicks.extend([click::TURNS, click::PLACE_CHANGES]);
        if let Some(place) = self.places.get_mut(self.line) {
            *place = place.turned(by);
        }
    }

    fn accept(&mut self) -> Option<Wanted> {
        let is_place = self.line < PLACES;
        if is_place {
            self.change(1);
        }
        let begins = self.line == READY && can_begin(&self.places);
        self.sheet.hear(if is_place || begins { click::ACCEPTED } else { click::REFUSED });
        if begins {
            // Who plays moves up.
            self.places.sort_by_key(|&place| place == Place::Nobody);
        }
        begins.then_some(Wanted::Seated)
    }

    pub fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        if self.sheet.passes.is_none() {
            (self.line, self.signs, self.band, self.course) = (READY, [Sign::new(); PLACES], Pointer::at(0), 0);
            self.sheet.now = a_pass_before(milliseconds);
            self.point();
        }
        for _ in 0..self.sheet.go_on(milliseconds) {
            self.step();
        }
        self.sheet.page(window, |brush| {
            let step = self.band.now(self.sheet.now);
            team::draw_list(brush, &self.sheet, words(texts, 0x3b), step, |brush| self.write_lines(brush, texts));
            self.draw_signs(brush);
        })
    }

    fn step(&mut self) {
        const EACH: i32 = 70;
        let is_leaving = self.sheet.entrance.is_leaving();
        for (sign, &place) in self.signs.iter_mut().zip(&self.places) {
            sign.step(place, is_leaving);
        }
        if !is_leaving {
            self.course = (self.course + EACH) % STEPS;
        }
    }

    fn write_lines(&self, brush: &mut Brush, texts: &Texts) {
        let mut counted = [0; 2];
        for line in 0..=NETWORK {
            let is_dark = if line < PLACES { self.line == NETWORK } else { !can_begin(&self.places) };
            let font = match () {
                _ if is_dark => Font::Dark,
                _ if line == self.line && !self.sheet.entrance.is_leaving() => Font::Bright,
                _ => Font::Small,
            };
            let letters = match self.places.get(line) {
                Some(Place::Nobody) => words(texts, NAMES + Place::Nobody as i32),
                // Persons and computers are counted, each by themselves.
                Some(&place) => {
                    counted[place as usize] += 1;
                    with_number(texts, NAMES + place as i32, counted[place as usize])
                }
                None => words(texts, 0x40 + (line - READY) as i32),
            };
            self.sheet.write(brush, font, letters, team::line_box(line), HANGING);
            self.sheet.spot(brush, line, team::line_box(line), HANGING, 23.0);
        }
    }

    /// They turn a little to and fro in their frames, whose arms come from the edge of the screen.
    fn draw_signs(&self, brush: &mut Brush) {
        const WIDE: i32 = 30;
        // Everything is counted in whole parts of 4096, and the places are whole pixels.
        let turned = |angle: i32| {
            let (sine, cosine) = (f64::from(angle) * std::f64::consts::TAU / f64::from(STEPS)).sin_cos();
            [sine, cosine].map(|part| (part * f64::from(STEPS)) as i32)
        };
        let [swing, _] = turned(self.course);
        let [nod, width] = turned(swing / 8);
        // Whole pixels are counted twice and taken off again, so that hardly anything is left of the nod: a fault of the original.
        let nod = (nod * 12 / STEPS % 2) as f32;
        let width = width * WIDE / STEPS;
        let (left, wider) = ((124 - width / 2) as f32, (width - WIDE) as f32);
        for (sign, i) in self.signs.iter().zip(0u8..) {
            let x = sign.was as f32 + (sign.way.at - sign.was) as f32 * self.sheet.part;
            let beside = brush.beside();
            brush.moved([from_beside(x, -Sign::AWAY as f32, beside), 78.0 * f32::from(i)]);
            let [right, bottom] = brush.size(sign.picture);
            // Without its first two rows and columns.
            brush.part(sign.picture, [2.0, 2.0, right, bottom], [left, 128.0 + nod, right + wider, bottom], Mirror::NONE);
            brush.put(FRAME, [8.0, 114.0]);
            let height = brush.size(FRAME)[1];
            if beside > 0.0 {
                // Its two rods go on to the edge of the window. The original only squeezes the whole frame into what is left of its screen.
                const RODS: [f32; 2] = [44.0, 48.0];
                brush.part(FRAME, [RODS[0], 0.0, RODS[1], height], [-beside - 2.0, 114.0, beside + 12.0, height], Mirror::NONE);
            } else {
                brush.stretched(FRAME, [-32.0, 114.0, 40.0, height], WHITE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::several::AT_FIRST;
    use hogs_sim::stage::keys;

    #[test]
    fn a_place_changes_and_two_have_to_play() {
        let mut page = PlayersPage::with(Sheet::for_tests(team::PICTURES.len() + SIGNS.len(), PageKind::Team), AT_FIRST);
        assert_eq!(page.press(keys::ACTION), Some(Wanted::Seated));
        for key in [keys::FORWARD, keys::LEFT, keys::FORWARD, keys::ACTION, keys::FORWARD, keys::RIGHT, keys::FORWARD, keys::ACTION] {
            assert_eq!(page.press(key), None);
        }
        assert_eq!((page.line, page.places), (0, [Place::Computer, Place::Computer, Place::Nobody, Place::Computer]));
        page.press(keys::FORWARD);
        page.press(keys::FORWARD);
        page.sheet.clicks.clear();
        assert_eq!((page.line, page.press(keys::ACTION), &page.sheet.clicks[..]), (READY, None, &[click::REFUSED][..]));
    }
}
