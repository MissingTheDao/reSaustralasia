//! The squad of one player when several play: five pigs, which can be named, get another calling and change their places.

use hogs_formats::Files;
use hogs_sim::random::Random;
use hogs_sim::several::{PartySquad, Several};
use hogs_sim::war::{in_battle, FIGHTERS};
use retro_wgpu::{Gpu, Renderer};

use crate::hud::list::Mirror;
use crate::hud::text::Texts;
use crate::pages::help::Topic;
use crate::pages::entrance::{Entrance, PageKind, Part};
use crate::pages::menu_text::{on_screen, Font, Piece};
use crate::pages::result::letters;
use crate::pages::stand::{Company, Shown, Spot, Stand};
use crate::pages::{Brush, Drawing, Order};

use hogs_sim::stage::keys;
use super::players::{draw_owner, Owner};
use super::{around, click, direction, in_turn, passes, wider, words, Click, Pointer, Sheet, TextBox, Wanted, ACCEPT, BACK, BACKGROUND, ESCAPE, GLOW, LIGHT};

/// Numbers of the pictures among those of the menus.
const PICTURES: [usize; 68] = [
    0, 119, 99, 129, 187, // background, profile, buttons, submenu, behind a face
    92, 93, 94, // lamp
    100, 101, 102, 103, 104, 105, // pointer
    130, 131, 132, // pointer of the submenu
    209, 210, // arrows beside the sign that can be changed
    203, 204, // battles, kills
    211, 189, 190, 191, 192, 212, 200, // callings, and what is behind them
    179, 180, 181, 182, 183, 184, 185, // uniforms, as the menus count the nations
    143, 147, 151, 155, 159, 163, 167, 171, 175, // faces
    146, 150, 154, 158, 162, 166, 170, 174, 178, // the same under the cursor
    106, 107, 108, 109, 110, 111, // title turning over
    120, // barrel
    113, 114, 115, 116, 117, 118, 112, // board unfolding
    90, // a pad
];

/// The deeds have numbers from here on, for a mouse.
const DEED: usize = 20;
/// The two arrows with which a pig gets another rank.
const RANKS: usize = 10;
const UP: usize = RANKS + 1;

mod picture {
    pub const PROFILE: u16 = 1;
    pub const BUTTON: u16 = 2;
    pub const SUBMENU: u16 = 3;
    pub const BEHIND: u16 = 4;
    pub const LAMP: u16 = 5;
    pub const POINTER: u16 = 8;
    pub const MARK: u16 = 14;
    pub const ARROWS: u16 = 17;
    pub const BATTLES: u16 = 19;
    pub const KILLS: u16 = 20;
    pub const CALLING: u16 = 21;
    pub const DARK: u16 = 27;
    pub const UNIFORM: u16 = 28;
    pub const FACE: u16 = 35;
    pub const FACING: u16 = 44;
    pub const TITLE: u16 = 53;
    pub const BARREL: u16 = 59;
    pub const BOARD: u16 = 60;
    pub const PAD: u16 = 67;
}

const BUTTONS: usize = 4;
const RENAME: usize = 0;
const CHANGE_TEAM: usize = 1;
const CHANGE_RANK: usize = 2;
const NEXT: usize = 3;
const DEEDS: usize = 2;

const MOVES: Click = (10, 20);
const SWAPS: Click = (11, 100);

pub struct PartySquadPage<'a> {
    pub sheet: Sheet,
    /// If everybody has a controller of their own and this squad is a person's.
    pub owner: Option<Owner>,
    several: &'a mut Several,
    player: usize,
    /// First the buttons, then the pigs.
    cursor: usize,
    /// Beside the pigs, five steps for each.
    pointer: Pointer,
    /// This pig waits for another to change places with.
    swaps: Option<usize>,
    /// The two things that can be done with a pig: the line, and how the board comes and goes.
    deeds: Option<(usize, Entrance)>,
    stand: Stand,
    company: &'a Company,
    random: Random,
}

const STEPS: i32 = 5;

impl<'a> PartySquadPage<'a> {
    /// `company`: with the pigs of all nations.
    pub fn load(files: &dyn Files, several: &'a mut Several, player: usize, company: &'a Company, mut random: Random) -> Result<PartySquadPage<'a>, String> {
        several.prepare(player, &mut random);
        let sheet = Sheet::load(files, &PICTURES, PageKind::Squad)?;
        Ok(PartySquadPage { sheet, owner: None, several, player, cursor: NEXT, pointer: Pointer::default(), swaps: None, deeds: None, stand: Stand::new(Spot::Squad), company, random })
    }

    /// To give names while the page is away.
    pub fn squad_mut(&mut self) -> &mut PartySquad {
        &mut self.several.squads[self.player]
    }

    fn squad(&self) -> &PartySquad {
        &self.several.squads[self.player]
    }

    fn pig(&self) -> Option<usize> {
        self.cursor.checked_sub(BUTTONS)
    }

    fn shown(&self, pig: usize) -> Shown {
        let squad = self.squad();
        Shown { nation: in_battle(squad.nation) as usize, rank: squad.members[pig].rank }
    }

    /// The menu of the pig under the cursor.
    fn is_open(&self) -> bool {
        self.deeds.is_some_and(|(_, entrance)| !entrance.is_leaving())
    }

    fn close(&mut self) {
        if let Some((_, entrance)) = &mut self.deeds {
            entrance.leave();
        }
    }

    pub fn topic(&self) -> Topic {
        match () {
            _ if self.swaps.is_some() => Topic::SWAP,
            _ if self.cursor == CHANGE_RANK || self.pig().is_some() && self.deeds.is_none() => Topic::PARTY_RANKS,
            _ => Topic::PARTY_SQUAD,
        }
    }

    pub fn press(&mut self, pressed: u32) -> Option<Wanted> {
        let [aside, down] = direction(pressed);
        if let Some(pig) = self.pig().filter(|_| self.is_open()) {
            return self.press_open(pressed, down, pig);
        }
        match self.pig() {
            Some(pig) if aside != 0 && down == 0 => {
                self.squad_mut().change_rank(pig, aside);
                self.sheet.hear(click::TURNS);
                let shown = self.shown(pig);
                self.stand.change_clothes(pig, shown);
            }
            // Between the buttons and the pigs no arrow leads.
            pig => {
                let (first, last) = if pig.is_some() { (BUTTONS, BUTTONS + FIGHTERS - 1) } else { (0, NEXT) };
                self.go_to(self.cursor.saturating_add_signed(down as isize).clamp(first, last));
            }
        }
        match self.pig() {
            _ if pressed & ACCEPT != 0 => self.accept(),
            _ if pressed & ESCAPE != 0 => Some(Wanted::ToMain),
            _ if pressed & BACK == 0 || self.swaps.take().is_some() => None,
            Some(_) => {
                self.go_to(NEXT);
                None
            }
            None => Some(Wanted::Back),
        }
    }

    pub fn point_at(&mut self, number: usize) {
        match (&mut self.deeds, number.checked_sub(DEED)) {
            (Some((line, _)), Some(deed)) if *line != deed => {
                *line = deed;
                self.sheet.clicks.push(click::SLIDES);
            }
            (None, None) if number < RANKS => self.go_to(number),
            _ => {}
        }
    }

    /// Beside everything it closes what is open.
    pub fn click(&mut self, number: Option<usize>) -> Option<Wanted> {
        match number {
            Some(RANKS) => self.press(keys::LEFT),
            Some(UP) => self.press(keys::RIGHT),
            Some(_) => self.press(ACCEPT),
            None if self.is_open() || self.swaps.is_some() => self.press(BACK),
            None => None,
        }
    }

    fn go_to(&mut self, cursor: usize) {
        if self.cursor != cursor {
            self.sheet.hear(MOVES);
            self.cursor = cursor;
            self.point();
        }
    }

    fn point(&mut self) {
        self.sheet.moved = self.sheet.now;
        if let Some(pig) = self.pig() {
            self.pointer.turn(STEPS * pig as i32, self.sheet.now);
        }
    }

    fn accept(&mut self) -> Option<Wanted> {
        if let Some(pig) = self.pig() {
            self.sheet.hear(click::PLACE_CHANGES);
            match self.swaps.take() {
                Some(other) => {
                    self.squad_mut().swap(other, pig);
                    self.stand.lose_sight();
                }
                None => self.deeds = Some((0, Entrance::new(PageKind::Deeds))),
            }
        }
        match self.cursor {
            CHANGE_TEAM => {
                self.sheet.hear(click::TURNS);
                self.several.change_team(self.player, &mut self.random);
            }
            CHANGE_RANK => self.go_to(BUTTONS),
            _ => {}
        }
        self.sheet.hear(click::ACCEPTED);
        match self.cursor {
            RENAME => Some(Wanted::NameSquad),
            NEXT => Some(Wanted::NextSquad),
            _ => None,
        }
    }

    fn press_open(&mut self, pressed: u32, down: i32, pig: usize) -> Option<Wanted> {
        let (line, _) = self.deeds.as_mut()?;
        if down != 0 {
            *line = around(*line, down, DEEDS);
            self.sheet.clicks.push(click::SLIDES);
        }
        let is_name = *line == 0;
        match () {
            _ if pressed & ACCEPT != 0 && is_name => {
                self.sheet.hear(click::ACCEPTED);
                return Some(Wanted::NamePig(pig));
            }
            _ if pressed & ACCEPT != 0 => {
                self.sheet.hear(SWAPS);
                self.swaps = Some(pig);
                self.close();
            }
            _ if pressed & (BACK | ESCAPE) != 0 => self.close(),
            _ => {}
        }
        None
    }

    pub fn leave(&mut self) {
        self.sheet.leave();
        self.sheet.flight.greet_squad(&mut self.random);
        self.stand.leave();
        self.close();
    }

    pub fn draw(&mut self, texts: &Texts, milliseconds: u32, window: (u32, u32)) -> Drawing {
        if self.sheet.passes.is_none() {
            (self.pointer, self.swaps, self.deeds, self.stand) = (Pointer::at(2 * STEPS), None, None, Stand::new(Spot::Squad));
            self.sheet.now = milliseconds;
            self.sheet.flight.greet_squad(&mut self.random);
            self.point();
        }
        for _ in 0..self.sheet.go_on(milliseconds) {
            self.step();
        }
        let mut brush = Brush::new(&self.sheet.art, window, Order::Down);
        self.draw_all(&mut brush, texts);
        let spots = std::mem::take(&mut brush.spots);
        let mut under = Brush::new(&self.sheet.art, window, Order::Down);
        self.stand.draw_barrel(&mut under, picture::BARREL, self.sheet.part);
        under.background(BACKGROUND);
        Drawing { under: under.finish(), quads: brush.finish(), light: self.sheet.light_of_flight(window), spots, is_filling: true, ..Drawing::default() }
    }

    /// The pig itself, between what lies under it and the boards.
    pub fn draw_pig(&self, gpu: &Gpu, renderer: &mut Renderer, window: (u32, u32)) {
        self.stand.draw(gpu, renderer, self.company, self.sheet.part, window);
    }

    fn step(&mut self) {
        let wanted = self.pig().filter(|_| !self.sheet.entrance.is_leaving()).map(|pig| (pig, self.shown(pig)));
        self.stand.step(wanted, &self.company.movements, &mut self.random);
        if let Some((_, entrance)) = &mut self.deeds {
            entrance.step();
            if entrance.is_over() {
                self.deeds = None;
            }
        }
    }

    /// What is named first lies on top.
    fn draw_all(&self, brush: &mut Brush, texts: &Texts) {
        const TITLE: TextBox = wider([323, 52, 320]);
        let sheet = &self.sheet;
        self.draw_deeds(brush, texts);
        if sheet.move_to(brush, Part::Portraits) {
            self.draw_pointer(brush);
        }
        sheet.move_to(brush, Part::Title);
        // Under the plate with the name.
        draw_owner(sheet, brush, texts, picture::PAD, self.owner, [374, 152, 200], [362.0, 74.0]);
        sheet.write_title(brush, Font::Large, letters(&self.squad().name, texts), TITLE, [0; 2]);
        if sheet.has_words() {
            self.write_words(brush, texts);
        }
        if sheet.move_to(brush, Part::Portraits) {
            (0..FIGHTERS).for_each(|pig| self.draw_portrait(brush, pig));
        }
        if sheet.move_to(brush, Part::Signs) {
            self.draw_signs(brush);
        }
        // Only the left half of the board is there.
        sheet.move_to(brush, Part::Board);
        let board = picture::BOARD + sheet.entrance.picture(Part::Board).min(6) as u16;
        let [width, height] = brush.size(board);
        let width = width.min(298.0);
        let line = brush.line();
        brush.part(board, [line, 0.0, width, height], [-32.0 + line, -12.0, width - line, height], Mirror::NONE);
        sheet.move_to(brush, Part::Title);
        brush.put(picture::TITLE + sheet.entrance.picture(Part::Title) as u16, [120.0, -14.0]);
        sheet.move_to(brush, Part::Buttons);
        self.draw_buttons(brush);
        sheet.move_to(brush, Part::Profile);
        brush.put(picture::PROFILE, [232.0, 304.0]);
    }

    fn write_words(&self, brush: &mut Brush, texts: &Texts) {
        const ROWS: [i32; BUTTONS] = [213, 309, 405, 681];
        let sheet = &self.sheet;
        sheet.move_to(brush, Part::Profile);
        if let Some(pig) = self.pig() {
            self.write_profile(brush, texts, pig);
        }
        sheet.move_to(brush, Part::Buttons);
        for (button, y) in ROWS.into_iter().enumerate() {
            let is_begin = button == NEXT && self.player + 1 == self.several.squads.len();
            let letters = words(texts, 0x82 + button as i32 + i32::from(is_begin));
            sheet.write(brush, font_of(button == self.cursor), letters, wider([696, y, 225]), [0; 2]);
        }
        if sheet.move_to(brush, Part::Portraits) {
            for (pig, member) in self.squad().members.iter().enumerate().take(FIGHTERS) {
                sheet.write(brush, font_of(self.pig() == Some(pig) && !self.is_open()), letters(&member.name, texts), [102, 168 + 125 * pig as i32, 400], [0; 2]);
            }
        }
    }

    /// Name and calling of a pig, its battles and how many it has killed: nothing, for only a campaign counts them.
    fn write_profile(&self, brush: &mut Brush, texts: &Texts, pig: usize) {
        let (fonts, member) = (&self.sheet.fonts, &self.squad().members[pig]);
        let ([left, top], [room, _]) = (on_screen([344, 572]), on_screen([375, 0]));
        let written = |letters: String| Piece::Letters(letters.into_bytes());
        let lines = [
            vec![Piece::Letters(letters(&member.name, texts))],
            vec![Piece::Letters(words(texts, 0x1e2 + member.rank))],
            vec![Piece::Lower, Piece::Picture(picture::BATTLES), written(format!(" {}   ", member.battles)), Piece::Picture(picture::KILLS), written(format!(" {}", member.kills))],
        ];
        for (pieces, i) in lines.iter().zip(0..) {
            fonts.write(brush, Font::Small, pieces, [left, top + 4 + i * fonts.line(Font::Small)], room);
        }
    }

    fn draw_deeds(&self, brush: &mut Brush, texts: &Texts) {
        const PLACE: [f32; 4] = [180.0, 260.0, 320.0, 245.0];
        const SHINES: [(u16, u32); 2] = [(1, 5), (2, 5)];
        let Some((line, entrance)) = &self.deeds else { return };
        let Some(shift) = entrance.shift(Part::Board, self.sheet.part) else { return };
        brush.moved(shift.at);
        for (number, y) in (0x7d..).zip([611, 666]) {
            self.sheet.write(brush, Font::Small, words(texts, number), wider([412, y, 250]), [0; 2]);
            self.sheet.spot(brush, DEED + (number - 0x7d) as usize, wider([412, y, 250]), [0; 2], 30.0);
        }
        brush.put(picture::MARK + in_turn(&SHINES, passes(self.sheet.now)), [230.0, 347.0 + 32.0 * *line as f32]);
        brush.part(picture::SUBMENU, [0.0, 0.0, PLACE[2], PLACE[3]], PLACE, Mirror::NONE);
    }

    fn draw_pointer(&self, brush: &mut Brush) {
        let step = self.pointer.now(self.sheet.now);
        let lamp = picture::LAMP + self.sheet.light(&LIGHT, self.pig().is_some());
        let y = (2 * (step * 37 / STEPS)) as f32;
        brush.put(lamp, [111.0, y + 85.0]);
        brush.put(lamp, [30.0, y + 85.0]);
        brush.put(picture::POINTER + (step % 6) as u16, [-32.0, y + 64.0]);
        let arrows = self.sheet.light(&GLOW, self.pig().is_some());
        if let (Some(pig), Some(arrows)) = (self.pig(), arrows.checked_sub(1)) {
            brush.put(picture::ARROWS + arrows, [148.0, 116.0 + 74.0 * pig as f32]);
        }
    }

    /// Face, uniform, and what is behind them. One that is to change its place turns round and round.
    fn draw_portrait(&self, brush: &mut Brush, pig: usize) {
        const SIZE: [f32; 2] = [64.0, 53.0];
        // A hundred of 4096 in each pass.
        const TURN: f32 = 6.0 / 4096.0;
        let member = &self.squad().members[pig];
        let y = (74 * pig + 2 * usize::from(pig < 4) + usize::from(pig < 3)) as f32;
        let across = if self.swaps == Some(pig) { (self.sheet.now as f32 * TURN * std::f32::consts::TAU).cos() } else { 1.0 };
        let width = SIZE[0] * across.abs();
        let mirror = if across < 0.0 { Mirror::SIDEWAYS } else { Mirror::NONE };
        let faces = if self.pig() == Some(pig) { picture::FACING } else { picture::FACE };
        let layers = [(faces + u16::from(member.face).min(8), 72.0), (picture::UNIFORM + self.squad().nation as u16, 75.0), (picture::BEHIND, 74.0)];
        if self.deeds.is_none() && self.pig() == Some(pig) {
            // Beside the sign, which lies on the name: one step down and one up.
            let row = 116.0 + 74.0 * pig as f32;
            brush.spot(RANKS, [144.0, row, 32.0, 24.0]);
            brush.spot(RANKS + 1, [194.0, row, 34.0, 24.0]);
        }
        if self.deeds.is_none() {
            brush.spot(BUTTONS + pig, [57.0, y + 70.0, 200.0, 60.0]);
        }
        for (picture, below) in layers {
            brush.part(picture, [0.0, 0.0, SIZE[0], SIZE[1]], [57.0 + (SIZE[0] - width) / 2.0, y + below, width, SIZE[1]], mirror);
        }
    }

    fn draw_signs(&self, brush: &mut Brush) {
        for (pig, member) in self.squad().members.iter().enumerate().take(FIGHTERS) {
            let y = (74 * pig + 2 * usize::from(pig < 2) + usize::from(pig == 4) + 116) as f32;
            brush.put(picture::CALLING + calling(member.rank), [161.0, y]);
            brush.put(picture::DARK, [157.0, y]);
        }
    }

    /// Each has a long foot.
    fn draw_buttons(&self, brush: &mut Brush) {
        const ROWS: [f32; BUTTONS] = [97.0, 153.0, 209.0, 371.0];
        for (button, y) in ROWS.into_iter().enumerate().rev() {
            let lamp = picture::LAMP + self.sheet.light(&LIGHT, button == self.cursor);
            brush.put(lamp, [429.0, y + 16.0]);
            brush.put(lamp, [601.0, y + 16.0]);
            brush.put(picture::BUTTON, [428.0, y]);
            let [width, height] = brush.size(picture::BUTTON);
            if self.deeds.is_none() {
                brush.spot(button, [428.0, y, width, height]);
            }
            let foot = y + 2.0 * (height / 2.0).floor();
            brush.part(picture::BUTTON, [0.0, height - 20.0, width, height], [428.0, foot, width, 120.0], Mirror::NONE);
        }
    }
}

fn font_of(is_chosen: bool) -> Font {
    if is_chosen { Font::Bright } else { Font::Small }
}

/// Its sign: recruit, heavy, spy, engineer, medic or commando.
fn calling(rank: i32) -> u16 {
    match rank {
        1..=3 => 1,
        4 => 5,
        5..=7 => 3,
        8..=10 => 2,
        11..=13 => 4,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_has_its_place() {
        use picture::*;
        let at = |place: u16| PICTURES[usize::from(place)];
        assert_eq!([LAMP, POINTER, MARK, ARROWS, BATTLES, DARK, UNIFORM, FACE, FACING, TITLE, BARREL, BOARD].map(at), [92, 100, 130, 209, 203, 200, 179, 143, 146, 106, 120, 113]);
        assert_eq!([0, 1, 4, 5, 8, 11].map(|rank| at(CALLING + calling(rank))), [211, 189, 212, 191, 190, 192]);
    }
}
