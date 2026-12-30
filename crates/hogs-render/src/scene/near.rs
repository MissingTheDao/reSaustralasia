//! The ground right before the eye as the shipped game shows it. Nearer than [`NEAR`] that game does not divide by the distance any
//! more but goes on in a straight line, even with what lies behind the eye. So near ground is drawn towards the middle of the picture
//! and does not quite fit the feet that stand on it.

use hogs_formats::bitmap::{Bitmap, Pixels};
use hogs_formats::Files;
use retro_wgpu::VertexWriter;

use super::eye::{depth, Eye, Window, SCREEN};
use super::ground::{Corner, Heights};
use hogs_sim::ground::{SIDE, TILE};

/// Where the straight line begins. There both ways give the same.
pub const NEAR: f32 = 937.0;

/// By what the ground is made smaller at a distance.
fn part(ahead: f32) -> f32 {
    if ahead <= NEAR { 0.002_134_471_7 - ahead * 1.138_992_4e-6 } else { 1.0 / ahead }
}

/// Where the shipped game shows a place of the ground on its screen, how far ahead it is, and by what it was made smaller.
pub fn on_screen(eye: &Eye, place: [f32; 3]) -> [f32; 4] {
    let [right, up, ahead] = eye.seen(place);
    let part = part(ahead);
    let size = part * eye.focus();
    [SCREEN[0] / 2.0 + right * size, SCREEN[1] / 2.0 - up * size, ahead, part]
}

/// Which blocks of 4 x 4 tiles the shipped game draws in a battle at full light: ten tables, one for each direction between north and
/// east, with the eye at the end of the middle column. They are turned for the other directions.
pub struct Blocks(pub Vec<bool>);

impl Blocks {
    const WIDTH: i32 = 33;
    /// The game only keeps so much of every table.
    const KEPT: usize = 0x400;
    const REACH: i32 = 17;

    pub fn load(files: &dyn Files) -> Result<Blocks, String> {
        let mut blocks = Vec::new();
        for number in 0..10 {
            let name = format!("language/tims/nview00{number}.bmp");
            let picture = Bitmap::read(&files.read(&name)?).map_err(|e| format!("{name}: {e}"))?;
            if picture.width as i32 != Self::WIDTH || picture.height as i32 != Self::WIDTH {
                return Err(format!("{name}: not a table of blocks"));
            }
            let Pixels::Indexed { indices, colours } = &picture.pixels else { return Err(format!("{name}: not a table of blocks")) };
            blocks.extend(indices.iter().take(Self::KEPT).map(|&i| colours.get(usize::from(i)) == Some(&[0; 3])));
        }
        Ok(Blocks(blocks))
    }

    /// The blocks of a map, 16 x 16, row by row.
    pub fn in_sight(&self, eye: &Eye) -> [[bool; 16]; 16] {
        const STEPS: f32 = 4096.0;
        let heading = eye.heading.rem_euclid(STEPS);
        let across = match (heading / STEPS * std::f32::consts::TAU).cos() {
            cos if cos.abs() > 0.95 => 1.0,
            cos if cos.abs() < 0.05 => 0.0,
            cos => cos.abs(),
        };
        let table = (across * 9.0) as i32 * Self::KEPT as i32;
        let (is_west, is_north) = (heading > STEPS / 4.0 && heading < STEPS * 0.75, heading < STEPS / 2.0);
        // Where the table begins on the map, and with which of its columns and rows the map begins.
        let begin = |place: f32, is_turned: bool| {
            let first = ((place + 16384.0) / 2048.0) as i32 - Self::REACH;
            if first < 0 { (0, i32::from(is_turned) - first - 1) } else { (first, 0) }
        };
        let (column, from_i) = begin(eye.place[0], is_west);
        let (row, from_k) = begin(eye.place[2], is_north);
        let mut seen = [[false; 16]; 16];
        for k in from_k..(from_k + Self::REACH).min(Self::WIDTH) {
            for i in from_i..(from_i + Self::REACH).min(Self::WIDTH) {
                let at = match (is_west, is_north) {
                    (true, true) => (34 - k) * Self::WIDTH - i,
                    (true, false) => (k + 1) * Self::WIDTH - i,
                    (false, true) => i + (33 - k) * Self::WIDTH,
                    (false, false) => i + k * Self::WIDTH,
                };
                let is_drawn = usize::try_from(table + at).ok().and_then(|at| self.0.get(at)).is_some_and(|is_drawn| *is_drawn);
                let [column, row] = [column + i - from_i, row + k - from_k].map(|v| v as usize);
                if let Some(block) = seen.get_mut(row).and_then(|row| row.get_mut(column)) {
                    *block = is_drawn;
                }
            }
        }
        seen
    }
}

/// The columns, first and last, of the tiles in every row that the shipped game takes for being in sight while the
/// light fades: a wide wedge from the eye on.
/// `wide` is by how much a window is wider than the original's screen.
pub fn in_sight(eye: &Eye, wide: f32) -> Vec<Option<[i32; 2]>> {
    const FAR: f32 = 30_000.0;
    let (sin, cos) = (eye.heading / 4096.0 * std::f32::consts::TAU).sin_cos();
    // Who looks down steeply also sees what is under them.
    let back = if (eye.rise + 1024.0).rem_euclid(4096.0) < 448.0 { 500.0 } else { 0.0 };
    let half = |length: f32| length * 160.0 * wide.max(1.0) / eye.narrow;
    let tile = |ahead: f32, left: f32| {
        [eye.place[0] + ahead * cos - left * sin, eye.place[2] + ahead * sin + left * cos].map(|v| (v + 16384.0) as i32 / TILE)
    };
    let round = [tile(-back, half(back)), tile(FAR, half(FAR)), tile(FAR, -half(FAR)), tile(-back, -half(back))];
    let mut rows = vec![None; SIDE];
    for (i, ends) in rows.iter_mut().enumerate() {
        let i = i as i32;
        for k in 0..4 {
            let (mut from, mut to) = (round[k], round[(k + 1) % 4]);
            if from[1] > to[1] {
                std::mem::swap(&mut from, &mut to);
            }
            if i < from[1] || i >= to[1] {
                continue;
            }
            // In parts of 65,536, and what is left over by the division is lost.
            let slope = (i64::from(to[0] - from[0]) << 16) / i64::from(to[1] - from[1]);
            let x = (i64::from(from[0]) << 16) + slope * i64::from(i - from[1]);
            for x in [x, x + slope].map(|x| (x >> 16) as i32) {
                *ends = Some(ends.map_or([x, x], |[from, to]: [i32; 2]| [from.min(x), to.max(x)]));
            }
        }
    }
    rows
}

/// What becomes of a tile: it is drawn as always, or flattened, or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Usual,
    Flattened,
    Hidden,
}

/// For all tiles, in the order of the battle's ground.
/// `blocks`: the light is full.
pub fn ways(eye: &Eye, heights: &Heights, wide: f32, is_sight: bool, blocks: Option<&Blocks>) -> Vec<Way> {
    /// A tile is drawn if one of its corners is farther ahead than that; through a telescope what lies behind counts, too.
    const LEAST: [f32; 2] = [-15.0, -768.0];
    let rows = in_sight(eye, wide);
    let blocks = blocks.map(|blocks| blocks.in_sight(eye));
    let ahead: Vec<f32> = (0..(SIDE + 1) * (SIDE + 1)).map(|i| eye.seen(heights.place(i % (SIDE + 1), i / (SIDE + 1)))[2]).collect();
    (0..SIDE * SIDE).map(|at| {
        let (column, row) = (at % SIDE, SIDE - 1 - at / SIDE);
        let first = row * (SIDE + 1) + column;
        let corners = [first, first + 1, first + SIDE + 1, first + SIDE + 2].map(|i| ahead[i]);
        if corners.iter().all(|ahead| *ahead > NEAR) {
            return Way::Usual;
        }
        let is_seen = match &blocks {
            Some(blocks) => blocks[row / 4][column / 4],
            None => rows[row].is_some_and(|[from, to]| (from..=to).contains(&(column as i32))),
        };
        if is_seen && corners.iter().any(|ahead| *ahead > LEAST[usize::from(is_sight)]) { Way::Flattened } else { Way::Hidden }
    }).collect()
}

/// A tile in the window's points. It is cut into small pieces, because the original lets the depth of its corners run evenly over the
/// screen, and our depth does not run evenly with it.
pub fn write(out: &mut VertexWriter, eye: &Eye, window: &Window, quad: &[Corner; 4]) {
    const PIECES: usize = 8;
    /// Nothing gets a smaller depth.
    const LEAST: f32 = 7.635;
    let corners = quad.map(|corner| {
        let [x, y, ahead, part] = on_screen(eye, corner.place);
        let [x, y] = window.place([x, y]);
        (x, y, ahead.max(LEAST), part, corner)
    });
    for triangle in [[0, 1, 2], [2, 3, 0]] {
        let at = |i: usize, k: usize| {
            let weights = [(PIECES - i - k) as f32, i as f32, k as f32].map(|v| v / PIECES as f32);
            let sum = |of: &dyn Fn(usize) -> f32| (0..3).map(|n| weights[n] * of(triangle[n])).sum::<f32>();
            let part = sum(&|n| corners[n].3);
            // Colour and picture lie on the ground and not on the screen.
            let on_ground = |of: &dyn Fn(&Corner) -> f32| sum(&|n| of(&corners[n].4) * corners[n].3) / part;
            let place = [sum(&|n| corners[n].0), sum(&|n| corners[n].1), depth(sum(&|n| corners[n].2)), part];
            let colour = [0, 1, 2, 3].map(|c| on_ground(&|corner| f32::from(corner.colour[c])).round() as u8);
            (place, colour, [0, 1].map(|c| on_ground(&|corner| corner.point[c])))
        };
        let mut piece = |ends: [[usize; 2]; 3]| {
            for [i, k] in ends {
                let (place, colour, point) = at(i, k);
                out.f32s(&place).u8x4(colour).f32s(&point);
            }
        };
        for i in 0..PIECES {
            for k in 0..PIECES - i {
                piece([[i, k], [i + 1, k], [i, k + 1]]);
                if i + k + 1 < PIECES {
                    piece([[i + 1, k], [i + 1, k + 1], [i, k + 1]]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::eye::USUAL;
    use super::*;

    const EYE: Eye = Eye { place: [0.0, 500.0, 0.0], rise: 0.0, heading: 0.0, narrow: USUAL as f32 };

    #[test]
    fn both_ways_meet() {
        assert!((part(NEAR) - 1.0 / NEAR).abs() < 1e-8);
        let place = [NEAR + 1.0, 300.0, 200.0];
        let [x, y, ..] = on_screen(&EYE, place);
        let [far_x, far_y, _] = EYE.on_screen(place).unwrap();
        assert!((x - far_x).abs() < 0.01 && (y - far_y).abs() < 0.01);
        // Half as far away it is a quarter nearer to the middle than it should be.
        let place = [NEAR / 2.0, 500.0, 100.0];
        let (near, right) = (on_screen(&EYE, place)[0] - 320.0, EYE.on_screen(place).unwrap()[0] - 320.0);
        assert!((near / right - 0.75).abs() < 0.001, "{near} {right}");
    }

    #[test]
    fn only_the_ground_before_the_eye_is_flattened() {
        let ground = hogs_sim::ground::Ground { heights: vec![0; SIDE * SIDE], tiles: vec![Default::default(); SIDE * SIDE] };
        let ways = ways(&EYE, &Heights::of(&ground), 1.0, false, None);
        let at = |column: usize, row: usize| ways[(SIDE - 1 - row) * SIDE + column];
        assert_eq!([at(31, 32), at(32, 32), at(33, 32), at(34, 32)], [Way::Hidden, Way::Flattened, Way::Flattened, Way::Usual]);
        assert_eq!([at(29, 32), at(0, 0), at(63, 5)], [Way::Hidden, Way::Hidden, Way::Usual]);
        assert!(ways.iter().filter(|way| **way == Way::Flattened).count() < 200);
    }

    #[test]
    fn a_tile_becomes_small_pieces() {
        let corner = |x: f32, z: f32| Corner { place: [x, 0.0, z], colour: [10, 20, 30, 255], point: [x / 512.0, z / 512.0] };
        let mut out = VertexWriter::new();
        write(&mut out, &EYE, &Window::of((640, 480)), &[corner(512.0, 512.0), corner(512.0, 0.0), corner(0.0, 0.0), corner(0.0, 512.0)]);
        assert_eq!(out.bytes.len(), 2 * 64 * 3 * 28);
    }
}
