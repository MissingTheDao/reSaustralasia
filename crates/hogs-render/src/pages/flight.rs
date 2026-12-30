//! What flies about in the menus: points, sparks and steam. All of it is light on the page.

use hogs_sim::random::Random;

use super::entrance::PageKind;
use super::Brush;

/// Numbers in the archive [`PICTURES`].
mod picture {
    pub const POINT: u16 = 1;
    pub const SPARK: u16 = 2;
    pub const STEAM: u16 = 3;
}

/// Textures for the sheet of a page.
pub const PICTURES: &str = "language/tims/fefxtims.mtd";
/// So many are in it.
pub const COUNT: u16 = 4;

/// Now, and a pass ago. Heights are counted in lines of a screen half as high.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Trail {
    at: [i32; 2],
    was: [i32; 2],
}

impl Trail {
    const fn new(at: [i32; 2]) -> Trail {
        Trail { at, was: at }
    }

    fn draw(&self, brush: &mut Brush, picture: u16, size: i32, [red, green, blue]: [i32; 3], part: f32) {
        let [x, y] = [0, 1].map(|i| self.was[i] as f32 + (self.at[i] - self.was[i]) as f32 * part);
        let size = size as f32;
        let colour = [red as u8, green as u8, blue as u8, 255];
        brush.stretched(picture, [x - size / 2.0, 2.0 * y - size / 2.0, size, size], colour);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Steam,
    /// Sparks from the rails.
    Burst,
}

impl Sort {
    /// How long a wisp lives, how many there are at most, and how many come in a pass.
    fn numbers(self) -> (i32, usize, usize) {
        match self {
            Sort::Steam => (25, 20, 1),
            Sort::Burst => (8, 32, 4),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wisp {
    trail: Trail,
    way: [i32; 2],
    age: i32,
}

#[derive(Debug, Clone, PartialEq)]
struct Source {
    sort: Sort,
    at: [i32; 2],
    way: [i32; 2],
    age: i32,
    wisps: Vec<Wisp>,
}

impl Source {
    fn new(sort: Sort, [x, y, aside, down]: [i32; 4]) -> Source {
        Source { sort, at: [x, y], way: [aside, down], age: 0, wisps: Vec::new() }
    }

    /// `false`: it has gone out. While a page is busy wisps fade three times as fast, and no new ones come.
    fn step(&mut self, is_calm: bool, random: &mut Random) -> bool {
        const STEAM_LASTS: i32 = 50;
        let (life, most, count) = self.sort.numbers();
        let rises = self.age % 2 == 0;
        for wisp in &mut self.wisps {
            wisp.trail.was = wisp.trail.at;
            wisp.age += if is_calm { 1 } else { 3 };
            let (spread, middle) = if self.sort == Sort::Steam { (3, 1) } else { (4, 2) };
            for i in 0..2 {
                wisp.trail.at[i] += wisp.way[i] + random.below(spread) - middle;
            }
            match self.sort {
                Sort::Steam if rises => wisp.way[1] -= 1,
                Sort::Steam => {}
                Sort::Burst => wisp.way[1] += 1,
            }
        }
        self.wisps.retain(|wisp| wisp.age < life);
        self.age += 1;
        if self.sort == Sort::Burst && !(is_calm && self.age < life) || self.age > STEAM_LASTS {
            return false;
        }
        if is_calm && self.age < life {
            for _ in 0..count {
                let mut near = |value: i32, around: i32| value + random.below(2 * around + 1) - around;
                let (at, way) = match self.sort {
                    Sort::Steam => (self.at.map(|v| near(v, 3)), self.way),
                    Sort::Burst => (self.at.map(|v| near(v, 4)), self.way.map(|v| near(v, 4))),
                };
                if self.wisps.len() < most {
                    self.wisps.push(Wisp { trail: Trail::new(at), way, age: 0 });
                }
            }
        }
        true
    }

    fn draw(&self, brush: &mut Brush, first: u16, part: f32) {
        for wisp in &self.wisps {
            let of_life = |from: i32, by: i32| from + by * wisp.age / self.sort.numbers().0;
            let (size, colour) = match self.sort {
                Sort::Steam => (2 * of_life(20, 70), [of_life(80, -80); 3]),
                Sort::Burst => (2 * of_life(4, -2), [of_life(127, -47), of_life(120, -110), of_life(50, -50)]),
            };
            wisp.trail.draw(brush, first + picture::STEAM, size, colour, part);
        }
    }
}

/// A won one flies to the pig in the middle, a spent one falls behind the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Point {
    trail: Trail,
    speed: [i32; 2],
    age: i32,
    is_spent: bool,
}

const PIG: [i32; 2] = [323, 189];

impl Point {
    fn new(is_spent: bool, random: &mut Random) -> Point {
        let at = if is_spent { PIG } else { [320 + random.below(200), -20] };
        Point { trail: Trail::new(at), speed: [0; 2], age: 0, is_spent }
    }

    /// `true`: it is there.
    fn step(&mut self, random: &mut Random) -> bool {
        const BOARD: [i32; 2] = [320, 320];
        const BEHIND_BOARD: i32 = 300;
        const NEAR: i32 = 6;
        let goal = if self.is_spent { BOARD } else { PIG };
        self.trail.was = self.trail.at;
        for i in 0..2 {
            let (at, speed) = (&mut self.trail.at[i], &mut self.speed[i]);
            *at += *speed;
            *speed += if *at < goal[i] { 5 } else { -5 };
            *speed = (*speed + random.below(13) - 6) * 100 / 128;
            if (*at - goal[i]).abs() < NEAR {
                *at = goal[i];
            }
        }
        self.age += 1;
        if self.is_spent { self.trail.at[1] > BEHIND_BOARD } else { self.trail.at == goal }
    }
}

/// All that flies on one page.
#[derive(Debug, Clone, Default)]
pub struct Flight {
    sparks: Vec<(Trail, usize)>,
    sources: Vec<Source>,
    points: Vec<Point>,
    /// Won points that wait for those before them, and spent ones.
    waiting: [i32; 2],
    heard: Vec<(i32, i16)>,
}

/// How large and how bright a spark is in each pass of its life.
const SPARK: [(i32, i32); 8] = [(4, 40), (8, 80), (12, 120), (16, 150), (16, 150), (12, 120), (8, 80), (4, 40)];

impl Flight {
    /// Points that were won, or spent, begin to fly one after the other.
    pub fn send(&mut self, count: u8, is_spent: bool, random: &mut Random) {
        if count > 0 {
            self.waiting[usize::from(is_spent)] += i32::from(count) - 1;
            self.points.push(Point::new(is_spent, random));
        }
    }

    /// Won points that have not come yet. The page leaves them out.
    pub fn coming(&self) -> i16 {
        (self.points.iter().filter(|point| !point.is_spent).count() as i32 + self.waiting[0]) as i16
    }

    /// Steam from both sides, whenever the page of the squad comes or goes.
    pub fn greet_squad(&mut self, random: &mut Random) {
        for from in [[600, 0, -5, 5], [40, 256, 3, -5]] {
            self.let_off_steam(from, random);
        }
    }

    fn let_off_steam(&mut self, from: [i32; 4], random: &mut Random) {
        self.heard.push((25 + random.below(2), 50));
        self.sources.push(Source::new(Sort::Steam, from));
    }

    /// One pass. `page` is the uppermost one, the other two its entrance knows. Gives number and volume of what is heard.
    pub fn step(&mut self, page: PageKind, is_calm: bool, strikes_sparks: bool, random: &mut Random) -> Vec<(i32, i16)> {
        if strikes_sparks {
            self.strike(page);
        }
        for (_, age) in &mut self.sparks {
            *age += 1;
        }
        self.sparks.retain(|&(_, age)| age < SPARK.len());
        self.sources.retain_mut(|source| source.step(is_calm, random));
        self.step_points(random);
        if is_calm {
            self.play(page, random);
        }
        std::mem::take(&mut self.heard)
    }

    /// Where the boards run along their rails.
    fn strike(&mut self, page: PageKind) {
        let places: &[[i32; 4]] = match page {
            PageKind::Main => &[[21, 125, 10, 0], [631, 104, -10, 0], [631, 158, -10, 0]],
            PageKind::Team => &[[600, 110, -5, 0], [600, 189, -5, 0]],
            _ => return,
        };
        if !self.sources.iter().any(|source| source.sort == Sort::Burst) {
            self.heard.push((24, 30));
        }
        self.sources.extend(places.iter().map(|&from| Source::new(Sort::Burst, from)));
    }

    fn step_points(&mut self, random: &mut Random) {
        const APART: i32 = 5;
        const ARRIVES: (i32, i16) = (23, 100);
        const FALLS: (i32, i16) = (22, 100);
        const AROUND: i32 = 5;
        let mut points = std::mem::take(&mut self.points);
        points.retain_mut(|point| {
            let waiting = &mut self.waiting[usize::from(point.is_spent)];
            if point.age == APART && *waiting > 0 {
                *waiting -= 1;
                self.points.push(Point::new(point.is_spent, random));
            }
            let is_there = point.step(random);
            if is_there {
                self.heard.push(if point.is_spent { FALLS } else { ARRIVES });
            }
            let place = point.trail.at.map(|v| v + random.below(2 * AROUND + 1) - AROUND);
            self.sparks.push((Trail::new(place), 0));
            !is_there
        });
        self.points.extend(points);
    }

    /// Now and then something glitters, and the main menu lets off steam.
    fn play(&mut self, page: PageKind, random: &mut Random) {
        const STEAMS: i32 = 120;
        const PIPES: [[i32; 4]; 2] = [[20, 117, 12, 0], [620, 117, -12, 0]];
        let (seldom, places): (i32, &[[i32; 2]]) = match page {
            PageKind::Letters => (105, &[[388, 61], [276, 31], [405, 182]]),
            PageKind::Main => (90, &[[22, 173], [100, 76], [189, 112], [345, 85], [510, 114]]),
            PageKind::Team => (90, &[[546, 206], [593, 90], [447, 82], [394, 75], [301, 207], [96, 19]]),
            PageKind::Squad => (105, &[[436, 227], [435, 197], [351, 157], [37, 33], [185, 23]]),
            _ => return,
        };
        if random.below(seldom) == 0 {
            let place = places[random.below(places.len() as i32) as usize];
            self.sparks.push((Trail::new(place), 0));
        }
        if page == PageKind::Main && random.below(STEAMS) == 0 {
            let pipe = PIPES[random.below(2) as usize];
            self.let_off_steam(pipe, random);
        }
    }

    /// `first`: where [`PICTURES`] begin on the sheet of the page. What this draws belongs into the light over the whole page.
    pub(super) fn draw(&self, brush: &mut Brush, first: u16, part: f32) {
        const POINT: i32 = 40;
        const HALF_BRIGHT: [i32; 3] = [127; 3];
        for (trail, age) in &self.sparks {
            let (size, bright) = SPARK[*age];
            trail.draw(brush, first + picture::SPARK, size, [bright; 3], part);
        }
        self.sources.iter().for_each(|source| source.draw(brush, first, part));
        for point in &self.points {
            let beside = |[x, y]: [i32; 2]| [x - 10, y - 10];
            let trail = Trail { at: beside(point.trail.at), was: beside(point.trail.was) };
            trail.draw(brush, first + picture::POINT, POINT, HALF_BRIGHT, part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_come_one_after_the_other() {
        let (mut flight, mut random) = (Flight::default(), Random(1));
        flight.send(3, false, &mut random);
        assert_eq!((flight.points.len(), flight.coming()), (1, 3));
        let mut arrived = 0;
        for pass in 0..2000 {
            let heard = flight.step(PageKind::Deeds, true, false, &mut random);
            arrived += heard.iter().filter(|sound| sound.0 == 23).count();
            assert_eq!(arrived as i16 + flight.coming(), 3);
            assert!(pass != 5 || flight.points.len() == 2);
        }
        assert_eq!((arrived, flight.sparks.len()), (3, 0));
    }

    #[test]
    fn steam_and_sparks_go_out() {
        let (mut flight, mut random) = (Flight::default(), Random(1));
        flight.greet_squad(&mut random);
        assert_eq!(flight.step(PageKind::Team, true, true, &mut random).len(), 3);
        assert_eq!(flight.sources.iter().map(|source| source.wisps.len()).collect::<Vec<_>>(), [1, 1, 4, 4]);
        (0..60).for_each(|_| drop(flight.step(PageKind::Deeds, true, false, &mut random)));
        assert!(flight.sources.is_empty());
    }
}
