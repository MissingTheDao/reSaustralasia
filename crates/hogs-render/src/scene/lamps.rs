//! The light of the version for the PlayStation: a light that is everywhere, and up to three lamps far away, each with a colour and a
//! direction. The game for the PC still has all their numbers and never uses them.

use crate::hud::list::Colour;

/// Of 256, added up; everything at 128 and more is brighter than the picture itself.
type Rgb = [f32; 3];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamps {
    everywhere: Rgb,
    /// Where each comes from, of length 1, and its colour.
    lamps: [([f32; 3], Rgb); 3],
}

/// This much light shows a picture as it is.
pub const PLAIN: f32 = 128.0;
/// And there is never more than this.
const MOST: f32 = 255.0;

impl Lamps {
    pub fn of_mission(mission: i32) -> Lamps {
        /// `up` and `round` in parts of a turn. Seen on the ground and on pigs of the other version: its `z` goes the same way as here.
        fn lamp(up: i32, round: i32, colour: [u8; 3]) -> ([f32; 3], Rgb) {
            const TURN: f32 = 4096.0;
            let [(up, level), (round, ahead)] = [up, round].map(|part| (part as f32 / TURN * std::f32::consts::TAU).sin_cos());
            ([-level * round, up, -level * ahead], colour.map(f32::from))
        }
        let light = |everywhere: [u8; 3], given: &[([f32; 3], Rgb)]| {
            let mut lamps = [([0.0, 1.0, 0.0], [0.0; 3]); 3];
            lamps[..given.len()].copy_from_slice(given);
            Lamps { everywhere: everywhere.map(f32::from), lamps }
        };
        match mission {
            1 | 12 | 19 | 24 | 39 => light([80, 80, 72], &[lamp(375, 2355, [104, 104, 32]), lamp(330, 3584, [40, 40, 40])]),
            2 => light([88, 88, 88], &[lamp(569, 4073, [88, 96, 88]), lamp(576, 1280, [0, 32, 40]), lamp(576, 2816, [16, 8, 0])]),
            3 | 6 | 7 | 14 | 17 | 22 | 26 | 47 | 48 | 52 => light([144, 144, 128], &[lamp(329, 3823, [224, 232, 200]), lamp(160, 0, [80, 80, 64]), lamp(227, 1024, [88, 88, 0])]),
            4 | 11 | 28 => light([88, 88, 88], &[lamp(511, 1536, [112, 112, 96]), lamp(351, 3328, [32, 32, 32])]),
            5 | 50 | 51 => light([88, 88, 88], &[lamp(577, 2304, [112, 112, 96]), lamp(330, 2286, [32, 32, 32])]),
            8 | 34 => light([128, 128, 136], &[lamp(193, 2560, [184, 184, 104]), lamp(330, 2287, [48, 40, 0]), lamp(330, 512, [8, 8, 16])]),
            10 | 13 | 18 | 20 | 23 | 29 => light([88, 88, 96], &[lamp(319, 512, [192, 192, 192]), lamp(239, 3584, [56, 64, 56]), lamp(240, 1024, [72, 72, 72])]),
            16 | 32 | 42 | 43 => light([120, 120, 120], &[lamp(580, 3322, [120, 120, 128])]),
            27 | 40 | 41 => light([56, 56, 64], &[lamp(512, 1536, [104, 104, 104]), lamp(330, 3561, [72, 72, 56]), lamp(224, 3584, [136, 88, 0])]),
            31 => light([88, 88, 88], &[lamp(471, 1530, [192, 192, 192]), lamp(400, 2048, [56, 56, 48]), lamp(192, 3584, [56, 48, 8])]),
            36 | 46 | 49 => light([88, 88, 96], &[lamp(463, 1530, [192, 192, 192]), lamp(341, 2810, [56, 64, 56]), lamp(341, 2048, [72, 72, 80])]),
            37 => light([120, 120, 120], &[lamp(580, 3322, [170, 170, 180])]),
            38 => light([128, 128, 128], &[lamp(262, 3834, [112, 115, 111]), lamp(159, 3300, [72, 71, 73])]),
            // 0 | 9 | 15 | 21 | 25 | 30 | 33 | 35 | 44 | 45
            _ => light([176, 176, 176], &[lamp(262, 3834, [136, 139, 135]), lamp(159, 3300, [88, 87, 89])]),
        }
    }

    /// Those of the menus, for a pig that is seen as [`crate::pages::stand`] sees it: to the right, up and ahead of the eye.
    pub fn of_menus() -> Lamps {
        // From above and a little behind the eye, from above and behind the pig, and from the eye itself.
        let from = [[1177.0, 2896.0, -2645.0], [0.0, 1925.0, 3615.0], [0.0, 0.0, -4096.0]].map(|way| way.map(|part: f32| part / 4096.0));
        let colours = [[136.0, 192.0, 192.0], [120.0, 104.0, 72.0], [93.75, 62.5, 62.5]];
        Lamps { everywhere: [128.0; 3], lamps: std::array::from_fn(|i| (from[i], colours[i])) }
    }

    /// How bright a picture is there that looks this way, a direction of length 1. The card's program for models does the same.
    pub fn on(&self, way: [f32; 3]) -> [i32; 3] {
        [0, 1, 2].map(|i| {
            let from_lamps = |(from, colour): &([f32; 3], Rgb)| from.iter().zip(way).map(|(a, b)| a * b).sum::<f32>().max(0.0) * colour[i];
            let sum = self.everywhere[i] + self.lamps.iter().map(from_lamps).sum::<f32>();
            (sum * PLAIN / 256.0).min(MOST) as i32
        })
    }

    /// For the card: the light everywhere, then of each lamp its direction and its colour, all in four numbers.
    pub fn words(&self) -> [f32; 28] {
        let mut words = [0.0; 28];
        words[..3].copy_from_slice(&self.everywhere);
        for (lamp, words) in self.lamps.iter().zip(words[4..].as_chunks_mut::<8>().0) {
            words[..3].copy_from_slice(&lamp.0);
            words[4..7].copy_from_slice(&lamp.1);
        }
        // There are lamps at all.
        words[3] = 1.0;
        words
    }

    /// The colours of all corners of the ground, row by row. Every tile is two triangles, and each gives its light in parts to its
    /// corners, in whole numbers that are cut off: that makes the ground a little darker than anything else.
    /// `heights`: by column and row of a net with so many tiles along a side, whose sides are `length` long.
    pub fn on_ground(&self, tiles: usize, length: f32, heights: impl Fn(usize, usize) -> f32) -> Vec<Colour> {
        const STEP: i32 = 8;
        let side = tiles + 1;
        let mut sums = vec![[0; 3]; side * side];
        let lit = |east: f32, south: f32| {
            let way = [-east, length, south];
            let long = way.iter().map(|v| v * v).sum::<f32>().sqrt();
            self.on(way.map(|v| v / long))
        };
        // The row with the largest `z` is the first one of the file, and the tiles are cut from its corner on.
        for (column, row) in (0..tiles).flat_map(|column| (0..tiles).map(move |row| (column, row))) {
            let at = |x: usize, y: usize| heights(column + x, tiles - row - y);
            let upper = lit(at(1, 0) - at(0, 0), at(1, 1) - at(1, 0));
            let lower = lit(at(1, 1) - at(0, 1), at(0, 1) - at(0, 0));
            for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (column, row) = (column + x, row + y);
                // The corners at the edge of the map have fewer tiles.
                let doubled = [column, row].iter().filter(|&&at| at == 0 || at == tiles).count();
                for (i, sum) in sums[(tiles - row) * side + column].iter_mut().enumerate() {
                    let part = match (x, y) {
                        (0, 0) => upper[i] / 4,
                        (1, 1) => lower[i] / 4,
                        _ => (upper[i] + lower[i]) / 8,
                    };
                    *sum += (part << doubled) / STEP;
                }
            }
        }
        sums.into_iter().map(|[red, green, blue]| [(red * STEP).min(255) as u8, (green * STEP).min(255) as u8, (blue * STEP).min(255) as u8, 255]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMP: i32 = 10;

    #[test]
    fn level_ground_in_the_camp() {
        let lamps = Lamps::of_mission(CAMP);
        // 88 everywhere, and of 192, 56 and 72 the sines of 28.0, 21.0 and 21.1 degrees; half of it all.
        assert_eq!(lamps.on([0.0, 1.0, 0.0]), [112, 113, 116]);
        let ground = lamps.on_ground(4, 512.0, |_, _| 100.0);
        assert!([96, 112].map(|part| [part, part, part, 255]).contains(&ground[2 * 5 + 2]), "cut off four times: {ground:?}");
    }

    #[test]
    fn a_pig_in_the_menus_is_brightest_towards_us() {
        let lamps = Lamps::of_menus();
        assert_eq!(lamps.on([0.0, -1.0, 0.0]), [64; 3]);
        assert!(lamps.on([0.0, 0.0, -1.0])[0] > lamps.on([-1.0, 0.0, 0.0])[0]);
        assert!(lamps.lamps.iter().all(|(from, _)| (from.iter().map(|part| part * part).sum::<f32>() - 1.0).abs() < 0.01));
    }

    #[test]
    fn a_slope_is_brighter_towards_the_lamps_and_nothing_is_darker_than_everywhere() {
        let lamps = Lamps::of_mission(CAMP);
        let sum = |way| lamps.on(way).iter().sum::<i32>();
        let (from, _) = lamps.lamps[0];
        assert!(sum(from) > sum([0.0, 1.0, 0.0]));
        assert_eq!(lamps.on([0.0, -1.0, 0.0]), [44, 44, 48]);
        // Down to the east, so it looks there.
        let ground = lamps.on_ground(4, 512.0, |column, _| -100.0 * column as f32);
        let east = Lamps::of_mission(CAMP).on([100.0 / 521.67, 512.0 / 521.67, 0.0]);
        assert!((i32::from(ground[2 * 5 + 2][0]) - east[0]).abs() <= 28);
    }
}
