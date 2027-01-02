//! Who plays when several sit at one PC: a list with four places, and beside it a sign for each that is taken.

use hogs_formats::Files;
use hogs_sim::several::{can_begin, Place, PLACES};

use crate::hud::list::{Colour, Mirror, WHITE};
use crate::hud::text::{Letters, Texts};
use crate::pages::entrance::{PageKind, Part, Slide};
use crate::pages::menu_text::Font;
use crate::pages::{Brush, Drawing};

use crate::pages::from_beside;
use super::{a_pass_before, around, click, TextBox, direction, leaves, team, with_number, words, Pointer, Sheet, Wanted, ACCEPT, BACK, HANGING};

/// Numbers of the pictures of the signs among those of the menus. They come behind those of the choice of the team.
const SIGNS: [usize; 3] = [89, 90, 91];

const CHIP: u16 = team::PICTURES.len() as u16;
const PAD: u16 = CHIP + 1;
const FRAME: u16 = CHIP + 2;
/// Only on the plain page: nobody's sign, a frame with a plus in it.
const EMPTY: u16 = u16::MAX;

/// The menus' texts for person, computer and nobody.
const NAMES: i32 = 0x14a;

/// Below the places on the plain page: whether everybody has a controller of their own.
const OWN: usize = PLACES;

/// What somebody plays with, and which of several of them it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder {
    Keyboard,
    Pad(u8),
}

impl Holder {
    /// Among those of [`Presses`].
    pub fn bit(self) -> u32 {
        match self {
            Holder::Keyboard => 1,
            Holder::Pad(number) => 1u32.checked_shl(number.into()).unwrap_or(0),
        }
    }
}

/// Whose page it is: which of the persons, from 1 on, and with what in the hands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    pub number: usize,
    pub holder: Option<Holder>,
}

/// What every controller has done since the last picture, a bit for each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Presses {
    /// It is plugged in.
    pub there: u32,
    /// A button that takes a place, and the one that gives it back.
    pub takes: u32,
    pub gives: u32,
}

impl Presses {
    fn of(all: u32) -> impl Iterator<Item = Holder> {
        (0..u32::BITS as u8).filter(move |bit| all >> bit & 1 != 0).map(|bit| if bit == 0 { Holder::Keyboard } else { Holder::Pad(bit) })
    }
}

/// The words of the plain page.
#[derive(Clone)]
pub struct Plain {
    /// What turns a place.
    pub turn: Letters,
    /// One controller that goes round, and one for each.
    pub ways: [Letters; 2],
    /// What the choice between the two is about.
    pub choice: Letters,
    /// How one takes a place.
    pub take: Letters,
    /// What the line for the network is for. The shipped game has that line and refuses it.
    pub network: Option<Letters>,
}

/// With what somebody plays: a pad or the keyboard's four keys with arrows, and its number. Nothing yet: a dim pad. `pad`: its picture among those of the page. The pad
/// itself can be moved and narrowed, as if it turned.
pub(super) fn draw_holder(sheet: &Sheet, brush: &mut Brush, pad: u16, holder: Option<Holder>, [left, top]: [f32; 2], [aside, down, wider]: [f32; 3]) {
    const DIM: Colour = [90, 90, 90, 255];
    const STEEL: Colour = [150, 190, 196, 255];
    const SHADE: Colour = [70, 100, 108, 255];
    /// Of the number and of the keys, from the corner of the pad.
    const NUMBER: [i32; 2] = [37, 37];
    const KEYS: [f32; 2] = [-11.0, 9.0];
    let [right, bottom] = brush.size(pad);
    match holder {
        None => brush.tinted(pad, [left + aside, top + down], DIM),
        Some(Holder::Keyboard) => {
            const KEY: f32 = 16.0;
            const GAP: f32 = 3.0;
            for [column, row] in [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [2.0, 1.0]] {
                let [x, y] = [left + KEYS[0] + column * (KEY + GAP), top + KEYS[1] + row * (KEY + GAP)];
                brush.plain([x + 2.0, y + 1.0, KEY - 4.0, KEY - 5.0], STEEL);
                brush.plain([x, y, KEY, KEY], SHADE);
            }
        }
        Some(Holder::Pad(number)) => {
            sheet.write_from(brush, Font::Bright, number.to_string().into_bytes(), [left as i32 + NUMBER[0], top as i32 + NUMBER[1]]);
            brush.part(pad, [2.0, 2.0, right, bottom], [left + aside, top + down, right + wider, bottom], Mirror::NONE);
        }
    }
}

/// On the pages that belong to one player: his number as on the page before, and his controller.
pub(super) fn draw_owner(sheet: &Sheet, brush: &mut Brush, texts: &Texts, pad: u16, owner: Option<Owner>, words: TextBox, sign: [f32; 2]) {
    let Some(owner) = owner else { return };
    sheet.write(brush, Font::Small, with_number(texts, NAMES + Place::Person as i32, owner.number), words, [0; 2]);
    draw_holder(sheet, brush, pad, owner.holder, sign, [0.0; 3]);
}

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

    /// `is_plain`: an empty place has a sign, too.
    fn step(&mut self, place: Place, is_leaving: bool, is_plain: bool) {
        const FAR_AWAY: i32 = -300;
        const SPRING: [i32; 3] = [6, 15, 10];
        let wanted = match place {
            Place::Person => Some(PAD),
            Place::Computer => Some(CHIP),
            Place::Nobody => is_plain.then_some(EMPTY),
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
    /// What turns a place. With it the page is the plain one, on which everything can be seen: all four places have a frame, and the band begins at the first.
    /// The original has nothing of that, and there the band covers the empty place.
    plain: Option<Plain>,
    /// Everybody has a controller of their own.
    pub has_own: bool,
    pub holders: [Option<Holder>; PLACES],
}

const STEPS: i32 = 4096;

impl PlayersPage {
    /// `places`: as they were left, and at first [`hogs_sim::several::AT_FIRST`].
    pub fn load(files: &dyn Files, places: [Place; PLACES], plain: Option<Plain>) -> Result<PlayersPage, String> {
        let numbers = [&team::PICTURES[..], &SIGNS].concat();
        Ok(PlayersPage::with(Sheet::load(files, &numbers, PageKind::Team)?, places, plain))
    }

    fn with(sheet: Sheet, places: [Place; PLACES], plain: Option<Plain>) -> PlayersPage {
        let line = if plain.is_some() { 0 } else { PLACES };
        PlayersPage { sheet, places, line, band: Pointer::default(), signs: [Sign::new(); PLACES], course: 0, plain, has_own: false, holders: [None; PLACES] }
    }

    /// The last two lines.
    fn ready(&self) -> usize {
        PLACES + usize::from(self.plain.is_some())
    }

    fn network(&self) -> usize {
        self.ready() + 1
    }

    fn is_own(&self, line: usize) -> bool {
        self.plain.is_some() && line == OWN
    }

    /// Two at least have to play, and with controllers of their own each has to have one.
    fn can_begin(&self) -> bool {
        let has_all = !self.has_own || self.places.iter().zip(&self.holders).all(|(&place, holder)| place != Place::Person || holder.is_some());
        can_begin(&self.places) && has_all
    }

    pub fn places(&self) -> &[Place; PLACES] {
        &self.places
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        let [aside, down] = direction(pressed);
        if down != 0 {
            self.line = around(self.line, down, self.network() + 1);
            self.point();
            self.sheet.hear(click::SLIDES);
        }
        if aside != 0 {
            self.change(aside);
        }
        if pressed & ACCEPT != 0 { self.accept() } else { leaves(pressed) }
    }

    /// As [`PlayersPage::press`]. With controllers of their own the first button of each takes the next place of a person, and "no" gives it back; only what is
    /// left over is for the page. Whoever has a place already can take a free one as well, by pressing there: two then share.
    pub fn press_by(&mut self, mut pressed: u32, hands: Presses) -> Option<Wanted> {
        if !self.has_own || self.sheet.entrance.is_leaving() {
            return self.press(pressed);
        }
        if hands != Presses::default() {
            for holder in &mut self.holders {
                *holder = holder.filter(|its| its.bit() & hands.there != 0);
            }
        }
        for holder in Presses::of(hands.takes) {
            let is_free = |page: &PlayersPage, line: usize| page.places.get(line) == Some(&Place::Person) && page.holders[line].is_none();
            let next = if self.holders.contains(&Some(holder)) {
                Some(self.line).filter(|&line| pressed & ACCEPT != 0 && is_free(self, line))
            } else {
                (0..PLACES).find(|&line| is_free(self, line))
            };
            if let Some(line) = next {
                self.holders[line] = Some(holder);
                pressed &= !ACCEPT;
                self.sheet.hear(click::ACCEPTED);
            }
        }
        for holder in Presses::of(hands.gives) {
            if let Some(its) = self.holders.iter_mut().rev().find(|its| **its == Some(holder)) {
                *its = None;
                pressed &= !BACK;
                self.sheet.hear(click::PLACE_CHANGES);
            }
        }
        self.press(pressed)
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
            if *place != Place::Person {
                self.holders[self.line] = None;
            }
        } else if self.is_own(self.line) {
            self.has_own = !self.has_own;
        }
    }

    fn accept(&mut self) -> Option<Wanted> {
        if self.line == self.network() && self.plain.as_ref().is_some_and(|plain| plain.network.is_some()) {
            self.sheet.hear(click::ACCEPTED);
            return Some(Wanted::Network);
        }
        let is_place = self.line < PLACES || self.is_own(self.line);
        if is_place {
            self.change(1);
        }
        let begins = self.line == self.ready() && self.can_begin();
        self.sheet.hear(if is_place || begins { click::ACCEPTED } else { click::REFUSED });
        if begins {
            // Who plays moves up.
            let mut seats: Vec<_> = self.places.into_iter().zip(self.holders).collect();
            seats.sort_by_key(|&(place, _)| place == Place::Nobody);
            for (i, seat) in seats.into_iter().enumerate() {
                (self.places[i], self.holders[i]) = seat;
            }
        }
        begins.then_some(Wanted::Seated)
    }

    pub fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        if self.sheet.passes.is_none() {
            (self.line, self.signs, self.band, self.course) = (if self.plain.is_some() { 0 } else { self.ready() }, [Sign::new(); PLACES], Pointer::at(0), 0);
            self.sheet.now = a_pass_before(milliseconds);
            self.point();
        }
        for _ in 0..self.sheet.go_on(milliseconds) {
            self.step();
        }
        self.sheet.page(window, |brush| {
            let step = self.band.now(self.sheet.now);
            self.draw_hint(brush, texts);
            team::draw_list(brush, &self.sheet, words(texts, 0x3b), step, |brush| self.write_lines(brush, texts));
            self.draw_signs(brush);
        })
    }

    fn step(&mut self) {
        const EACH: i32 = 70;
        let is_leaving = self.sheet.entrance.is_leaving();
        for (sign, &place) in self.signs.iter_mut().zip(&self.places) {
            sign.step(place, is_leaving, self.plain.is_some());
        }
        if !is_leaving {
            self.course = (self.course + EACH) % STEPS;
        }
    }

    fn write_lines(&self, brush: &mut Brush, texts: &Texts) {
        let mut counted = [0; 2];
        for line in 0..=self.network() {
            let has_network = line == self.network() && self.plain.as_ref().is_some_and(|plain| plain.network.is_some());
            let is_dark = if line < self.ready() { self.line == self.network() } else { !self.can_begin() && !has_network };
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
                None => match &self.plain {
                    Some(plain) if line == OWN => plain.ways[usize::from(self.has_own)].clone(),
                    _ => words(texts, 0x40 + (line - self.ready()) as i32),
                },
            };
            self.sheet.write(brush, font, letters, team::line_box(line), HANGING);
            self.sheet.spot(brush, line, team::line_box(line), HANGING, 23.0);
        }
    }

    /// Below the list, on a plate made of the band: what turns a place, and into what.
    fn draw_hint(&self, brush: &mut Brush, texts: &Texts) {
        const WORDS: TextBox = [288, 764, 640];
        const PLATE: [f32; 3] = [200.0, 560.0, 416.0];
        /// The left end of the band, which stands at the right, too, turned round: the other one has a hole for the lamp.
        const END: f32 = 60.0;
        const HOLE: [f32; 2] = [24.0, 24.0];
        const BLACK: Colour = [0, 0, 0, 255];
        let Some(plain) = &self.plain else { return };
        self.sheet.move_to(brush, Part::Lines);
        let kinds = [Place::Person, Place::Computer, Place::Nobody].map(|place| words(texts, NAMES + place as i32));
        let hint = match () {
            _ if self.line == OWN => plain.choice.clone(),
            _ if self.line == self.network() && plain.network.is_some() => plain.network.clone().unwrap_or_default(),
            _ if self.has_own && !self.can_begin() => plain.take.clone(),
            _ => [plain.turn.clone(), kinds.join(&b", "[..])].join(&b' '),
        };
        self.sheet.write(brush, Font::Small, hint, WORDS, [0; 2]);
        let ([left, right, y], height) = (PLATE, brush.size(team::BAND)[1]);
        let end = [0.0, 0.0, END, height];
        brush.part(team::BAND, end, [left, y, END, height], Mirror::NONE);
        brush.part(team::BAND, end, [right - END, y, END, height], Mirror::SIDEWAYS);
        brush.part(team::BAND, [END, 0.0, END + 2.0, height], [left + END, y, right - left - 2.0 * END, height], Mirror::NONE);
        brush.plain([left + HOLE[1], y + HOLE[0], right - left - 2.0 * HOLE[1], HOLE[1]], BLACK);
    }

    /// They turn a little to and fro in their frames, whose arms come from the edge of the screen.
    fn draw_signs(&self, brush: &mut Brush) {
        const WIDE: i32 = 30;
        const DIM: Colour = [120, 120, 120, 255];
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
            let is_empty = sign.picture == EMPTY;
            let colour = if is_empty { DIM } else { WHITE };
            if is_empty {
                const LONG: f32 = 22.0;
                const THICK: f32 = 4.0;
                const MIDDLE: [f32; 2] = [139.0, 154.0];
                for [width, height] in [[LONG, THICK], [THICK, LONG]] {
                    brush.plain([MIDDLE[0] - width / 2.0, MIDDLE[1] - height / 2.0, width, height], DIM);
                }
            } else if self.has_own && sign.picture == PAD {
                draw_holder(&self.sheet, brush, PAD, self.holders[usize::from(i)], [124.0, 128.0], [left - 124.0, nod, wider]);
            } else {
                let [right, bottom] = brush.size(sign.picture);
                // Without its first two rows and columns.
                brush.part(sign.picture, [2.0, 2.0, right, bottom], [left, 128.0 + nod, right + wider, bottom], Mirror::NONE);
            }
            brush.tinted(FRAME, [8.0, 114.0], colour);
            let height = brush.size(FRAME)[1];
            if beside > 0.0 {
                // Its two rods go on to the edge of the window. The original only squeezes the whole frame into what is left of its screen.
                const RODS: [f32; 2] = [44.0, 48.0];
                brush.part(FRAME, [RODS[0], 0.0, RODS[1], height], [-beside - 2.0, 114.0, beside + 12.0, height], Mirror::NONE);
            } else {
                brush.stretched(FRAME, [-32.0, 114.0, 40.0, height], colour);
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
        let mut page = PlayersPage::with(Sheet::for_tests(team::PICTURES.len() + SIGNS.len(), PageKind::Team), AT_FIRST, None);
        assert_eq!(page.press(keys::ACTION), Some(Wanted::Seated));
        for key in [keys::FORWARD, keys::LEFT, keys::FORWARD, keys::ACTION, keys::FORWARD, keys::RIGHT, keys::FORWARD, keys::ACTION] {
            assert_eq!(page.press(key), None);
        }
        assert_eq!((page.line, page.places), (0, [Place::Computer, Place::Computer, Place::Nobody, Place::Computer]));
        page.press(keys::FORWARD);
        page.press(keys::FORWARD);
        page.sheet.clicks.clear();
        assert_eq!((page.line, page.press(keys::ACTION), &page.sheet.clicks[..]), (page.ready(), None, &[click::REFUSED][..]));
    }

    #[test]
    fn four_persons_on_the_plain_page() {
        let mut page = PlayersPage::with(Sheet::for_tests(team::PICTURES.len() + SIGNS.len(), PageKind::Team), AT_FIRST, Some(plain()));
        for key in [keys::BACK, keys::BACK, keys::LEFT, keys::BACK, keys::RIGHT, keys::BACK, keys::BACK] {
            assert_eq!(page.press(key), None);
        }
        assert_eq!((page.line, page.places), (page.ready(), [Place::Person; PLACES]));
        assert_eq!(page.press(keys::ACTION), Some(Wanted::Seated));
    }

    fn plain() -> Plain {
        let word = |word: &[u8]| word.to_vec();
        Plain { network: None, turn: word(b"LEFT OR RIGHT:"), ways: [word(b"ONE CONTROLLER"), word(b"OWN CONTROLLERS")], choice: word(b"CHOOSE"), take: word(b"PRESS") }
    }

    #[test]
    fn with_controllers_of_their_own_everybody_needs_one() {
        let mut page = PlayersPage::with(Sheet::for_tests(team::PICTURES.len() + SIGNS.len(), PageKind::Team), AT_FIRST, Some(plain()));
        page.press(keys::BACK | keys::LEFT);
        for _ in 0..PLACES - 1 { page.press(keys::BACK); }
        assert!(page.line == OWN && page.can_begin());
        page.press(keys::RIGHT);
        assert!(page.has_own && !page.can_begin());
        page.holders = [Some(Holder::Pad(1)), Some(Holder::Keyboard), Some(Holder::Pad(2)), Some(Holder::Pad(3))];
        assert!(page.can_begin());
    }

    #[test]
    fn whoever_presses_takes_a_place_and_no_gives_it_back() {
        let places = [Place::Person, Place::Computer, Place::Person, Place::Person];
        let mut page = PlayersPage::with(Sheet::for_tests(team::PICTURES.len() + SIGNS.len(), PageKind::Team), places, Some(plain()));
        let there = 0b1111;
        let takes = |bits| Presses { there, takes: bits, gives: 0 };
        let gives = |bits| Presses { there, takes: 0, gives: bits };
        page.press_by(keys::ACTION, takes(2));
        assert_eq!((page.places[0], page.holders), (Place::Computer, [None; PLACES]), "without them it is a page like all others");
        (page.places, page.has_own) = (places, true);
        // Two at once, then one of them again: that turns the place it is on, which is taken.
        page.press_by(keys::ACTION, takes(0b110));
        assert_eq!((page.places, page.holders), (places, [Some(Holder::Pad(1)), None, Some(Holder::Pad(2)), None]));
        // The first one goes to the last place and shares.
        for _ in 0..3 { page.press_by(keys::BACK, Presses { there, ..Presses::default() }); }
        page.press_by(keys::ACTION, takes(2));
        assert!(page.holders[3] == Some(Holder::Pad(1)) && page.can_begin());
        // No gives the last one back, then the other, and then it leaves the page.
        assert_eq!((page.press_by(BACK, gives(2)), page.holders[3]), (None, None));
        assert_eq!((page.press_by(BACK, gives(2)), page.holders), (None, [None, None, Some(Holder::Pad(2)), None]));
        assert_eq!(page.press_by(BACK, gives(2)), Some(Wanted::Back));
        page.press_by(keys::ACTION, takes(1));
        assert_eq!(page.holders[0], Some(Holder::Keyboard));
        // Pulled out, and a place that a computer takes.
        page.press_by(0, Presses { there: 0b11, ..Presses::default() });
        assert_eq!(page.holders, [Some(Holder::Keyboard), None, None, None]);
        page.line = 0;
        page.press_by(keys::RIGHT, Presses { there: 0b11, ..Presses::default() });
        assert_eq!((page.places[0], page.holders[0]), (Place::Computer, None));
    }

    #[test]
    fn controllers_move_up_with_their_places() {
        let places = [Place::Person, Place::Nobody, Place::Computer, Place::Person];
        let mut page = PlayersPage::with(Sheet::for_tests(team::PICTURES.len() + SIGNS.len(), PageKind::Team), places, Some(plain()));
        (page.has_own, page.holders, page.line) = (true, [Some(Holder::Pad(2)), None, None, Some(Holder::Keyboard)], page.ready());
        assert_eq!(page.press(keys::ACTION), Some(Wanted::Seated));
        assert_eq!((page.places, page.holders), ([Place::Person, Place::Computer, Place::Person, Place::Nobody], [Some(Holder::Pad(2)), None, Some(Holder::Keyboard), None]));
    }
}
