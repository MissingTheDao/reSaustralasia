//! The pig on its barrel: on the page of the squad the one under the cursor, beside the choice of the team one in the uniform of the
//! nation. It comes up from below, breathes, looks round and now and then does something silly.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use hogs_formats::model::{read_skeleton, Bone, BONES};
use hogs_formats::movement::{read_movements, Pose};
use hogs_formats::Files;
use hogs_sim::bones::{Frame, Stance};
use hogs_sim::random::Random;
use hogs_sim::world::ThingId;
use retro_wgpu::{Gpu, Renderer};

use crate::hud::list::Mirror;
use crate::scene::finer_pigs::PigDetail;
use crate::scene::models::Painter;
use crate::scene::pigs::{between, Pigs};
use crate::scene::snapshot::{Figure, BUILDS};
use crate::scene::lamps::Lamps;
use crate::scene::textures::Wash;

use super::entrance::Slide;
use super::medals::eye;
use super::Brush;

/// Numbers of the pigs' movements.
pub(super) mod movement {
    pub const RUN: usize = 0;
    pub const BREATHE: usize = 27;
    pub const STOP: usize = 31;
    pub const TURN_RIGHT: usize = 83;
    pub const TURN_LEFT: usize = 84;
    pub const SMALL: [usize; 4] = [28, 85, 86, 87];
    pub const SILLY: [usize; 4] = [37, 90, 91, 92];
}

/// Of a full turn, and of the course of a movement.
pub(super) const STEPS: i32 = 4096;

/// How the pigs move.
pub struct Movements {
    all: Vec<Vec<Pose>>,
    skeleton: [Bone; BONES],
}

impl Movements {
    fn load(files: &dyn Files) -> Result<Movements, String> {
        const ALL: &str = "chars/mcap.mad";
        const SKELETON: &str = "chars/pig.hir";
        let all = read_movements(&files.read(ALL)?).map_err(|e| format!("{ALL}: {e}"))?;
        let last = movement::SILLY[3];
        if all.len() <= last || all.iter().any(Vec::is_empty) {
            return Err(format!("{ALL}: movement {last} is missing"));
        }
        let skeleton = read_skeleton(&files.read(SKELETON)?).map_err(|e| format!("{SKELETON}: {e}"))?;
        Ok(Movements { all, skeleton })
    }

    /// At the very end of its course it is one behind the last, as in the original.
    fn picture(&self, movement: usize, course: i32) -> usize {
        (f64::from(course) / f64::from(STEPS - 1) * self.all[movement].len() as f64) as usize
    }

    /// In a pass of the menus.
    fn pace(&self, movement: usize) -> i32 {
        STEPS / self.all[movement].len() as i32 * 2 / 3
    }
}

/// The pigs of the pages. The stand and the runner share them.
pub struct Company {
    /// Better ones may take their place while a page is shown.
    pigs: RefCell<Pigs>,
    painter: Painter,
    pub movements: Movements,
    /// Nobody needs better ones for it any more.
    is_over: Arc<AtomicBool>,
}

/// What is to be dressed for a page: the nations, how fine, in which colours, and when nobody wants it any more.
pub type Order = (Vec<usize>, PigDetail, Wash, Arc<AtomicBool>);

impl Company {
    /// `nations` by the numbers of the battle. The colours are those of the mission that was fought, on the pages that follow it at once,
    /// and otherwise always the same. `has_lamps`: the light is that of the PlayStation, and the pigs keep their own colours. Nothing is waited for: finer pigs
    /// that are not ready are to be dressed beside it, and come onto the page then.
    pub fn load(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, nations: &[usize], fought: Option<i32>, (has_lamps, detail): (bool, Option<PigDetail>)) -> Result<(Company, Option<Order>), String> {
        /// In the menus.
        const USUAL: i32 = 1;
        let mut painter = Painter::new(gpu, renderer)?.under(has_lamps.then(Lamps::of_menus));
        painter.haze = [1.0e6, 2.0e6];
        let wash = if has_lamps { Wash::default().under_lamps() } else { Wash::of_mission(fought.unwrap_or(USUAL)) };
        let pigs = Pigs::load_now(gpu, renderer, files, &wash, nations, has_lamps, detail)?;
        let is_over = Arc::new(AtomicBool::new(false));
        let order = detail.filter(|_| !pigs.are_dressed()).map(|detail| (nations.to_vec(), detail, wash, is_over.clone()));
        Ok((Company { pigs: RefCell::new(pigs), painter, movements: Movements::load(files)?, is_over }, order))
    }

    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        self.is_over.store(true, Ordering::Relaxed);
        self.pigs.into_inner().close(renderer);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    /// By the numbers of the battle.
    pub nation: usize,
    pub rank: i32,
}

/// A pig with its bones, a pass ago and now.
pub(super) struct Body {
    stance: Stance,
    bones: Option<[[Frame; BONES]; 2]>,
    /// Eyes and mouth. The commando has its own.
    pub face: [usize; 2],
}

/// To the right, up and ahead of the eye. Without a turn it looks at us, with a quarter of one to the right.
pub(super) fn frame(place: [i32; 3], turn: i32) -> Frame {
    let (sin, cos) = (turn as f32 / STEPS as f32 * std::f32::consts::TAU).sin_cos();
    Frame { turn: [[sin, 0.0, -cos], [0.0, -1.0, 0.0], [cos, 0.0, sin]], place: place.map(|v| v as f32) }
}

impl Body {
    pub fn new() -> Body {
        let mut stance = Stance::default();
        stance.legs.begin(Some(movement::RUN));
        stance.legs.from = Some(movement::RUN);
        Body { stance, bones: None, face: [0, 0] }
    }

    /// One pass further. A new movement grows out of the one before.
    pub fn pose(&mut self, movements: &Movements, movement: usize, course: i32, frame: &Frame) {
        if self.stance.legs.movement != Some(movement) {
            self.stance.legs.begin(Some(movement));
        }
        self.stance.legs.picture = movements.picture(movement, course);
        self.stance.pose(&movements.all, &movements.skeleton, frame);
        let now = self.stance.bones;
        self.bones = Some([self.bones.map_or(now, |[_, before]| before), now]);
    }

    /// Draws it over what is there, `part` of the way from the pass before to this one.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, company: &Company, shown: Shown, solid: i32, part: f32, window: (u32, u32)) {
        const AHEAD: f32 = 1000.0;
        /// This rank has eyes and mouth of its own. All others smile.
        const COMMANDO: i32 = 4;
        let Some([before, now]) = &self.bones else { return };
        let figure = Figure {
            id: ThingId(0),
            feet: [0.0; 3],
            bones: *now,
            nation: shown.nation,
            build: usize::try_from(shown.rank).ok().and_then(|rank| BUILDS.get(rank)).copied().unwrap_or(BUILDS[0]),
            weapon: None,
            pack: None,
            face: if shown.rank == COMMANDO { [5, 6] } else { self.face },
            solid,
            shadow: None,
            is_drawn: true,
        };
        renderer.clear(None, Some(1.0), None);
        renderer.set_view(&eye(window).view(window));
        let mut pigs = company.pigs.borrow_mut();
        pigs.go_on(gpu, renderer);
        pigs.draw(gpu, renderer, &company.painter, &figure, &between(before, now, part), AHEAD);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Squad,
    /// There only the clothes change.
    Team,
}

/// Out of sight, on a screen 820 high.
const BELOW: i32 = 1500;

impl Spot {
    /// Left and top of the barrel, and the place of the pig.
    fn places(self) -> ([i32; 2], [i32; 2]) {
        match self {
            Spot::Squad => ([220, 318], [290, 405]),
            Spot::Team => ([60, 271], [-41, 331]),
        }
    }
}

/// How far down both stand from where the numbers of [`Spot`] are meant.
fn lines(height: i32) -> i32 {
    const MIDDLE: i32 = 351;
    height * 480 / 820 - MIDDLE
}

pub struct Stand {
    spot: Spot,
    body: Body,
    shown: Option<Shown>,
    /// Of the squad. `None` after two have changed their places: then nobody is seen.
    member: Option<usize>,
    height: Slide,
    was: i32,
    movement: usize,
    course: i32,
    turn: i32,
    is_leaving: bool,
}

impl Stand {
    pub fn new(spot: Spot) -> Stand {
        Stand {
            spot,
            body: Body::new(),
            shown: None,
            member: None,
            height: Slide::new(BELOW),
            was: BELOW,
            movement: movement::BREATHE,
            course: 0,
            turn: 0,
            is_leaving: false,
        }
    }

    /// One pass. `wanted`: the member under the cursor and how it looks; for the choice of the team 0 and rank 1.
    pub fn step(&mut self, wanted: Option<(usize, Shown)>, movements: &Movements, random: &mut Random) {
        self.was = self.height.at;
        match self.spot {
            Spot::Squad => self.go_to_member(wanted),
            Spot::Team => self.go_to_nation(wanted),
        }
        if self.shown.is_none() {
            return;
        }
        self.go_on(movements, random);
        let frame = frame(self.place(), self.turn);
        self.body.pose(movements, self.movement, self.course, &frame);
    }

    /// The next pig waits until the one before is gone.
    fn go_to_member(&mut self, wanted: Option<(usize, Shown)>) {
        const REST: i32 = 470;
        const DOWN: i32 = 1800;
        const OUT_OF_SIGHT: i32 = 1400;
        if self.is_leaving {
            return self.height.pull(BELOW, [7, 80]);
        }
        if self.shown.is_some() && self.member.is_some() && self.member == wanted.map(|(member, _)| member) {
            return self.height.swing(REST, [7, 14, 50]);
        }
        self.height.pull(DOWN, [7, 200]);
        if self.height.at > OUT_OF_SIGHT {
            let next = if self.shown.is_none() { wanted } else { None };
            (self.member, self.shown) = next.unzip();
        }
    }

    fn go_to_nation(&mut self, wanted: Option<(usize, Shown)>) {
        const REST: i32 = 600;
        const DOWN: i32 = 2000;
        // Here its speed is forgotten in every pass.
        self.height.halt();
        if self.is_leaving {
            return self.height.pull(DOWN, [10, 200]);
        }
        self.height.swing(REST, [10, 14, 70]);
        (self.member, self.shown) = wanted.unzip();
    }

    /// A pig was promoted, and stands there in its new clothes at once.
    pub fn change_clothes(&mut self, member: usize, shown: Shown) {
        (self.member, self.shown) = (Some(member), Some(shown));
    }

    /// Two pigs have changed their places.
    pub fn lose_sight(&mut self) {
        self.member = None;
    }

    pub fn leave(&mut self) {
        self.is_leaving = true;
    }

    fn go_on(&mut self, movements: &Movements, random: &mut Random) {
        /// How far a pig turns while a movement goes round, of [`STEPS`].
        const TURNS: i32 = 489;
        let pace = movements.pace(self.movement);
        self.course += pace;
        match self.movement {
            movement::TURN_RIGHT => self.turn -= pace * TURNS / STEPS,
            movement::TURN_LEFT => self.turn += pace * TURNS / STEPS,
            _ => {}
        }
        if self.course < STEPS {
            return;
        }
        self.course %= STEPS;
        if self.movement != movement::BREATHE {
            self.movement = movement::BREATHE;
            return;
        }
        if random.below(8) != 0 {
            return;
        }
        self.movement = if random.below(8) == 0 {
            movement::SILLY[random.below(4) as usize]
        } else if random.below(3) != 0 {
            movement::SMALL[random.below(4) as usize]
        } else if self.turn == 0 {
            [movement::TURN_RIGHT, movement::TURN_LEFT][random.below(2) as usize]
        } else if self.turn < 0 {
            movement::TURN_LEFT
        } else {
            movement::TURN_RIGHT
        };
    }

    fn place(&self) -> [i32; 3] {
        const AHEAD: i32 = 1000;
        const MIDDLE: [i32; 2] = [294, 320];
        let (_, [x, y]) = self.spot.places();
        let y = y + lines(self.height.at) * 640 / 480;
        [x - MIDDLE[0], (MIDDLE[1] - y) * 2 * 3 / 4, AHEAD]
    }

    fn is_seen(&self) -> bool {
        self.shown.is_some() && self.member.is_some()
    }

    /// It stands on the background, below the pig and everything else. `picture`: its number on the sheet of the page.
    pub(super) fn draw_barrel(&self, brush: &mut Brush, picture: u16, part: f32) {
        const STAVES: f32 = 18.0;
        const COUNT: usize = 30;
        const BELOW_TOP: f32 = 110.0;
        if !self.is_seen() {
            return;
        }
        let ([x, y], _) = self.spot.places();
        let (was, is) = (lines(self.was) as f32, lines(self.height.at) as f32);
        let (x, y) = (x as f32, y as f32 + was + (is - was) * part);
        let [width, height] = brush.size(picture);
        brush.put(picture, [x, y]);
        for i in 0..COUNT {
            let place = [x, y + BELOW_TOP + STAVES * i as f32, width, STAVES];
            brush.part(picture, [0.0, height - STAVES, width, height], place, Mirror::NONE);
        }
    }

    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, company: &Company, part: f32, window: (u32, u32)) {
        const SOLID: i32 = 255;
        if let Some(shown) = self.shown.filter(|_| self.is_seen()) {
            self.body.draw(gpu, renderer, company, shown, SOLID, part, window);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// As long as the real ones.
    pub fn movements() -> Movements {
        let length = |movement: usize| match movement {
            movement::RUN => 17,
            movement::BREATHE => 36,
            movement::STOP => 61,
            movement::TURN_RIGHT | movement::TURN_LEFT => 31,
            _ => 40,
        };
        let pose = Pose { place: [0; 3], turns: [[0.0; 3]; BONES] };
        Movements { all: (0..93).map(|movement| vec![pose.clone(); length(movement)]).collect(), skeleton: [Bone { parent: 0, place: [0; 3] }; BONES] }
    }

    const FIRST: Shown = Shown { nation: 0, rank: 0 };

    fn stand(passes: usize) -> Stand {
        let mut stand = Stand::new(Spot::Squad);
        (0..passes).for_each(|_| stand.step(Some((0, FIRST)), &movements(), &mut Random(1)));
        stand
    }

    #[test]
    fn it_comes_up_from_below() {
        let heights: Vec<i32> = (1..=11).map(|passes| stand(passes).height.at).collect();
        assert_eq!(heights, [1514, 998, 700, 550, 476, 448, 449, 459, 467, 471, 470]);
        let [x, y, ahead] = stand(11).place();
        assert_eq!([x, y, ahead], [-4, 24, 1000]);
        let [x, y, _] = eye((640, 480)).on_screen([x as f32, (y - 65) as f32, ahead as f32]).unwrap();
        assert!((x - 318.1).abs() < 0.1 && (y - 283.7).abs() < 0.1, "{x} {y}");
    }

    #[test]
    fn the_next_pig_waits_until_the_first_is_gone() {
        let (mut stand, movements, mut random) = (stand(20), movements(), Random(1));
        let other = Shown { nation: 0, rank: 5 };
        let mut passes = 0;
        while stand.member != Some(3) {
            stand.step(Some((3, other)), &movements, &mut random);
            assert!(stand.shown != Some(other) || stand.height.at > 1400);
            passes += 1;
            assert!(passes < 60);
        }
        stand.change_clothes(3, FIRST);
        assert!(stand.is_seen());
        stand.lose_sight();
        assert!(!stand.is_seen());
        (0..60).for_each(|_| stand.step(None, &movements, &mut random));
        assert_eq!((stand.shown, stand.height.at), (None, 1800));
    }

    #[test]
    fn movements_go_round() {
        let movements = movements();
        assert_eq!([movement::BREATHE, movement::TURN_LEFT].map(|movement| movements.pace(movement)), [75, 88]);
        assert_eq!([0, 113, 114, 4095].map(|course| movements.picture(movement::BREATHE, course)), [0, 0, 1, 36]);
        let mut stand = stand(20);
        (stand.movement, stand.course) = (movement::TURN_LEFT, 0);
        (0..47).for_each(|_| stand.go_on(&movements, &mut Random(1)));
        assert_eq!((stand.movement, stand.turn), (movement::BREATHE, 470));
    }

    #[test]
    fn it_looks_at_us() {
        assert_eq!(frame([0; 3], 0).turn, [[0.0, 0.0, -1.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]]);
    }
}
