//! The pig that runs from one full picture to the next, right before our eyes; behind its back the picture changes, and it runs into
//! the new one. Where nothing new is shown it comes from the side, turns to us and runs until all is dark.

use retro_wgpu::{Gpu, Renderer};

use crate::hud::list::Layout;

use super::entrance::PASS;
use super::stand::{frame, movement, Body, Company, Movements, Shown, STEPS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    ToPicture,
    /// Before a battle without a map, behind a battle, and at the end.
    ToDark,
}

/// What is to be seen at a moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// To the right, up and ahead of the eye.
    place: [i32; 3],
    turn: i32,
    movement: usize,
    course: i32,
    /// How solid the pig is, of 255.
    solid: i32,
    /// The new picture is under the pig.
    pub is_new: bool,
    /// Black over all of it, pig and picture, of 255.
    pub dark: u8,
}

/// Milliseconds for a step to the side or ahead.
const EACH_STEP: i32 = 2;
/// How far the movements get in a millisecond.
const RUNS: i32 = 6;
const STOPS: i32 = 7;
/// As far as it runs, and as near as it comes.
const FAR: i32 = 1000;
const NEAR: i32 = 112;
const HIGH: i32 = -20;
/// It runs so much farther than the screen is wide.
const BESIDE: i32 = 200;

const RIGHT: i32 = STEPS / 4;
const AWAY: i32 = STEPS / 2;
const LEFT: i32 = STEPS * 3 / 4;

/// How long the parts take, in milliseconds.
const APPEARS: i32 = 255;
const GOES: i32 = (FAR - NEAR) * EACH_STEP;
const STOPPING: i32 = STEPS / STOPS + 1;

pub struct Runner {
    way: Way,
    shown: Shown,
    is_to_right: bool,
    /// Of the window, in points of the original's screen.
    width: i32,
    /// After so many milliseconds a key has cut the stop short.
    cut: Option<i32>,
    body: Body,
    passes: u32,
}

impl Runner {
    /// `nation` by the numbers of the battle, the player's own; `is_to_right` by chance.
    pub fn new(way: Way, nation: usize, is_to_right: bool, window: (u32, u32)) -> Runner {
        let width = Layout::of(window).size[0] as i32;
        Runner { way, shown: Shown { nation, rank: 0 }, is_to_right, width, cut: None, body: Body::new(), passes: 0 }
    }

    /// A key was pressed. Only the stop on the new picture can be cut short.
    pub fn press(&mut self, milliseconds: u32) {
        let since = milliseconds as i32 - APPEARS - GOES;
        if self.way == Way::ToPicture && self.cut.is_none() && since < STOPPING {
            self.cut = Some(since.max(0));
        }
    }

    /// `None`: it is over.
    pub fn moment(&self, milliseconds: u32) -> Option<Moment> {
        const LONGER_THAN_ALL: u32 = 60_000;
        let milliseconds = milliseconds.min(LONGER_THAN_ALL) as i32;
        match self.way {
            Way::ToPicture => self.to_picture(milliseconds),
            Way::ToDark => self.to_dark(milliseconds),
        }
    }

    fn to_picture(&self, since: i32) -> Option<Moment> {
        const LOW: i32 = -60;
        let start = Moment { place: [0, HIGH, NEAR], turn: AWAY, movement: movement::BREATHE, course: 0, solid: since.min(255), is_new: false, dark: 0 };
        if since < APPEARS {
            return Some(start);
        }
        let start = Moment { solid: 255, is_new: true, ..start };
        let since = since - APPEARS;
        if since < GOES {
            let sunk = (since as f32 / PASS) as i32;
            let place = [0, (HIGH - sunk).max(LOW), NEAR + since / EACH_STEP];
            return Some(Moment { place, movement: movement::RUN, course: since * RUNS % STEPS, ..start });
        }
        let since = since - GOES;
        let stops = self.cut.unwrap_or(STOPPING);
        if since < stops {
            return Some(Moment { place: [0, LOW, FAR], movement: movement::STOP, course: since * STOPS, ..start });
        }
        let since = since - stops;
        let aside = since / EACH_STEP;
        let (x, turn) = if self.is_to_right { (aside, RIGHT) } else { (-aside, LEFT) };
        let is_seen = aside < self.width + BESIDE;
        is_seen.then_some(Moment { place: [x, LOW, FAR], turn, movement: movement::RUN, course: since * RUNS % STEPS, ..start })
    }

    fn to_dark(&self, since: i32) -> Option<Moment> {
        const DARKENS_AT: i32 = 367;
        let (side, turn) = if self.is_to_right { (-1, RIGHT) } else { (1, LEFT) };
        let start = Moment { place: [0, HIGH, FAR], turn, movement: movement::RUN, course: since * RUNS % STEPS, solid: 255, is_new: false, dark: 0 };
        let comes = self.width * EACH_STEP;
        if since < comes {
            return Some(Moment { place: [side * (self.width - since / EACH_STEP), HIGH, FAR], ..start });
        }
        let since = since - comes;
        if since < STOPPING {
            return Some(Moment { movement: movement::STOP, course: since * STOPS, ..start });
        }
        let since = since - STOPPING;
        let ahead = FAR - since / EACH_STEP;
        let dark = (DARKENS_AT - ahead).clamp(0, 255) as u8;
        (ahead > NEAR).then_some(Moment { place: [0, HIGH, ahead], turn: 0, course: since * RUNS % STEPS, dark, ..start })
    }

    /// Moves its bones on, before each [`Runner::draw`].
    pub fn step(&mut self, movements: &Movements, milliseconds: u32) {
        let wanted = (milliseconds as f32 / PASS) as u32 + 2;
        while self.passes < wanted {
            if let Some(moment) = self.moment((self.passes as f32 * PASS) as u32) {
                self.body.pose(movements, moment.movement, moment.course, &frame(moment.place, moment.turn));
            }
            self.passes += 1;
        }
    }

    /// Draws it over the picture. Then the caller lays [`Moment::dark`] over all.
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, company: &Company, milliseconds: u32, window: (u32, u32)) {
        if let Some(moment) = self.moment(milliseconds) {
            let part = (milliseconds as f32 / PASS).fract();
            self.body.draw(gpu, renderer, company, self.shown, moment.solid, part, window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (u32, u32) = (640, 480);

    fn at(runner: &Runner, milliseconds: u32) -> Option<([i32; 3], usize, bool)> {
        runner.moment(milliseconds).map(|moment| (moment.place, moment.movement, moment.is_new))
    }

    /// At 300, 600, 1300 and 2000 milliseconds, as it was seen in the original; at 4200 it had left the picture.
    #[test]
    fn it_runs_into_the_map() {
        let runner = Runner::new(Way::ToPicture, 0, true, WINDOW);
        assert_eq!(at(&runner, 100), Some(([0, -20, 112], movement::BREATHE, false)));
        assert_eq!(runner.moment(100).unwrap().solid, 100);
        assert_eq!(at(&runner, 300), Some(([0, -22, 134], movement::RUN, true)));
        assert_eq!(at(&runner, 600), Some(([0, -40, 284], movement::RUN, true)));
        assert_eq!(at(&runner, 1300), Some(([0, -60, 634], movement::RUN, true)));
        assert_eq!(at(&runner, 2100), Some(([0, -60, 1000], movement::STOP, true)));
        assert_eq!(at(&runner, 4200), Some(([791, -60, 1000], movement::RUN, true)));
        assert_eq!(at(&runner, 4300), None);
    }

    #[test]
    fn a_key_cuts_the_stop_short() {
        let mut runner = Runner::new(Way::ToPicture, 0, false, WINDOW);
        runner.press(100);
        assert_eq!(at(&runner, 1000), Some(([0, -60, 484], movement::RUN, true)));
        assert_eq!(at(&runner, 2031 + 100), Some(([-50, -60, 1000], movement::RUN, true)));
    }

    #[test]
    fn it_brings_the_dark() {
        let runner = Runner::new(Way::ToDark, 0, true, WINDOW);
        assert_eq!(at(&runner, 0), Some(([-640, -20, 1000], movement::RUN, false)));
        assert_eq!(at(&runner, 1300), Some(([0, -20, 1000], movement::STOP, false)));
        let begins = 1280 + STOPPING as u32;
        let dark = |ms: u32| runner.moment(begins + ms).map(|moment| moment.dark);
        assert_eq!([0, 1266, 1366, 1774, 1776].map(dark), [Some(0), Some(0), Some(50), Some(254), None]);
    }

    #[test]
    fn a_wide_window_is_a_longer_way() {
        let runner = Runner::new(Way::ToDark, 0, false, (1920, 1080));
        assert_eq!(at(&runner, 0).unwrap().0, [853, -20, 1000]);
    }
}
