//! What lies on the ground without being a thing: shadows, holes that bursts leave, footprints and the tracks of wheels.
//!
//! Such a mark is cut where it crosses from one tile to the next, so that it lies on the ground everywhere.

use hogs_sim::bones::Frame;
use hogs_sim::world::{ThingId, Wish};
use retro_wgpu::VertexWriter;
use std::f32::consts::TAU;

use super::ground::{write_quad, Corner, Shape};
use super::textures::{Sheet, Spot};

/// Numbers of the pictures among those of the effects. Nine footprints are there, for the ways a foot can point.
const SHADOW: usize = 0xf;
const HOLE: usize = 0x10;
const TRACK: usize = 0x11;
const FOOTPRINTS: usize = 0x12;

const TILE: i32 = 0x200;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Patch {
    /// Corners in the smallest place along both axes, and how long its sides are.
    from: [f32; 2],
    side: f32,
    /// How far above the ground it lies.
    above: f32,
    /// Mirrored along the first or the second axis.
    is_mirrored: [bool; 2],
}

impl Patch {
    fn around([x, z]: [f32; 2], half: f32, above: f32) -> Patch {
        Patch { from: [x - half, z - half], side: 2.0 * half, above, is_mirrored: [false; 2] }
    }

    /// The places at which it is cut, with the ends.
    fn cuts(&self, axis: usize) -> Vec<f32> {
        let (from, to) = (self.from[axis], self.from[axis] + self.side);
        let mut cuts = vec![from];
        let mut next = ((from / TILE as f32).floor() as i32 + 1) * TILE;
        while (next as f32) < to {
            cuts.push(next as f32);
            next += TILE;
        }
        cuts.push(to);
        cuts
    }

    fn quads(&self, shape: &Shape, sheet: &Sheet, spot: Spot) -> Vec<[Corner; 4]> {
        let [begin, end] = sheet.ends(spot);
        let corner = |x: f32, z: f32| {
            let point = [0, 1].map(|axis| {
                let part = ([x, z][axis] - self.from[axis]) / self.side;
                let part = if self.is_mirrored[axis] { 1.0 - part } else { part };
                begin[axis] + (end[axis] - begin[axis]) * part
            });
            Corner { place: [x, shape.height(x, z) + self.above, z], colour: [255; 4], point }
        };
        let (across, along) = (self.cuts(0), self.cuts(1));
        let columns = across.windows(2);
        columns.flat_map(|x| along.windows(2).map(move |z| (x[0], x[1], z[0], z[1]))).map(|(left, right, low, high)| {
            [corner(left, low), corner(left, high), corner(right, high), corner(right, low)]
        }).collect()
    }
}

/// A shadow is a round spot that gets smaller the higher something is above the ground, but not smaller than a quarter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub place: [f32; 3],
    pub size: i32,
}

impl Shadow {
    fn half(&self, height: f32) -> f32 {
        let least = (self.size as f32 * 0.25 + 5.0) as i32;
        let above = self.place[1] - height;
        (self.size / 3 - (f64::from(above) / 512.0 * 5.0) as i32).max(least) as f32
    }

    pub fn write(&self, out: &mut VertexWriter, shape: &Shape, sheet: &Sheet) {
        /// Of 255: how dark it is.
        const SOLID: u8 = 0x40;
        let [x, _, z] = self.place;
        let half = self.half(shape.height(x, z));
        for mut quad in Patch::around([x, z], half, NEAR).quads(shape, sheet, sheet.spots[SHADOW]) {
            quad.iter_mut().for_each(|corner| corner.colour[3] = SOLID);
            write_quad(out, &quad);
        }
    }
}

struct Mark {
    quads: Vec<[Corner; 4]>,
    /// When it is gone, in hundredths of a second, and how solid it is before it fades: one of 255 is lost in each of the last ones.
    ends: i32,
    most: i32,
}

/// All marks that stay for a while, the oldest first.
#[derive(Default)]
pub struct Marks {
    wanted: Vec<Wish>,
    marks: Vec<Mark>,
}

impl Marks {
    pub fn hear(&mut self, wish: &Wish) {
        if matches!(wish, Wish::Crater { .. } | Wish::Footprint { .. } | Wish::Tracks { .. }) {
            self.wanted.push(wish.clone());
        }
    }

    /// Lays down what was asked for since the last step, and takes away what has faded. `on_ground`: the pig at play stands on the
    /// ground itself. The original asks that also for the feet of all others. `wheels` knows where those of a vehicle are.
    pub fn step(&mut self, shape: &Shape, sheet: &Sheet, clock: i32, on_ground: bool, wheels: impl Fn(ThingId) -> Option<[[f32; 2]; 2]>) {
        self.marks.retain(|mark| mark.ends > clock);
        for wish in std::mem::take(&mut self.wanted) {
            match wish {
                Wish::Crater { place, size } => self.marks.extend(hole(shape, sheet, place, size, clock)),
                Wish::Footprint { place, heading } if on_ground => self.marks.extend(footprint(shape, sheet, place, heading, clock)),
                Wish::Tracks { vehicle } => {
                    let places = wheels(vehicle).into_iter().flatten();
                    self.marks.extend(places.map(|place| pressed(shape, sheet, Patch::around(place, PRINT, NEAR), TRACK, clock)));
                }
                _ => {}
            }
        }
    }

    pub fn write(&self, out: &mut VertexWriter, clock: f32) {
        for mark in &self.marks {
            let solid = (mark.ends as f32 - clock).clamp(0.0, mark.most as f32) as u8;
            for mut quad in mark.quads.iter().copied() {
                quad.iter_mut().for_each(|corner| corner.colour[3] = solid);
                write_quad(out, &quad);
            }
        }
    }
}

/// What a burst leaves on the ground, but not where any of its corners would lie in water.
fn hole(shape: &Shape, sheet: &Sheet, [x, z]: [i16; 2], size: i32, clock: i32) -> Option<Mark> {
    const SMALLEST: i32 = 0x40;
    const LARGEST: i32 = 0xe00;
    const ABOVE: f32 = 15.0;
    const LASTS: i32 = 2000;
    const SOLID: i32 = 0x4a;
    let size = size.clamp(SMALLEST, LARGEST);
    let from = [x, z].map(|v| (i32::from(v) - size / 2) as f32);
    let patch = Patch { from, side: size as f32, above: ABOVE, is_mirrored: [false; 2] };
    let quads = patch.quads(shape, sheet, sheet.spots[HOLE]);
    let is_wet = quads.iter().flatten().any(|corner| shape.is_water(corner.place[0] as i16, corner.place[2] as i16));
    (!is_wet).then_some(Mark { quads, ends: clock + LASTS, most: SOLID })
}

/// The picture of a foot for a direction, and along which axes it is mirrored.
fn foot(heading: i32) -> (usize, [bool; 2]) {
    const LAST: i32 = 8;
    let heading = heading & 0xfff;
    let along = (heading as f32 / 4096.0 * TAU).cos() * 9.0;
    let picture = (along as i32).abs().min(LAST) as usize;
    (FOOTPRINTS + picture, [(0x401..=0xbff).contains(&heading), heading < 0x800])
}

/// Half a side of what feet and wheels leave, and how far above the ground it lies.
const PRINT: f32 = 0x28 as f32;
const NEAR: f32 = 5.0;

fn pressed(shape: &Shape, sheet: &Sheet, patch: Patch, picture: usize, clock: i32) -> Mark {
    const LASTS: i32 = 1000;
    const SOLID: i32 = 0x80;
    Mark { quads: patch.quads(shape, sheet, sheet.spots[picture]), ends: clock + LASTS, most: SOLID }
}

fn footprint(shape: &Shape, sheet: &Sheet, place: [i16; 2], heading: i32, clock: i32) -> Option<Mark> {
    if shape.has_hole(place[0], place[1]) {
        return None;
    }
    let (picture, is_mirrored) = foot(heading);
    let patch = Patch { is_mirrored, ..Patch::around(place.map(f32::from), PRINT, NEAR) };
    Some(pressed(shape, sheet, patch, picture, clock))
}

/// Where the wheels on both sides of a vehicle touch the ground, by how wide its model is.
pub fn wheels(vehicle: &Frame, width: f32) -> [[f32; 2]; 2] {
    let [x, _, z] = vehicle.place;
    let [aside_x, _, aside_z] = vehicle.turn[2];
    let flat = aside_x.hypot(aside_z);
    let out = 150 - (375 - (width * flat) as i32) / 4;
    let [dx, dz] = if flat == 0.0 { [0.0; 2] } else { [aside_x, aside_z].map(|v| v / flat * out as f32) };
    [[x + dx, z + dz], [x - dx, z - dz]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_cut_at_the_tiles() {
        let patch = Patch::around([500.0, -500.0], 65.0, 5.0);
        assert_eq!(patch.cuts(0), [435.0, 512.0, 565.0]);
        assert_eq!(patch.cuts(1), [-565.0, -512.0, -435.0]);
        assert_eq!(Patch::around([512.0, 0.0], 512.0, 0.0).cuts(0), [0.0, 512.0, 1024.0]);
    }

    #[test]
    fn shadows_shrink_with_the_height() {
        let shadow = |above: f32| Shadow { place: [0.0, 64.0 + above, 0.0], size: 195 }.half(64.0);
        assert_eq!([shadow(0.0), shadow(512.0), shadow(1200.0), shadow(9000.0)], [65.0, 60.0, 54.0, 53.0]);
        let shape = Shape::flat(64);
        assert_eq!(shape.height(33.0, -77.0), 64.0);
    }

    #[test]
    fn feet_point_where_the_pig_goes() {
        assert_eq!(foot(0), (0x1a, [false, true]));
        assert_eq!(foot(0x400), (0x12, [false, true]));
        assert_eq!(foot(0x600), (0x18, [true, true]));
        assert_eq!(foot(0x800), (0x1a, [true, false]));
        assert_eq!(foot(-0x400), (0x12, [false, false]));
    }

    #[test]
    fn wheels_are_at_the_sides() {
        let straight = Frame { place: [1000.0, 0.0, 500.0], ..Frame::ONE };
        assert_eq!(wheels(&straight, 175.0), [[1000.0, 600.0], [1000.0, 400.0]]);
    }
}
