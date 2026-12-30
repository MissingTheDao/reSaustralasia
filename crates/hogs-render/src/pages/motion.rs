//! Everything that moves on the page of the squad: how its boards come and go, the pig on its barrel, points, steam and sparks.

use hogs_sim::random::Random;
use hogs_sim::war::War;
use retro_wgpu::{Gpu, Renderer};

use super::entrance::{Entrance, PageKind, Part, PASS};
use super::flight::Flight;
use super::squad::{Cursor, Open, Place};
use super::stand::{Company, Shown, Spot, Stand};
use super::Brush;

pub struct Motion {
    page: Entrance,
    /// What is open over the page, or was until now and goes.
    over: Option<(Open, Entrance)>,
    stand: Stand,
    flight: Flight,
    passes: u32,
    /// How much of the pass has gone by.
    part: f32,
    is_leaving: bool,
}

impl Motion {
    pub fn new(random: &mut Random) -> Motion {
        let mut flight = Flight::default();
        flight.greet_squad(random);
        Motion { page: Entrance::new(PageKind::Squad), over: None, stand: Stand::new(Spot::Squad), flight, passes: 0, part: 0.0, is_leaving: false }
    }

    /// Everything as it stands when nothing moves, and nobody on the barrel.
    #[cfg(test)]
    pub fn at_rest() -> Motion {
        Motion { page: Entrance::at_rest(PageKind::Squad), over: None, ..Motion::new(&mut Random(1)) }
    }

    /// Up to this moment. New points begin to fly when the page has come. Gives number and volume of what is heard.
    pub fn go_on(&mut self, milliseconds: u32, war: &mut War, cursor: &Cursor, company: &Company, random: &mut Random) -> Vec<(i32, i16)> {
        let passes = milliseconds as f32 / PASS;
        let mut heard = Vec::new();
        while self.passes < passes as u32 {
            self.passes += 1;
            heard.extend(self.step(war, cursor, company, random));
        }
        self.part = passes.fract();
        heard
    }

    fn step(&mut self, war: &mut War, cursor: &Cursor, company: &Company, random: &mut Random) -> Vec<(i32, i16)> {
        self.page.step();
        self.step_over(cursor.open);
        let wanted = match cursor.place {
            Place::Pig(pig) => war.members().get(pig).map(|soldier| (pig, Shown { nation: war.nation_in_battle() as usize, rank: soldier.rank })),
            _ => None,
        };
        self.stand.step(wanted.filter(|_| !self.is_leaving), &company.movements, random);
        let is_calm = self.page.is_calm();
        if is_calm && !self.is_leaving && war.new_points() > 0 {
            self.flight.send(war.new_points(), false, random);
            war.count_new_points();
        }
        let mut heard: Vec<(i32, i16)> = self.page.heard().collect();
        heard.extend(self.flight.step(PageKind::Squad, is_calm, self.page.strikes_sparks(), random));
        heard
    }

    /// The next one comes when the one before has gone.
    fn step_over(&mut self, wanted: Open) {
        let kind = |open: Open| match open {
            Open::Nothing => None,
            Open::Deeds(_) => Some(PageKind::Deeds),
            Open::Calling(_) => Some(PageKind::Calling),
        };
        match &mut self.over {
            Some((open, entrance)) => {
                if kind(*open) == kind(wanted) {
                    *open = wanted;
                } else {
                    entrance.leave();
                }
                entrance.step();
                if entrance.is_over() {
                    self.over = None;
                }
            }
            None => self.over = kind(wanted).map(|kind| (wanted, Entrance::new(kind))),
        }
    }

    pub fn promoted(&mut self, pig: usize, price: i16, war: &War, random: &mut Random) {
        self.flight.send(price.clamp(0, 255) as u8, true, random);
        if let Some(soldier) = war.members().get(pig) {
            self.stand.change_clothes(pig, Shown { nation: war.nation_in_battle() as usize, rank: soldier.rank });
        }
    }

    pub fn swapped(&mut self) {
        self.stand.lose_sight();
    }

    pub fn leave(&mut self, random: &mut Random) {
        self.is_leaving = true;
        self.page.leave();
        self.stand.leave();
        self.flight.greet_squad(random);
    }

    pub fn is_leaving(&self) -> bool {
        self.is_leaving
    }

    pub fn is_over(&self) -> bool {
        self.is_leaving && self.page.is_over()
    }

    /// To be told before the page is drawn.
    pub fn in_window(&mut self, window: (u32, u32)) {
        self.page.in_window(window);
    }

    /// Points that are still on their way are not shown.
    pub fn points(&self, war: &War) -> i16 {
        war.points() - i16::from(war.new_points()) - self.flight.coming()
    }

    pub(super) fn open(&self) -> Open {
        self.over.map_or(Open::Nothing, |(open, _)| open)
    }

    /// How far a part of the page is from its place, nothing if it is not there.
    pub(super) fn shift(&self, part: Part) -> Option<[f32; 2]> {
        self.page.shift(part, self.part).map(|shift| shift.at)
    }

    pub(super) fn shift_over(&self, part: Part) -> Option<[f32; 2]> {
        self.over.and_then(|(_, entrance)| entrance.shift(part, self.part)).map(|shift| shift.at)
    }

    pub(super) fn page(&self) -> &Entrance {
        &self.page
    }

    pub(super) fn draw_barrel(&self, brush: &mut Brush, picture: u16) {
        self.stand.draw_barrel(brush, picture, self.part);
    }

    pub(super) fn draw_flight(&self, brush: &mut Brush, first: u16) {
        self.flight.draw(brush, first, self.part);
    }

    /// The pig itself, between what lies under it and the boards.
    pub fn draw_pig(&self, gpu: &Gpu, renderer: &mut Renderer, company: &Company, window: (u32, u32)) {
        self.stand.draw(gpu, renderer, company, self.part, window);
    }
}
