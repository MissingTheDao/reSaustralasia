//! Clouds, fire, sparks, rings and the numbers that rise: what the battle's effects are made of, as light on the screen.

use hogs_sim::clouds::{Circle, Piece, GONE};
use retro_wgpu::{Draw, DrawParams, Fog, Gpu, Indices, LayoutId, Renderer, Topology, VertexWriter, Vertices};
use std::f32::consts::TAU;

use super::eye::{depth, mix, mix_places, Eye, Window};
use super::flat::{Flat, Light};
use super::ground::{write_quad, Corner};
use super::land::glowing;
use super::snapshot::{Glow, Snapshot};
use super::textures::Sheet;

/// Numbers of pictures on the sheet, from the first of those that belong to effects.
const RING: usize = 2;
const DIGITS: usize = 4;

/// Sorts of pieces: one that is only there to keep its effect alive, and one that stands for a number.
const UNSEEN: u8 = 1;
const NUMBER: u8 = 0x23;
/// A mark of a piece that is not to be seen.
const HIDDEN: u16 = 0x2000;

/// The colours of a piece as the original puts them together: all in one number, five bits of each part times the strength. A part
/// that gets too strong runs over into the one before it, and that is seen in the brightest clouds.
fn colour(colour: u16, strength: u32) -> [u8; 3] {
    let colour = u32::from(colour);
    let green_and_blue = ((colour & 0x3e0) * strength & 0xffff_fe01 | (colour & 0x1f) * strength >> 3) >> 1;
    let all = green_and_blue | ((colour & 0x7c00) * strength & 0xffff_c000) << 2;
    [(all >> 16) as u8, (all >> 8) as u8, all as u8]
}

/// A piece between its age in the step before and its age now.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Aged<'a> {
    piece: &'a Piece,
    place: [f32; 3],
    age: f32,
}

impl Aged<'_> {
    /// In the unit of a picture's size, one of which is a tenth of a point at a certain distance.
    fn size(&self) -> f32 {
        (f32::from(self.piece.grows) * self.age / 10.0 + f32::from(self.piece.size) * 10.0) * 6000.0
    }

    fn left(&self) -> u32 {
        100 - (self.age as u32).min(100)
    }
}

fn aged<'a>(now: &'a Glow, before: Option<&Glow>, part: f32) -> impl Iterator<Item = Aged<'a>> {
    let was = |i: usize| before.and_then(|before| before.pieces.get(i).copied());
    let seen: Vec<_> = now.pieces.iter().enumerate().filter(|(_, piece)| piece.age < GONE).map(|(i, piece)| {
        let here = piece.place.map(f32::from);
        // Another piece may have come to the place of one that was gone.
        let is_same = |was: &Piece| was.sort == piece.sort && was.age <= piece.age;
        match was(i).filter(is_same) {
            Some(was) => Aged { piece, place: mix_places(was.place.map(f32::from), here, part), age: mix(was.age.into(), piece.age.into(), part) },
            None => Aged { piece, place: here, age: piece.age.into() },
        }
    }).collect();
    seen.into_iter().filter(|aged| aged.piece.marks & HIDDEN == 0 && aged.piece.sort != UNSEEN)
}

/// What the effects are drawn with. All their pictures are on one sheet, from its beginning on.
pub struct Effects {
    pub flat: LayoutId,
    pub solid: LayoutId,
    /// Number of a picture that is one white point, for sparks.
    pub white: usize,
}

impl Effects {
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self, gpu: &Gpu, renderer: &mut Renderer, sheet: &Sheet, before: &Snapshot, now: &Snapshot, part: f32, eye: &Eye, size: (u32, u32), fog: Fog,
    ) {
        let window = Window::of(size);
        let (mut pieces, mut numbers, mut rings) = (Flat::default(), Flat::default(), VertexWriter::new());
        for glow in &now.glows {
            let was = before.glow(glow.id);
            for aged in aged(glow, was, part) {
                if aged.piece.sort == NUMBER {
                    number(&mut numbers, sheet, eye, &window, &aged, glow.shows);
                    continue;
                }
                let strength = u32::from(aged.piece.density) * aged.left() >> 4;
                let picture = usize::from(aged.piece.picture);
                spark(&mut pieces, sheet, eye, &window, aged.place, aged.size(), picture, colour(aged.piece.colour, strength));
            }
            self.sparks(&mut pieces, sheet, eye, &window, glow, was, part);
            if glow.circle.is_on {
                ring(&mut rings, sheet, glow, was, part);
            }
        }
        pieces.draw(gpu, renderer, self.flat, sheet, Light::Added);
        if !rings.bytes.is_empty() {
            renderer.draw(gpu, &Draw {
                layout: self.solid,
                topology: Topology::TriangleList,
                vertices: Vertices::Slice(&rings.bytes),
                indices: Indices::None,
                range: None,
                base_vertex: 0,
                state: &glowing(sheet, fog),
                params: &DrawParams::default(),
                bones: None,
            });
        }
        numbers.draw(gpu, renderer, self.flat, sheet, Light::AddedOnTop);
    }

    #[allow(clippy::too_many_arguments)]
    fn sparks(&self, out: &mut Flat, sheet: &Sheet, eye: &Eye, window: &Window, glow: &Glow, was: Option<&Glow>, part: f32) {
        /// They keep their colour while they get smaller.
        const STRENGTH: u32 = 100;
        let was = was.filter(|was| was.points.len() == glow.points.len() && was.points_age <= glow.points_age);
        let age = was.map_or(glow.points_age.into(), |was| mix(was.points_age.into(), glow.points_age.into(), part));
        let size = (200.0 - age) * f32::from(glow.point_size) * 2500.0 / 200.0;
        for (i, point) in glow.points.iter().enumerate() {
            let here = point.place.map(f32::from);
            let place = was.map_or(here, |was| mix_places(was.points[i].place.map(f32::from), here, part));
            spark(out, sheet, eye, window, place, size, self.white, colour(point.colour, STRENGTH));
        }
    }
}

/// A picture around a place, the smaller the farther away. The telescope does not make it larger, though it brings nearer all else.
#[allow(clippy::too_many_arguments)]
pub fn spark(out: &mut Flat, sheet: &Sheet, eye: &Eye, window: &Window, place: [f32; 3], size: f32, picture: usize, colour: [u8; 3]) {
    let (Some([x, y, ahead]), Some(&spot)) = (eye.on_screen(place), sheet.spots.get(picture)) else { return };
    if size <= 0.0 {
        return;
    }
    let half = size / ahead / 2.0;
    let ([left, top], [right, bottom]) = (window.place([x - half, y - half]), window.place([x + half, y + half]));
    out.quad([left, top, right, bottom], sheet.ends(spot), colour, depth(ahead));
}

/// A number that rises from somebody, always to be seen and always to be read.
fn number(out: &mut Flat, sheet: &Sheet, eye: &Eye, window: &Window, aged: &Aged, shows: i32) {
    const SMALLEST: f32 = 10.0;
    /// One over the other, so that they are bright.
    const TIMES: usize = 3;
    let Some([x, y, ahead]) = eye.on_screen(aged.place) else { return };
    let size = (aged.size() / (ahead * 2.0).max(1.0)).max(SMALLEST);
    let digits: Vec<usize> = shows.to_string().bytes().filter(u8::is_ascii_digit).map(|digit| usize::from(digit - b'0')).collect();
    let (middle, middle_y) = (x - digits.len() as f32 * size / 2.0, y - size / 2.0);
    let left = aged.left();
    let part = |shift: u32| ((u32::from(aged.piece.colour) >> shift & 0x1f) * left / 16) as u8;
    for (i, digit) in digits.into_iter().enumerate() {
        let x = middle + i as f32 * size;
        let half = size / 2.0;
        let ([left, top], [right, bottom]) = (window.place([x - half, middle_y - half]), window.place([x + half, middle_y + half]));
        for _ in 0..TIMES {
            out.quad([left, top, right, bottom], sheet.ends(sheet.spots[DIGITS + digit]), [part(10), part(5), part(0)], 0.0);
        }
    }
}

/// The colour of a ring. It begins far too bright: then its parts run over into each other, and it glitters.
fn ring_colour(colour: u16, age: i32) -> [u8; 4] {
    let part = |shift: u32| (i32::from(colour >> shift & 0x1f) * 400 / (age + 1).max(1)) as u32;
    let all = ((0xff00 | part(10)) << 8 | part(5)) << 8 | part(0);
    [(all >> 16) as u8, (all >> 8) as u8, all as u8, 255]
}

/// A flat ring around a place, made of pieces. As the original draws them their faces look down: a ring that is as wide as it should
/// be is seen from below only.
fn ring(out: &mut VertexWriter, sheet: &Sheet, now: &Glow, before: Option<&Glow>, part: f32) {
    /// In steps of which 1638.4 are a full turn. That is a little less than one; one more piece closes the ring.
    const ROUND: i32 = 1608;
    let Circle { parts, radius, width, age, colour, .. } = now.circle;
    if parts <= 0 {
        return;
    }
    let was = before.filter(|before| before.circle.is_on && before.circle.age <= age);
    let mixed = |now: i16, was_then: Option<i16>| was_then.map_or(now.into(), |was| mix(was.into(), now.into(), part));
    let radius = mixed(radius, was.map(|was| was.circle.radius));
    let inner = radius - mixed(width, was.map(|was| was.circle.width));
    let place = |axis: usize| mixed(now.place[axis], was.map(|was| was.place[axis]));
    let middle = [place(0), place(1), place(2)];
    let colour = ring_colour(colour, i32::from(age));
    let step = ROUND / i32::from(parts);
    let at = |i: i32, radius: f32| {
        let (sin, cos) = ((step * i * 5 / 2) as f32 / 4096.0 * TAU).sin_cos();
        [middle[0] + cos * radius, middle[1], middle[2] + sin * radius]
    };
    let [[left, top], [right, bottom]] = sheet.ends(sheet.spots[RING]);
    for i in 0..=i32::from(parts) {
        let corner = |i: i32, radius: f32, point: [f32; 2]| Corner { place: at(i, radius), colour, point };
        let outside = [corner(i, radius, [left, top]), corner(i + 1, radius, [right, top])];
        let inside = [corner(i + 1, inner, [right, bottom]), corner(i, inner, [left, bottom])];
        write_quad(out, &[outside[0], outside[1], inside[0], inside[1]]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_run_over() {
        // As it is, at the usual strength.
        assert_eq!(colour(0x4210, 100), [100, 100, 100]);
        assert_eq!(colour(0x7fff, 100), [193, 193, 193]);
        // Twice the usual one: each part is 373, and what does not fit goes on to the next.
        assert_eq!(colour(0x7fff, 193), [117 | 1, 117 | 1, 117]);
        assert_eq!(colour(0x001f, 193), [0, 1, 117]);
    }

    #[test]
    fn rings_begin_too_bright() {
        assert_eq!(ring_colour(14 << 10 | 14 << 5 | 15, 99), [56, 56, 60, 255]);
        // 5600 is 15e0, 6000 is 1770.
        assert_eq!(ring_colour(14 << 10 | 14 << 5 | 15, 0), [0xe0 | 0x15, 0xe0 | 0x17, 0x70, 255]);
    }

    #[test]
    fn pieces_go_on_between_steps() {
        let piece = |x: i16, age: u16| Piece { place: [x, 0, 0], age, size: 10, grows: 15, sort: 3, density: 0x10, ..Piece::default() };
        let glow = |pieces: Vec<Piece>| Glow {
            id: hogs_sim::world::ThingId(1),
            pieces,
            points: vec![],
            points_age: GONE,
            point_size: 0,
            place: [0; 3],
            circle: Circle::default(),
            shows: 0,
        };
        let (before, now) = (glow(vec![piece(0, 10), piece(0, 97), piece(5, 50)]), glow(vec![piece(100, 20), piece(40, 0), piece(9, 100)]));
        let seen: Vec<_> = aged(&now, Some(&before), 0.5).map(|aged| (aged.place[0], aged.age)).collect();
        assert_eq!(seen, [(50.0, 15.0), (40.0, 0.0)]);
        assert_eq!(aged(&now, None, 0.5).next().unwrap().size(), (30.0 + 100.0) * 6000.0);
    }
}
