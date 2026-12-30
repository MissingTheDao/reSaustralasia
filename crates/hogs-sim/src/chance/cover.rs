//! What covers the ground of a map made by chance. The first two sorts of ground lie everywhere, the third is water, lava or ice, and
//! the others come in spots. Wherever two sorts meet the picture is taken that fits best to its neighbours.

use hogs_formats::ground as file;
use hogs_formats::random_map::RandomMap;

use crate::random::Random;

use super::land::{tile_corners, Land, TILES};
use super::strew::Mines;

/// What a tile looks like, before one of four pictures is drawn for it. Below ten: only the first sort, only the second, and four ways
/// in which they meet. Then ten for each further sort: the sort it lies on, only itself, and how these meet.
pub type Look = u8;

const FIRST: Look = 0;
const SECOND: Look = 1;
const WATER: Look = 11;
const OF_ONE_SORT: Look = 10;
/// Marks: strewn just now, to be fitted, nothing yet.
const NEW: Look = 100;
const EDGE: Look = 200;
const UNKNOWN: Look = 255;

/// Tiles along one side, with one more all around the map.
const ROW: i32 = TILES + 2;
const ALL: usize = (ROW * ROW) as usize;

/// Kinds of ground that are water and lava.
const WET: [u8; 2] = [4, 11];

const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const AROUND: [[i32; 2]; 8] = [[-1, -1], [0, -1], [1, -1], [-1, 0], [1, 0], [-1, 1], [0, 1], [1, 1]];
/// Where the first sorts are looked for. One corner is forgotten: a fault of the original.
const NEARLY_AROUND: [[i32; 2]; 7] = [[-1, -1], [-1, 0], [1, 0], [0, -1], [0, 1], [1, -1], [1, 1]];

/// For both ends of each side of a picture whether the upper sort lies there.
const MEETINGS: [[[usize; 2]; 4]; 6] = [
    [[0, 0], [0, 0], [0, 0], [0, 0]],
    [[1, 1], [1, 1], [1, 1], [1, 1]],
    [[1, 1], [1, 1], [0, 0], [0, 0]],
    [[0, 0], [1, 1], [1, 0], [0, 0]],
    [[0, 1], [1, 1], [1, 0], [0, 0]],
    [[0, 1], [1, 1], [1, 1], [0, 0]],
];

pub struct Cover<'a> {
    pub pattern: &'a RandomMap,
    /// First all looks and then how each of them lies, in one row: the original goes over the edge, and finds the other side of the map
    /// there, or the first turns.
    pub cells: Vec<u8>,
}

fn by([x, y]: [i32; 2], [dx, dy]: [i32; 2]) -> [i32; 2] {
    [x + dx, y + dy]
}

/// Column by column.
fn tiles(count: i32) -> impl Iterator<Item = [i32; 2]> {
    (0..count).flat_map(move |x| (0..count).map(move |y| [x, y]))
}

fn index([x, y]: [i32; 2]) -> usize {
    usize::try_from((y + 1) * ROW + x + 1).unwrap_or(usize::MAX)
}

/// A tile with nothing but this sort.
fn plain(sort: usize) -> Look {
    if sort > 1 { sort as Look * OF_ONE_SORT - 9 } else { sort as Look }
}

impl<'a> Cover<'a> {
    pub fn new(pattern: &'a RandomMap) -> Cover<'a> {
        Cover { pattern, cells: vec![UNKNOWN; 2 * ALL] }
    }

    pub fn look(&self, at: [i32; 2]) -> Look {
        self.cells.get(index(at)).copied().unwrap_or(UNKNOWN)
    }

    fn turn(&self, at: [i32; 2]) -> u8 {
        self.cells.get(index(at).saturating_add(ALL)).copied().unwrap_or(UNKNOWN)
    }

    fn set_look(&mut self, at: [i32; 2], look: Look) {
        if let Some(cell) = self.cells.get_mut(index(at)) {
            *cell = look;
        }
    }

    fn set(&mut self, at: [i32; 2], look: Look, turn: u8) {
        self.set_look(at, look);
        if let Some(cell) = self.cells.get_mut(index(at).saturating_add(ALL)) {
            *cell = turn;
        }
    }

    /// On which sort of ground another one lies.
    fn lies_on(&self, sort: usize) -> usize {
        self.pattern.grounds.get(sort).and_then(|ground| ground.joins).unwrap_or(0) as usize
    }

    /// Everything but the spots. Fills the land with water, too.
    pub fn lay(&mut self, land: &mut Land, water: i32, top: u32, random: &mut Random) {
        /// With fewer pictures there are none for water.
        const WITH_WATER: u32 = 25;
        if self.pattern.texture_count >= WITH_WATER {
            let level = land.flood(water, top);
            self.fill_lakes(land, level, random);
        }
        self.cover_peaks(land, random);
        /// In forty thousand maps 58 were the most that was needed. Whatever is still bare then is fitted like an edge.
        const ROUNDS: usize = 5000;
        let _ = (0..ROUNDS).any(|_| self.spread(random));
        self.fit_all(random);
    }

    fn fill_lakes(&mut self, land: &Land, level: u32, random: &mut Random) {
        const CORNERS: i32 = TILES + 1;
        for at in tiles(CORNERS) {
            if tile_corners(at.map(|v| v as usize)).iter().all(|&corner| land.height(corner) == level) {
                self.set(at, WATER, random.below(7) as u8);
            }
        }
        for i in 0..CORNERS {
            for (inside, outside) in [([i, 0], [i, -1]), ([0, i], [-1, i])] {
                if self.look(inside) == WATER {
                    self.set_look(outside, WATER);
                }
            }
        }
        self.lay_shores(random);
    }

    fn lay_shores(&mut self, random: &mut Random) {
        const WATER_SORT: usize = 2;
        const LAST: i32 = TILES + 1;
        let below = self.lies_on(WATER_SORT) as Look;
        for at in tiles(LAST) {
            if self.look(at) != WATER || self.is_inside(at, WATER) {
                continue;
            }
            for there in AROUND.map(|side| by(at, side)) {
                if there.iter().all(|v| (0..=LAST).contains(v)) && self.look(there) == UNKNOWN {
                    self.set_look(there, below);
                }
            }
            self.set_look(at, EDGE);
        }
        for at in tiles(LAST) {
            if self.look(at) == EDGE {
                self.fit(at, OF_ONE_SORT, random);
            }
        }
    }

    /// Whether all around it is the same, or to be fitted to it.
    fn is_inside(&self, at: [i32; 2], look: Look) -> bool {
        AROUND.iter().all(|&side| [look, EDGE].contains(&self.look(by(at, side))))
    }

    /// The first sort lies on the highest twelfth.
    fn cover_peaks(&mut self, land: &Land, random: &mut Random) {
        let (low, high) = land.lowest_and_highest();
        let from = high - (high - low) / 12;
        for at in tiles(TILES) {
            if land.height(at.map(|v| v as usize)) > from && self.look(at) == UNKNOWN {
                self.set(at, FIRST, random.draw() as u8 & 7);
            }
        }
    }

    /// Lets the first two sorts grow by one tile, and strews new ones. Whether all was covered before.
    fn spread(&mut self, random: &mut Random) -> bool {
        let mut is_done = true;
        for at in tiles(TILES) {
            let [first, second] = [FIRST, SECOND].map(|look| NEARLY_AROUND.iter().any(|&side| self.look(by(at, side)) == look));
            let [new_first, new_second] = [FIRST, SECOND].map(|look| AROUND.iter().any(|&side| self.look(by(at, side)) == NEW + look));
            let look = self.look(at);
            let is_other = first && look == SECOND || second && look == FIRST;
            if is_other {
                self.set_look(at, UNKNOWN);
            } else if look != UNKNOWN {
                continue;
            }
            is_done = false;
            if first && second {
                self.set_look(at, EDGE);
                continue;
            }
            let grown = match () {
                _ if first && !new_second => FIRST,
                _ if second && !new_first => SECOND,
                _ => {
                    // A number is drawn even where nothing can begin.
                    let begins = random.below(20) == 0;
                    if !begins || first || second || new_first || new_second {
                        continue;
                    }
                    if random.below(3) == 0 { FIRST } else { SECOND }
                }
            };
            self.set(at, NEW + grown, random.draw() as u8 & 7);
        }
        for at in tiles(TILES) {
            let look = self.look(at);
            if (NEW..EDGE).contains(&look) {
                self.set_look(at, look - NEW);
            }
        }
        is_done
    }

    fn fit_all(&mut self, random: &mut Random) {
        for at in tiles(TILES) {
            if [EDGE, UNKNOWN].contains(&self.look(at)) {
                self.fit(at, FIRST, random);
            }
        }
    }

    /// Which sort lies at one end of a side.
    fn sort_at(&self, look: Look, turn: u8, side: usize, end: usize) -> usize {
        let (sort, number) = (usize::from(look / OF_ONE_SORT), usize::from(look % OF_ONE_SORT));
        let sorts = if sort == 0 { [0, 1] } else { [self.lies_on(sort + 1), sort + 1] };
        // Turned by quarters, and then perhaps mirrored.
        let mut side = side.wrapping_sub(usize::from(turn >> 1 & 3)) & 3;
        let mut end = end;
        if turn & 1 != 0 {
            side = side.wrapping_neg() & 3;
            if side % 2 == 0 {
                end = 1 - end;
            }
        }
        let meeting = MEETINGS.get(number).unwrap_or(&MEETINGS[0]);
        sorts[meeting[side][end]]
    }

    /// Gives a tile the picture that fits best to its neighbours, out of the six from `first` on.
    fn fit(&mut self, at: [i32; 2], first: Look, random: &mut Random) {
        const NOTHING_YET: usize = 100;
        let mut neighbours = [None; 4];
        for (side, there) in SIDES.map(|side| by(at, side)).into_iter().enumerate() {
            let look = self.look(there);
            if look != UNKNOWN && look != EDGE {
                let look = if look < NEW { look } else { look - NEW };
                // Seen from the other tile the ends are exchanged.
                neighbours[side] = Some([1, 0].map(|end| self.sort_at(look, self.turn(there), (side + 2) % 4, end)));
            }
        }
        let mut best = (NOTHING_YET, 0, 0);
        for look in first..first + MEETINGS.len() as Look {
            // How a picture of one sort lies does not matter.
            let turns = if look < first + 2 { 7..8 } else { 0..8 };
            for turn in turns {
                let wrong = |(side, sorts): (usize, &Option<[usize; 2]>)| sorts.map_or(0, |sorts| (0..2).filter(|&end| self.sort_at(look, turn, side, end) != sorts[end]).count());
                let wrong: usize = neighbours.iter().enumerate().map(wrong).sum();
                if wrong < best.0 || wrong == best.0 && random.below(3) != 0 {
                    best = (wrong, look, turn);
                }
            }
        }
        self.set(at, best.1, best.2);
    }

    /// Spots of other sorts, as the pattern wants them.
    pub fn strew_spots(&mut self, random: &mut Random) {
        const LONGEST_SEARCH: usize = 200;
        let pattern = self.pattern;
        for (sort, interior) in pattern.grounds.iter().enumerate().filter_map(|(sort, ground)| Some((sort, ground.interior?))) {
            let (look, target) = (plain(sort), plain(interior.target as usize));
            for _ in 0..interior.tries {
                // One try more than counts.
                let found = (0..=LONGEST_SEARCH).find_map(|tried| {
                    let at = [0; 2].map(|_| random.draw() & 0x3f);
                    (self.look(at) == target).then_some((tried, at))
                });
                if let Some((_, at)) = found.filter(|&(tried, _)| tried < LONGEST_SEARCH) {
                    self.set_look(at, look);
                    self.grow(at, target, interior.spread as i32, 0, random);
                }
            }
            (0..interior.wiggly.max(1)).for_each(|_| self.fray(look, random));
        }
    }

    /// A spot takes what is around it, and goes on from there with a chance of `spread` in a hundred.
    fn grow(&mut self, at: [i32; 2], target: Look, spread: i32, depth: usize, random: &mut Random) {
        const DEEPEST: usize = 40;
        if depth >= DEEPEST {
            return;
        }
        for x in -1..=1 {
            for y in -1..=1 {
                let there = by(at, [x, y]);
                if self.look(there) == target {
                    self.set_look(there, self.look(at));
                    if random.below(100) < spread {
                        self.grow(there, target, spread, depth + 1, random);
                    }
                }
            }
        }
    }

    /// Fits the edge of all spots of a sort to what is around, beginning in one of the four corners.
    fn fray(&mut self, look: Look, random: &mut Random) {
        for at in tiles(TILES) {
            if self.look(at) == look && !self.is_inside(at, look) {
                self.set_look(at, EDGE);
            }
        }
        let from = random.draw() & 3;
        for [x, y] in tiles(TILES) {
            let turned = |v: i32, is_turned: bool| if is_turned { TILES - 1 - v } else { v };
            let at = [turned(x, from > 1), turned(y, from % 2 == 1)];
            if self.look(at) == EDGE {
                self.fit(at, look / OF_ONE_SORT * OF_ONE_SORT, random);
            }
        }
    }

    /// What one walks on.
    fn kind(&self, look: Look) -> u8 {
        let kind = |sort: usize| self.pattern.grounds.get(sort).map_or(0, |ground| ground.kind);
        if look == FIRST {
            return kind(0);
        }
        let sort = usize::from(look / OF_ONE_SORT) + 1;
        // Where only the lower sort lies there is no water.
        if look.is_multiple_of(OF_ONE_SORT) && WET.contains(&kind(sort)) { kind(sort - 1) } else { kind(sort) }
    }

    pub fn is_wet(&self, at: [i32; 2]) -> bool {
        WET.contains(&self.kind(self.look(at)))
    }

    /// Whether there is water on a corner's tile or the three behind it. The tiles before it are not asked: a fault of the original.
    pub fn has_shore(&self, at: [i32; 2]) -> bool {
        [[0, 0], [1, 0], [0, 1], [1, 1]].into_iter().any(|side| (WATER..WATER + 9).contains(&self.look(by(at, side))))
    }

    /// One of the four pictures of a look.
    fn picture(&self, look: Look, random: &mut Random) -> i32 {
        /// Each further sort has pictures of so many. The lower sort is taken from its own.
        const LOOKS: usize = 5;
        let (sort, number) = (usize::from(look / OF_ONE_SORT), usize::from(look % OF_ONE_SORT));
        let row = match (sort, number) {
            (0, _) => number,
            (_, 0) => match self.lies_on(sort + 1) {
                below @ ..2 => below,
                below => below * LOOKS - 4,
            },
            _ => sort * LOOKS + number,
        };
        (random.draw() & 3) + row as i32 * 4
    }

    /// The tile as a map's file has it. No mine lies in the water.
    pub fn tile(&self, at: [i32; 2], mines: &mut Mines, random: &mut Random) -> file::Tile {
        const WATER_MARK: u8 = 0x20;
        const MINE_MARK: u8 = 0x40;
        const LAVA: u8 = 11;
        let look = self.look(at);
        let (picture, kind) = (self.picture(look, random), self.kind(look));
        let has_water = WET.contains(&kind) && !look.is_multiple_of(OF_ONE_SORT) || kind == LAVA;
        if has_water {
            mines.set(at, false);
        }
        let is_mined = mines.is_at(at);
        let picture = if is_mined { picture / 4 + self.pattern.mine_textures as i32 } else { picture };
        let marks = if has_water { WATER_MARK } else { 0 } | if is_mined { MINE_MARK } else { 0 };
        file::Tile { kind, marks, upper: 0, texture: picture as u8, turn: self.turn(at) & 7 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many rounds it takes until all is covered. `MAPS=100000` for more of them.
    #[test]
    fn the_ground_is_covered_in_time() {
        let pattern = RandomMap { texture_count: 80, mine_textures: 64, grounds: Vec::new(), small_objects: Vec::new(), large_objects: Vec::new() };
        let maps = std::env::var("MAPS").map_or(200, |maps| maps.parse().unwrap());
        let rounds = (0..maps).map(|seed| {
            let mut random = Random(seed);
            // Some begin with lakes in them, as maps with water do.
            let mut cover = Cover::new(&pattern);
            for at in tiles(TILES).filter(|&[x, y]| seed % 3 != 0 && (x / 5 + y / 5 + seed as i32) % 4 == 0) {
                cover.set_look(at, WATER);
            }
            (1..).find(|_| cover.spread(&mut random)).unwrap()
        });
        let most = rounds.max().unwrap();
        println!("{most} rounds at most, for {maps} maps");
        assert!(most < 500);
    }
}
