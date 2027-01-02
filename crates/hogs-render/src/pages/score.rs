//! The page after a battle of several: what each has achieved, who is the best, and the pig of the day. After a slaughter only points.

use hogs_formats::Files;
use hogs_sim::random::Random;
use hogs_sim::several::{Score, WON};
use retro_wgpu::{Gpu, Renderer};

use crate::hud::art::{Art, Face, Source, KEYS};
use crate::hud::buttons::Button;
use crate::hud::list::opaque;
use crate::hud::text::Texts;

use super::entrance::PASS;
use super::help::Signs;
use super::result::{letters, write};
use super::stand::{frame, Body, Company, Movements, Shown, STEPS};
use super::war_map::COLOURS;
use super::{sides, Brush, Drawing, Order, SIDES};

const BATTLE: &str = "language/tims/debrief/multipl1.bmp";
const SLAUGHTER: &str = "language/tims/debrief/deathm1.bmp";
/// Between PCs nobody can ask for the same battle again: the other plate is empty.
const LINKED: &str = "language/tims/debrief/multipl2.bmp";
const PILL: &str = "language/tims/debrief/dbpill.mtd";

/// Pictures by their places on the sheet.
mod picture {
    use super::{Button, KEYS};
    pub const PAGE: u16 = 0;
    pub const SIDES: u16 = PAGE + 1 + KEYS as u16;
    pub const BUTTONS: u16 = SIDES + 1;
    pub const PILL: u16 = BUTTONS + Button::ALL.len() as u16;
}

/// The battle's text for whoever has won.
const HAS_WON: i32 = 201;

pub struct ScorePage {
    pub art: Art,
    score: Score,
}

impl ScorePage {
    /// `is_linked`: several PCs have fought, and every key goes on.
    pub fn load(files: &dyn Files, score: &Score, is_linked: bool) -> Result<ScorePage, String> {
        let page = match (score.is_slaughter, is_linked) {
            (true, true) => Source::BoardOfOne(SLAUGHTER),
            (true, false) => Source::Board(SLAUGHTER),
            (false, true) => Source::BoardOfOne(LINKED),
            (false, false) => Source::Board(BATTLE),
        };
        Ok(ScorePage { art: Art::of_page(files, &[page, SIDES, Source::Buttons, Source::Textures(PILL)])?, score: score.clone() })
    }

    /// `signs`: of the pad, if its buttons are to be named and not the keys.
    pub fn draw(&self, texts: &Texts, signs: Option<Signs>, window: (u32, u32)) -> Drawing {
        let mut brush = Brush::new(&self.art, window, Order::Up);
        brush.put(picture::PAGE, [0.0; 2]);
        if let Some(signs) = signs {
            brush.buttons_for_keys(picture::PAGE, picture::BUTTONS, signs);
        }
        write(&mut brush, Face::Big, texts.get(195).to_vec(), [320.0, 5.0]);
        if self.score.is_slaughter {
            self.draw_points(&mut brush, texts);
        } else {
            self.draw_best(&mut brush, texts);
            self.draw_table(&mut brush, texts);
        }
        Drawing { sides: sides(&self.art, picture::SIDES, window), quads: brush.finish(), ..Drawing::default() }
    }

    /// Whoever has the most, and the pig of the day.
    fn draw_best(&self, brush: &mut Brush, texts: &Texts) {
        const X: f32 = 186.0;
        let mut line = |words, y: f32| write(brush, Face::Small, words, [X, y]);
        if let Some(best) = self.score.best {
            line(letters(&self.score.players[best].squad, texts), 297.0);
            line(texts.get(HAS_WON).to_vec(), 322.0);
        }
        if let Some((name, bonus)) = &self.score.bonus {
            line(texts.get(202).to_vec(), 347.0);
            line(letters(name, texts), 372.0);
            line(texts.get(bonus.title).to_vec(), 397.0);
        }
    }

    /// Pigs of others, own pigs, the victory, the pig of the day, and all together: below the colour of each player.
    fn draw_table(&self, brush: &mut Brush, texts: &Texts) {
        const ROWS: [f32; 5] = [121.0, 151.0, 181.0, 211.0, 241.0];
        for (number, y) in (196..).zip(ROWS) {
            write(brush, Face::Small, texts.get(number).to_vec(), [171.0, y]);
        }
        for (i, points) in self.score.players.iter().enumerate() {
            let aside = 76.0 * i as f32;
            brush.stretched(picture::PILL, [284.0 + aside, 95.0, 61.0, 15.0], opaque(COLOURS[(points.nation as usize).min(COLOURS.len() - 1)]));
            let bonus = self.score.bonus.as_ref().filter(|(_, bonus)| bonus.player == i);
            let cells = [
                Some(format!("+{}", points.killed)),
                Some(format!("-{}", points.killed_own)),
                (self.score.winner == Some(i)).then(|| format!("+{WON}")),
                bonus.map(|(_, bonus)| format!("+{}", bonus.points)),
                Some(points.total.to_string()),
            ];
            for (cell, y) in cells.into_iter().zip(ROWS) {
                write(brush, Face::Small, cell.unwrap_or_default().into_bytes(), [313.0 + aside, y]);
            }
        }
    }

    fn draw_points(&self, brush: &mut Brush, texts: &Texts) {
        const X: f32 = 316.0;
        let players = &self.score.players;
        for (i, points) in players.iter().enumerate() {
            let y = 137.0 + 30.0 * i as f32;
            write(brush, Face::Small, letters(&points.squad, texts), [193.0, y]);
            write(brush, Face::Small, points.score.to_string().into_bytes(), [450.0, y]);
        }
        // Named is the first one with the most, whoever won.
        let first = players.iter().rev().max_by_key(|points| points.score);
        if let (Some(_), Some(first)) = (self.score.winner, first) {
            write(brush, Face::Small, letters(&first.squad, texts), [X, 322.0]);
            write(brush, Face::Small, texts.get(HAS_WON).to_vec(), [X, 352.0]);
        }
    }
}

/// One pig for each player: the best is glad, the others are not. After a slaughter nobody stands there.
pub struct LineUp {
    pigs: Vec<Pig>,
    passes: u32,
    part: f32,
}

struct Pig {
    body: Body,
    shown: Shown,
    movement: usize,
    /// Where its movement begins, by lot.
    first: i32,
    place: [i32; 3],
}

impl LineUp {
    pub fn new(score: &Score, random: &mut Random) -> LineUp {
        const HERO: i32 = 16;
        const BREATHES: usize = 27;
        const IS_SAD: usize = 29;
        const IS_GLAD: usize = 43;
        let count = if score.is_slaughter { 0 } else { score.players.len() };
        let pigs = score.players.iter().take(count).enumerate().map(|(i, points)| {
            let (movement, face) = match () {
                _ if score.was_left => (BREATHES, [0, 1]),
                _ if score.best == Some(i) => (IS_GLAD, [0, 0]),
                _ => (IS_SAD, [2, 2]),
            };
            let mut body = Body::new();
            body.face = face;
            let shown = Shown { nation: points.nation as usize, rank: HERO };
            Pig { body, shown, movement, first: random.below(STEPS - 1), place: [180 * i as i32 - 100 * count as i32 + 550, -300, 1200] }
        });
        LineUp { pigs: pigs.collect(), passes: 0, part: 0.0 }
    }

    /// Four stand a little closer, so that the last one is seen whole. In the original the edge of the screen cuts it off.
    pub fn stand_closer(&mut self) {
        const CLOSER: i32 = 18;
        const MANY: usize = 4;
        if self.pigs.len() >= MANY {
            (0..).zip(&mut self.pigs).for_each(|(i, pig)| pig.place[0] -= CLOSER * i);
        }
    }

    /// Up to this moment since the page opened.
    pub fn go_on(&mut self, milliseconds: u32, movements: &Movements) {
        /// Of [`STEPS`], in a millisecond.
        const PACE: f32 = 16.0 / 5.0;
        let passes = milliseconds as f32 / PASS;
        while self.passes <= passes as u32 {
            let gone = (self.passes as f32 * PASS * PACE) as i32;
            for pig in &mut self.pigs {
                pig.body.pose(movements, pig.movement, (pig.first + gone) % STEPS, &frame(pig.place, 0));
            }
            self.passes += 1;
        }
        self.part = passes.fract();
    }

    /// Over the page.
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, company: &Company, window: (u32, u32)) {
        const SOLID: i32 = 255;
        for pig in &self.pigs {
            pig.body.draw(gpu, renderer, company, pig.shown, SOLID, self.part, window);
        }
    }
}
