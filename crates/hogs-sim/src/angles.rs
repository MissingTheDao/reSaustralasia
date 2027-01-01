//! Distances and directions in whole numbers, for all that is aimed, steered and measured.

use crate::math::whole;
use crate::waves::Waves;

/// Steps in one radian; the original has a slightly different number here than for the angles of a matrix.
/// Only the direction of a gun is worked out with these.
pub(crate) const FINE_STEPS: f64 = 651.941_481_732_599_6;
pub(crate) const STEPS: f64 = 651.898_628_763_671_2;

/// Cosine and sine of an angle in the game's steps.
pub(crate) fn cos_sin(angle: i32) -> (f64, f64) {
    let radians = (angle & 0xfff) as f32 * (2.0 * std::f32::consts::PI) * (1.0 / 4096.0);
    (f64::from(radians).cosine(), f64::from(radians).sine())
}

/// A whole number times a fraction, rounded to single precision.
fn part(length: i32, of: f64) -> f32 {
    (f64::from(length) * of) as f32
}

/// How far one gets along both axes on a way of `length` in the direction `angle`.
pub fn along(length: i32, angle: i32) -> [i32; 2] {
    let (cos, sin) = cos_sin(angle);
    [cos, sin].map(|of| whole(part(length, of)) as i32)
}

/// The direction of a way, 0 to 4095.
pub fn direction(x: i32, y: i32) -> i32 {
    if x == 0 && y == 0 {
        return 0;
    }
    whole((f64::from(y).angle_over(f64::from(x)) * STEPS) as f32) as i32 & 0xfff
}

/// The distance of two places, cut to a whole number.
pub fn distance(a: [i16; 3], b: [i16; 3]) -> i32 {
    // The sum can pass 31 bits on the way from one corner of a map to the other.
    let squares = [0, 1, 2].map(|i| (i32::from(a[i]) - i32::from(b[i])).wrapping_pow(2));
    let sum = squares[1].wrapping_add(squares[2]).wrapping_add(squares[0]);
    whole(f64::from(sum.wrapping_abs()).sqrt() as f32) as i32
}

/// Heading and rise of the way from one place to another.
pub fn heading_and_rise(from: [i16; 3], to: [i16; 3]) -> [i32; 2] {
    let [x, y, z] = [0, 1, 2].map(|i| i32::from(to[i]) - i32::from(from[i]));
    let flat = (z as f32 * z as f32 + x as f32 * x as f32).sqrt();
    [direction(x, z), direction(whole(flat) as i32, y)]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// `place` turned about an axis through `centre`.
pub fn turned(place: [i16; 3], centre: [i16; 3], angle: i32, axis: Axis) -> [i16; 3] {
    let mut from_centre = [0, 1, 2].map(|i| place[i].wrapping_sub(centre[i]));
    let (first, second) = match axis {
        Axis::X => (1, 2),
        Axis::Y => (0, 2),
        Axis::Z => (0, 1),
    };
    let (cos, sin) = cos_sin(angle);
    let (a, b) = (i32::from(from_centre[first]), i32::from(from_centre[second]));
    // The first product loses its fraction before the second comes to it.
    let cut = |x: f32| whole(x) as i32 as f32;
    from_centre[first] = whole(cut(part(a, cos)) - part(b, sin)) as i16;
    from_centre[second] = whole(cut(part(a, sin)) + part(b, cos)) as i16;
    [0, 1, 2].map(|i| from_centre[i].wrapping_add(centre[i]))
}

/// `place` turned about `centre` by `roll`, in a plane that stands at `heading`.
pub fn rolled(place: [i16; 3], centre: [i16; 3], heading: i32, roll: i32) -> [i16; 3] {
    let flat = turned(place, centre, -heading, Axis::Y);
    turned(turned(flat, centre, roll, Axis::Z), centre, heading, Axis::Y)
}
