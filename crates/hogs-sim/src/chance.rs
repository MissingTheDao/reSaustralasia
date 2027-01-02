//! Maps made by chance from a pattern of the game, by what the players wish or by a word. The same word gives the same ground.

use hogs_formats::ground as file;
use hogs_formats::objects::Object;
use hogs_formats::random_map::RandomMap;

use crate::random::Random;

pub mod cover;
pub mod land;
pub mod landing;
pub mod strew;

use cover::Cover;
use land::Land;
use strew::Mines;

/// The patterns, by the theme of the map: snow, desert, heath, mud, rock, and poisoned land with lava.
const PATTERNS: [&str; 6] = ["gensnow", "gendesrt", "genbrack", "genmud", "genchalk", "genlava"];
/// The maps made by chance are counted behind all others.
pub const FIRST_MISSION: i32 = 53;
/// Kinds of land with this light: noon, evening, night and a gloomy day.
const SKIES: [i32; 4] = [6, 8, 2, 5];

/// The name of the pattern's files.
pub fn pattern_name(mission: i32) -> Option<&'static str> {
    PATTERNS.get(usize::try_from(mission.checked_sub(FIRST_MISSION)?).ok()?).copied()
}

/// The mission whose colours a battle has: that of its own, or for a map made by lot the first one in the same light.
pub fn mission_of_colours(mission: i32, landscape: i32) -> i32 {
    const FIRST_IN_LIGHT: [i32; 4] = [0, 6, 16, 1];
    if mission < FIRST_MISSION {
        return mission;
    }
    SKIES.iter().position(|&sky| sky == landscape).map_or(0, |i| FIRST_IN_LIGHT[i])
}

/// The word by which a map is found again. Its first four letters change nothing: a fault of the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Code {
    letters: [u8; Code::LONGEST],
    length: usize,
}

impl Code {
    pub const LONGEST: usize = 11;
    const FIRST_READ: usize = 4;
    /// How a letter reads that is not there.
    const MISSING: u8 = 31;

    pub fn draw(random: &mut Random) -> Code {
        Code { letters: [0; Code::LONGEST].map(|_| b'A' + random.below(26) as u8), length: Code::LONGEST }
    }

    /// What somebody has written, in the letters of the fonts.
    pub fn of(written: &[u8]) -> Option<Code> {
        let length = written.len().min(Code::LONGEST);
        let mut letters = [Code::MISSING; Code::LONGEST];
        letters[..length].copy_from_slice(&written[..length]);
        (length > 0).then_some(Code { letters, length })
    }

    pub fn letters(&self) -> &[u8] {
        &self.letters[..self.length]
    }

    /// The row of random numbers of the word. `beginning`: what stood in a place that the original never fills.
    pub fn row(&self, beginning: i32) -> Random {
        const PASSED_OVER: usize = 10;
        let add = |number: i32, letter: &u8| number.wrapping_mul(26).wrapping_add(i32::from(*letter) - i32::from(b'A'));
        let mut random = Random(self.letters[Code::FIRST_READ..].iter().fold(beginning, add) as u32);
        for _ in 0..PASSED_OVER {
            random.draw();
        }
        random
    }
}

/// What the players can wish, in the order of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    Land,
    Theme,
    Mines,
    Height,
    Vehicles,
    Mirrored,
    Sky,
    Crates,
}

impl Feature {
    pub const ALL: [Feature; 8] = {
        use Feature::*;
        [Land, Theme, Mines, Height, Vehicles, Mirrored, Sky, Crates]
    };
    const COUNTS: [i32; 8] = [3, 6, 3, 3, 3, 2, 4, 3];
}

/// For each [`Feature`] which of its values is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Features([usize; 8]);

impl Default for Features {
    fn default() -> Self {
        Features([0, 0, 1, 2, 1, 0, 0, 1])
    }
}

impl Features {
    /// Nothing: one of them has no such value.
    pub fn of(values: [usize; 8]) -> Option<Features> {
        values.iter().zip(Feature::COUNTS).all(|(&value, count)| value < count as usize).then_some(Features(values))
    }

    /// In the order of [`Feature::ALL`].
    pub fn values(&self) -> [usize; 8] {
        self.0
    }

    pub fn value(&self, feature: Feature) -> usize {
        self.0[feature as usize]
    }

    /// To the next value or the one before, round and round.
    pub fn change(&mut self, feature: Feature, by: i32) {
        let value = self.value(feature) as i32 + by;
        self.0[feature as usize] = value.rem_euclid(Feature::COUNTS[feature as usize]) as usize;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub theme: usize,
    /// The kind of land that gives the battle its light and its noises.
    pub landscape: i32,
    /// About so many of thirteen parts of the map lie under water.
    pub water: i32,
    pub height: i32,
    /// The more, the fewer blocks are piled up.
    pub calmness: i32,
    pub mines: i32,
    pub vehicles: i32,
    pub is_mirrored: bool,
    /// None, few or many.
    pub crates: usize,
    /// To be shown.
    pub code: Option<Code>,
    /// The ground is made from this row.
    pub random: Random,
}

/// 1 to 10, more often something in the middle.
fn about_five(random: &mut Random) -> i32 {
    let (one, other) = (random.below(10), random.below(10));
    (one + other) / 2 + 1
}

impl Recipe {
    pub fn by_code(code: Code, crates: usize) -> Recipe {
        const LEFT_OVER: i32 = 3;
        // The length counts, too, unless the word is too short to be read at all.
        let length = if code.length < Code::FIRST_READ { 0 } else { code.length as i32 };
        let mut random = code.row(length);
        let theme = random.below(PATTERNS.len() as i32) as usize;
        let height = about_five(&mut random) / 2 + 5;
        let water = about_five(&mut random) / 2 + 5;
        let calmness = about_five(&mut random) / 2;
        let mines = about_five(&mut random) + 5;
        let vehicles = about_five(&mut random) - 1;
        // A gloomy day only comes by a wish.
        let landscape = SKIES[random.below(3) as usize];
        Recipe { theme, landscape, water, height, calmness, mines, vehicles, is_mirrored: false, crates, code: Some(code), random: code.row(LEFT_OVER) }
    }

    /// Nobody gets to see the word that is drawn here: it does not say everything.
    pub fn by_features(features: &Features, random: &mut Random) -> Recipe {
        const LEFT_OVER: i32 = 26;
        let calmness = about_five(random) / 2;
        Recipe::of(features, calmness, Code::draw(random).row(LEFT_OVER))
    }

    pub fn of(features: &Features, calmness: i32, random: Random) -> Recipe {
        let of = |feature, values: [i32; 3]| values[features.value(feature)];
        Recipe {
            theme: features.value(Feature::Theme),
            landscape: SKIES[features.value(Feature::Sky)],
            water: of(Feature::Land, [10, 5, 0]),
            height: of(Feature::Height, [3, 6, 10]),
            calmness,
            mines: of(Feature::Mines, [0, 5, 10]),
            vehicles: of(Feature::Vehicles, [0, 4, 10]),
            is_mirrored: features.value(Feature::Mirrored) != 0,
            crates: features.value(Feature::Crates),
            code: None,
            random,
        }
    }

    pub fn mission(&self) -> i32 {
        FIRST_MISSION + self.theme as i32
    }

    /// The third sort of ground is ice there.
    pub fn is_snow(&self) -> bool {
        self.theme == 0
    }

    /// The turn from which on crates come down.
    pub fn supplies_from(&self) -> i32 {
        [1000, 5, 0][self.crates]
    }
}

/// A new map, as if it had been read from files.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub ground: file::Ground,
    pub objects: Vec<Object>,
    /// The row goes on from here.
    pub random: Random,
}

/// `models`: one thing of each name. `sides` play, with so many `pigs` in all.
pub fn make(recipe: &Recipe, pattern: &RandomMap, models: &[Object], sides: usize, pigs: i32) -> Made {
    const SMOOTHED: usize = 3;
    let mut random = recipe.random;
    let mut land = Land::pile(recipe.calmness, recipe.is_mirrored.then_some(sides), &mut random);
    let top = land::top(recipe.height);
    land.stretch(top);
    (0..SMOOTHED).for_each(|_| land.smooth());
    let mut cover = Cover::new(pattern);
    cover.lay(&mut land, recipe.water, top, &mut random);
    let mut mines = Mines::lay(recipe.mines, recipe.is_mirrored, &mut random);
    cover.strew_spots(&mut random);
    let vehicles = strew::vehicles(strew::vehicle_count(recipe.vehicles, pigs), &mut land, &cover, recipe.is_snow(), &mut random);
    let ground = compose(&land, &cover, &mut mines, &mut random);
    let objects = strew::objects(&vehicles, &land, pattern, models, &mut random);
    Made { ground, objects, random }
}

/// Puts heights and tiles into the blocks a map's file has.
pub fn compose(land: &Land, cover: &Cover, mines: &mut Mines, random: &mut Random) -> file::Ground {
    /// Blocks along one side of a map.
    const BLOCKS: usize = 16;
    let block = |i: usize| {
        let (column, row) = (i % BLOCKS, i / BLOCKS);
        let at = |n: usize, along: usize| [column * file::BLOCK_TILES + n % along, row * file::BLOCK_TILES + n / along];
        file::Block {
            x: (column as i16 - BLOCKS as i16 / 2) * file::BLOCK_SIDE,
            z: (BLOCKS as i16 / 2 - 1 - row as i16) * file::BLOCK_SIDE,
            height: 0,
            extra: 0,
            corners: std::array::from_fn(|n| file::Corner { height: land.height(at(n, file::BLOCK_CORNERS)) as i16, light: 0 }),
            tiles: std::array::from_fn(|n| cover.tile(at(n, file::BLOCK_TILES).map(|v| v as i32), mines, random)),
        }
    };
    file::Ground { blocks: (0..BLOCKS * BLOCKS).map(block).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_formats::random_map::{Interior, Terrain};

    #[test]
    fn the_same_word_gives_the_same_ground() {
        let ground = |kind, joins, interior| Terrain { kind, joins, interior };
        let spots = Interior { tries: 8, target: 0, spread: 80, wiggly: 5 };
        let grounds = vec![ground(1, None, None), ground(1, None, None), ground(4, Some(0), None), ground(5, Some(0), Some(spots))];
        let pattern = RandomMap { texture_count: 80, mine_textures: 64, grounds, small_objects: Vec::new(), large_objects: Vec::new() };
        let made = |word: &[u8]| make(&Recipe { vehicles: 0, ..Recipe::by_code(Code::of(word).unwrap(), 1) }, &pattern, &[], 2, 6);
        let first = made(b"ABCDEFGHIJK");
        assert_eq!(first, made(b"ZZZZEFGHIJK"));
        assert_ne!(first.ground, made(b"ABCDEFGHIJL").ground);
        let tiles = first.ground.blocks.iter().flat_map(|block| block.tiles);
        let (water, dry): (Vec<_>, Vec<_>) = tiles.partition(|tile| tile.marks & 0x20 != 0);
        assert!(water.len() > 500 && dry.len() > 500 && water.iter().all(|tile| tile.kind == 4));
    }
}
