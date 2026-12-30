//! The heights of a map made by chance: many flat blocks are piled up at places drawn by lot, then the whole is stretched and smoothed.

use crate::random::Random;

use super::cover::Cover;

/// Corners along one side. There are two more than a map needs.
pub const CORNERS: usize = 66;
/// Tiles along one side of the map.
pub const TILES: i32 = 64;
/// The bottom, and all around the map.
const LOWEST: u32 = 1000;

/// How high the highest hills are.
pub fn top(height: i32) -> u32 {
    (height * 600 + 4000) as u32
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Land {
    pub heights: Vec<u32>,
}

pub(super) fn tile_corners([x, y]: [usize; 2]) -> [[usize; 2]; 4] {
    [[x, y], [x + 1, y], [x, y + 1], [x + 1, y + 1]]
}

fn index([x, y]: [usize; 2]) -> usize {
    y * CORNERS + x
}

impl Land {
    pub fn height(&self, at: [usize; 2]) -> u32 {
        self.heights[index(at)]
    }

    /// `mirrored`: for how many sides the land is the same.
    pub fn pile(calmness: i32, mirrored: Option<usize>, random: &mut Random) -> Land {
        const FIRST: i32 = 40;
        const SMALLER: i32 = 5;
        let mut land = Land { heights: vec![0; CORNERS * CORNERS] };
        let mut size = FIRST;
        while size > 0 {
            let along = (12 - calmness) * 8 / size;
            let mut count = along * along * 2;
            let height = (size * 2 + 1) as u32;
            // Large blocks become more and smaller ones, which stay as high.
            while size > 9 {
                count *= 4;
                size /= 2;
            }
            let mut done = 0;
            while done < count {
                let at = [0; 2].map(|_| random.draw() & 0x3f);
                let there = at.map(|v| CORNERS as i32 - 1 - size - v);
                let copies: &[[i32; 2]] = match mirrored {
                    Some(2) => &[there],
                    Some(3 | 4) => &[[there[0], at[1]], [at[0], there[1]], there],
                    _ => &[],
                };
                land.add(height, at, size);
                copies.iter().for_each(|&copy| land.add(height, copy, size));
                done += 1 + copies.len() as i32;
            }
            size /= SMALLER;
        }
        land
    }

    /// Raises a block. What goes over one edge comes in at the other.
    fn add(&mut self, height: u32, [x, y]: [i32; 2], size: i32) {
        for x in x..x + size {
            for y in y..y + size {
                self.heights[index([x, y].map(|v| v.rem_euclid(CORNERS as i32) as usize))] += height;
            }
        }
    }

    pub(super) fn lowest_and_highest(&self) -> (u32, u32) {
        self.heights.iter().fold((u32::MAX, 0), |(low, high), &height| (low.min(height), high.max(height)))
    }

    /// So that the heights go from the bottom to `top`.
    pub fn stretch(&mut self, top: u32) {
        let (low, high) = self.lowest_and_highest();
        let range = (high - low).max(1);
        for height in &mut self.heights {
            *height = (*height - low).wrapping_mul(top.wrapping_sub(LOWEST)) / range + LOWEST;
        }
    }

    /// Every corner takes something from those around it. The edge goes down to the bottom.
    pub fn smooth(&mut self) {
        const LAST: usize = CORNERS - 1;
        for i in 0..CORNERS {
            [[i, 0], [i, LAST], [0, i], [LAST, i]].into_iter().for_each(|at| self.heights[index(at)] = LOWEST);
        }
        let before = self.clone();
        for x in 1..LAST {
            for y in 1..LAST {
                self.heights[index([x, y])] = before.around([x, y], 2);
            }
        }
    }

    /// The mean of a corner, which counts `weight` times, and the eight around it.
    fn around(&self, [x, y]: [usize; 2], weight: u32) -> u32 {
        let nine = (y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| [x, y]));
        let sum = nine.map(|at| self.height(at)).fold(0, u32::wrapping_add);
        sum.wrapping_add(self.height([x, y]).wrapping_mul(weight - 1)) / (weight + 8)
    }

    /// Water covers so many of thirteen parts of the middle. Gives back how high it stands.
    pub fn flood(&mut self, parts: i32, top: u32) -> u32 {
        const FROM: usize = 8;
        const LOOKED_AT: usize = 49;
        let wanted = parts * (LOOKED_AT * LOOKED_AT) as i32 / 13;
        let square = FROM..FROM + LOOKED_AT;
        let (mut low, mut high) = (LOWEST as i32, top as i32);
        loop {
            let level = (low + high) / 2;
            let covered: usize = square.clone().map(|x| square.clone().filter(|&y| tile_corners([x, y]).iter().all(|&at| self.height(at) <= level as u32)).count()).sum();
            if (covered as i32) < wanted {
                low = level;
            } else {
                high = level;
            }
            if (high - low).abs() <= 1 {
                self.heights.iter_mut().for_each(|height| *height = (*height).max(level as u32));
                return level as u32;
            }
        }
    }

    /// Makes a flat place for something large, with a soft slope around it. Shores stay as they are.
    pub fn flatten(&mut self, [x, y]: [usize; 2], cover: &Cover) {
        const FLAT: i32 = 3;
        const SLOPE: i32 = 2 * FLAT;
        let there = move |dx: i32, dy: i32| [x as i32 + dx, y as i32 + dy];
        let flat = move || (-FLAT..=FLAT).flat_map(move |dx| (-FLAT..=FLAT).map(move |dy| there(dx, dy).map(|v| v as usize)));
        let sum: u32 = flat().map(|at| self.height(at)).sum();
        let mean = sum / flat().count() as u32;
        flat().for_each(|at| self.heights[index(at)] = mean);
        let before = self.clone();
        for dx in -SLOPE..=SLOPE {
            for dy in -SLOPE..=SLOPE {
                let weight = match dx.abs().max(dy.abs()) {
                    ..FLAT => continue,
                    FLAT => 10,
                    SLOPE => 20,
                    _ => 1,
                };
                let at = there(dx, dy);
                if at.iter().all(|v| (1..TILES).contains(v)) && !cover.has_shore(at) {
                    let at = at.map(|v| v as usize);
                    self.heights[index(at)] = before.around(at, weight);
                }
            }
        }
    }
}
