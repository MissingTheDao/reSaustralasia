//! What lies about on a map made by chance: mines, and vehicles and pillboxes on flat places.

use hogs_formats::objects::Object;
use hogs_formats::random_map::RandomMap;

use crate::math::whole;
use crate::random::Random;
use crate::waves::Waves;

use super::cover::Cover;
use super::land::{Land, TILES};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mines(pub Vec<bool>);

fn index(at: [i32; 2]) -> Option<usize> {
    at.iter().all(|v| (0..TILES).contains(v)).then_some((at[1] * TILES + at[0]) as usize)
}

/// How far from the middle of a circle. `wave`: sine or cosine of the angle.
fn away(wave: f64, radius: i32) -> i32 {
    const WHOLE: f64 = 4096.0;
    whole((wave * WHOLE) as f32) as i32 * radius / WHOLE as i32
}

/// Angles in 4096ths of a turn. The original has different factors for both.
fn sine(angle: i32) -> f64 {
    const STEP: f64 = 0.000_766_990_405_273_437_5;
    f64::from((f64::from(angle * 2) * STEP) as f32).sine()
}

fn cosine(angle: i32) -> f64 {
    const PART: f64 = 1.0 / 4096.0;
    const TURN: f64 = 6.283_185_4;
    f64::from((f64::from(angle) * PART * TURN) as f32).cosine()
}

impl Mines {
    /// On a mirrored map each figure has another one opposite, though not always of the same sort.
    pub fn lay(count: i32, is_mirrored: bool, random: &mut Random) -> Mines {
        let mut mines = Mines(vec![false; (TILES * TILES) as usize]);
        for _ in 0..count {
            let size = random.below(10) + 5;
            let middle = [0; 2].map(|_| (random.draw() & 0x1f) + 0x10);
            mines.lay_figure(middle, size, random);
            if is_mirrored {
                mines.lay_figure(middle.map(|v| TILES - 1 - v), size, random);
            }
        }
        mines
    }

    pub fn is_at(&self, at: [i32; 2]) -> bool {
        index(at).is_some_and(|index| self.0[index])
    }

    pub fn set(&mut self, at: [i32; 2], is_mined: bool) {
        if let Some(index) = index(at) {
            self.0[index] = is_mined;
        }
    }

    /// A heap, or with gaps a ring or a row through the whole map.
    fn lay_figure(&mut self, middle @ [x, y]: [i32; 2], size: i32, random: &mut Random) {
        match random.below(100) {
            91.. => self.lay_heap(middle, size / 2),
            11.. => {
                self.lay_ring(middle, size);
                self.open_ring(middle, size, random);
            }
            _ if random.draw() & 1 == 0 => self.lay_row(|along| [along, y], random),
            _ => self.lay_row(|along| [x, along], random),
        }
    }

    fn lay_heap(&mut self, [x, y]: [i32; 2], radius: i32) {
        for angle in (0..2048).step_by(4) {
            let half = away(sine(angle), radius);
            (x - half..x + half).for_each(|x| self.set([x, y + away(cosine(angle), radius)], true));
        }
    }

    fn lay_ring(&mut self, [x, y]: [i32; 2], radius: i32) {
        for angle in (0..2048).step_by(8) {
            let half = away(sine(angle), radius);
            for x in [x + half, x - half] {
                self.set([x, y + away(cosine(angle), radius)], true);
            }
        }
    }

    fn open_ring(&mut self, [x, y]: [i32; 2], radius: i32, random: &mut Random) {
        const GAPS: usize = 4;
        for _ in 0..GAPS {
            let from = random.draw() & 0xfff;
            for angle in (from..from + 128).step_by(8) {
                self.set([x + away(cosine(angle), radius), y + away(sine(angle), radius)], false);
            }
        }
    }

    fn lay_row(&mut self, tile: impl Fn(i32) -> [i32; 2], random: &mut Random) {
        const GAPS: usize = 4;
        const WIDTH: i32 = 4;
        (0..TILES).for_each(|along| self.set(tile(along), true));
        for _ in 0..GAPS {
            let from = random.below(48) + 8;
            (from..from + WIDTH).for_each(|along| self.set(tile(along), false));
        }
    }
}

/// Where many pigs play there are fewer vehicles.
pub fn vehicle_count(wanted: i32, pigs: i32) -> i32 {
    const USUAL: i32 = 8;
    if pigs > USUAL { (wanted + (USUAL - pigs) * 2).max(0) } else { wanted }
}

/// Tiles for them, and flat ground below. Those that find no place are left out.
pub fn vehicles(count: i32, land: &mut Land, cover: &Cover, avoids_ice: bool, random: &mut Random) -> Vec<[i32; 2]> {
    let mut placed = Vec::new();
    for _ in 0..count {
        if let Some(at) = find_place(&placed, land, cover, avoids_ice, random) {
            land.flatten(at.map(|v| v as usize), cover);
            placed.push(at);
        }
    }
    placed
}

fn find_place(placed: &[[i32; 2]], land: &Land, cover: &Cover, avoids_ice: bool, random: &mut Random) -> Option<[i32; 2]> {
    const LONGEST_SEARCH: usize = 200;
    const ICE: u8 = 11;
    const APART: i32 = 8;
    const FROM_WATER: i32 = 6;
    const STEEPEST: u32 = 300;
    let is_good = |at: [i32; 2]| {
        let [x, y] = at;
        let is_near = placed.iter().any(|other| (0..2).all(|i| (at[i] - other[i]).abs() < APART));
        let is_wet = || (-FROM_WATER..=FROM_WATER).any(|dx| (-FROM_WATER..=FROM_WATER).any(|dy| cover.is_wet([x + dx, y + dy])));
        let height = |dx, dy| land.height([x + dx, y + dy].map(|v| v as usize));
        let is_flat = || [height(1, 0), height(0, 1), height(1, 1)].into_iter().all(|other| height(0, 0).abs_diff(other) <= STEEPEST);
        !is_near && !is_wet() && is_flat() && !(avoids_ice && cover.look(at) == ICE)
    };
    // One try more than counts.
    let found = (0..=LONGEST_SEARCH).find_map(|tried| {
        let at = [0; 2].map(|_| (random.draw() & 0x1f) + 0x10);
        is_good(at).then_some((tried, at))
    });
    found.filter(|&(tried, _)| tried < LONGEST_SEARCH).map(|(_, at)| at)
}

/// Things for the places that were found, drawn by lot from the pattern's list.
pub fn objects(places: &[[i32; 2]], land: &Land, pattern: &RandomMap, models: &[Object], random: &mut Random) -> Vec<Object> {
    let names = &pattern.large_objects;
    let object = |&[x, y]: &[i32; 2]| {
        let name = &names[random.below(names.len() as i32) as usize];
        let angle = (random.draw() & 0xfff) as i16;
        // A name that is not there gets the last one.
        let model = models.iter().find(|model| model.name.eq_ignore_ascii_case(name)).or(models.last())?;
        let height = land.height([x, y].map(|v| v as usize)) as i16;
        let half = (model.body.size[1] as i16).wrapping_mul(0x20);
        let along = |tiles: i32| (tiles * 0x200) as i16;
        Some(Object { place: [along(x - 0x20), height.wrapping_add(half), along(0x20 - y)], angle, ..model.clone() })
    };
    places.iter().filter_map(object).collect()
}
