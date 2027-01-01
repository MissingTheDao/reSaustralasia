//! Vectors, matrices and turns, computed the way the original does: every step rounded to single precision, sums in its order.
//! `a + b + c` is not the same number as `a + (b + c)`, and a battle grows such a difference into another battle.

use crate::waves::Waves;

use std::ops::{Add, Div, Mul, Neg, Sub};

/// A place or a direction: `y` is up.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Three rows. A matrix times a vector gives the rows' products with it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix(pub [[f32; 3]; 3]);

/// A turn as four numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quaternion {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// Steps of the game's angles in a full turn.
pub const FULL_TURN: i32 = 4096;

/// A number with its fraction cut off, as a whole number of 64 bits. What does not fit, and what is no number, gives the
/// smallest one, as the processor does it; callers take the lower bits of that, which are zero.
pub fn whole(x: f32) -> i64 {
    if x.abs() < 9_223_372_036_854_775_808.0 { x as i64 } else { i64::MIN }
}

/// [`whole`], of which the game mostly keeps 16 bits.
pub fn short(x: f32) -> i16 {
    whole(x) as i16
}

/// Sine and cosine come from the processor at full length and are rounded when they are stored.
fn sin(angle: f32) -> f32 {
    f64::from(angle).sine() as f32
}

fn cos(angle: f32) -> f32 {
    f64::from(angle).cosine() as f32
}

/// An angle in the game's steps as the usual one. This is one of two ways the game does it, which differ in the last bit.
pub fn radians(steps: i32) -> f32 {
    steps as f32 * std::f32::consts::PI * (2.0 / FULL_TURN as f32)
}

/// The other way, with the factor worked out before.
pub fn radians_in_one(steps: i32) -> f32 {
    steps as f32 * 0.001_533_980_8
}

impl Vector {
    pub const ZERO: Vector = Vector::new(0.0, 0.0, 0.0);
    pub const UP: Vector = Vector::new(0.0, 1.0, 0.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Vector { x, y, z }
    }

    /// From whole numbers, as the places of a map are given.
    pub fn of([x, y, z]: [i16; 3]) -> Self {
        Vector::new(f32::from(x), f32::from(y), f32::from(z))
    }

    /// The place in whole numbers.
    pub fn whole(self) -> [i16; 3] {
        [self.x, self.y, self.z].map(short)
    }

    pub fn dot(self, other: Vector) -> f32 {
        self.y * other.y + self.x * other.x + self.z * other.z
    }

    pub fn cross(self, other: Vector) -> Vector {
        Vector::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn length_squared(self) -> f32 {
        self.y * self.y + self.z * self.z + self.x * self.x
    }

    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    /// The product with itself, summed from `x` on.
    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    /// Length 1, nearly: see [`coarse_inverse_root`]. The sum is [`Vector::length_squared`]'s.
    pub fn coarse_direction(self) -> Vector {
        self * coarse_inverse_root(self.length_squared())
    }

    /// The length by [`coarse_root`].
    pub fn coarse_length(self) -> f32 {
        coarse_root(self.length_squared())
    }

    /// Length 1 in the same direction. A vector without a length gives no numbers.
    pub fn direction(self) -> Vector {
        self.direction_and_length().0
    }

    pub fn direction_and_length(self) -> (Vector, f32) {
        let length = self.length();
        (Vector::new(self.x / length, self.y / length, self.z / length), length)
    }

    /// [`Vector::direction`], and up for a vector without a length.
    pub fn direction_or_up(self) -> Vector {
        if self.length() <= 0.0 { Vector::UP } else { self.direction() }
    }
}

impl Add for Vector {
    type Output = Vector;
    fn add(self, other: Vector) -> Vector {
        Vector::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Vector {
    type Output = Vector;
    fn sub(self, other: Vector) -> Vector {
        Vector::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Mul<f32> for Vector {
    type Output = Vector;
    fn mul(self, factor: f32) -> Vector {
        Vector::new(self.x * factor, self.y * factor, self.z * factor)
    }
}

impl Div<f32> for Vector {
    type Output = Vector;
    fn div(self, by: f32) -> Vector {
        Vector::new(self.x / by, self.y / by, self.z / by)
    }
}

impl Neg for Vector {
    type Output = Vector;
    fn neg(self) -> Vector {
        Vector::new(-self.x, -self.y, -self.z)
    }
}

impl Matrix {
    pub const ONE: Matrix = Matrix([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

    pub fn about_x(angle: f32) -> Matrix {
        let (s, c) = (sin(angle), cos(angle));
        Matrix([[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]])
    }

    pub fn about_y(angle: f32) -> Matrix {
        let (s, c) = (sin(angle), cos(angle));
        Matrix([[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]])
    }

    pub fn about_z(angle: f32) -> Matrix {
        let (s, c) = (sin(angle), cos(angle));
        Matrix([[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]])
    }

    pub fn column(&self, i: usize) -> Vector {
        Vector::new(self.0[0][i], self.0[1][i], self.0[2][i])
    }

    /// Rows and columns exchanged: the turn back.
    pub fn turned_back(&self) -> Matrix {
        Matrix([0, 1, 2].map(|i| {
            let Vector { x, y, z } = self.column(i);
            [x, y, z]
        }))
    }

    /// The angles in the game's steps, each 0 to 4095, that [`Matrix::of_angles`] makes this matrix from.
    pub fn angles(&self) -> [i32; 3] {
        let [first, second, third] = self.0;
        if first[1] == 0.0 && second[1] == 1.0 && third[1] == 0.0 {
            return [0, -steps(-first[2], first[0]) & 0xfff, 0];
        }
        let [mut x, mut y, mut z] = if first[2] == 1.0 || first[2] == -1.0 {
            [0, whole(first[2] * 1024.0) as i32, steps(-second[0], second[1])]
        } else {
            [steps(-second[2], third[2]), steps(first[2], (1.0 - first[2] * first[2]).sqrt()), steps(-first[1], first[0])]
        };
        if !(-0x3ff..=0x3fe).contains(&z) {
            (x, y, z) = (x + 0x800, 0x800 - y, z + 0x800);
        }
        [x, y, z].map(|angle| angle & 0xfff)
    }

    /// Turned about z first, then y, then x. Angles in the game's steps.
    pub fn of_angles([x, y, z]: [i32; 3]) -> Matrix {
        Matrix::about_x(radians(x)) * (Matrix::about_y(radians(y)) * Matrix::about_z(radians(z)))
    }

    /// Turned about z first, then x, then y.
    pub fn of_angles_y_last([y, x, z]: [i32; 3]) -> Matrix {
        Matrix::about_y(radians(y)) * (Matrix::about_x(radians(x)) * Matrix::about_z(radians(z)))
    }
}

/// Arc tangent in the game's steps.
fn steps(y: f32, x: f32) -> i32 {
    /// Steps in one radian; the original's own number, a little off.
    const STEPS: f64 = 651.898_646_923_035_9;
    whole((f64::from(y).angle_over(f64::from(x)) * STEPS) as f32) as i32
}

impl Mul for Matrix {
    type Output = Matrix;
    fn mul(self, other: Matrix) -> Matrix {
        let columns = [0, 1, 2].map(|i| other.column(i));
        Matrix(self.0.map(|[x, y, z]| columns.map(|column| Vector::new(x, y, z).dot(column))))
    }
}

impl Mul<Vector> for Matrix {
    type Output = Vector;
    fn mul(self, v: Vector) -> Vector {
        let [x, y, z] = self.0.map(|[x, y, z]| Vector::new(x, y, z).dot(v));
        Vector::new(x, y, z)
    }
}

impl From<Matrix> for Quaternion {
    fn from(Matrix(m): Matrix) -> Self {
        let trace = m[0][0] + m[1][1] + m[2][2];
        if trace > 0.0 {
            let root = (trace + 1.0).sqrt();
            let factor = 0.5 / root;
            return Quaternion {
                x: (m[1][2] - m[2][1]) * factor,
                y: (m[2][0] - m[0][2]) * factor,
                z: (m[0][1] - m[1][0]) * factor,
                w: root * 0.5,
            };
        }
        // The largest number of the diagonal leads.
        let mut i = usize::from(m[0][0] < m[1][1]);
        if m[i][i] < m[2][2] {
            i = 2;
        }
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let root = (m[i][i] - m[j][j] - m[k][k] + 1.0).sqrt();
        let factor = 0.5 / root;
        let mut q = [0.0; 3];
        q[i] = root * 0.5;
        q[j] = (m[i][j] + m[j][i]) * factor;
        q[k] = (m[k][i] + m[i][k]) * factor;
        Quaternion { x: q[0], y: q[1], z: q[2], w: (m[j][k] - m[k][j]) * factor }
    }
}

impl From<Quaternion> for Matrix {
    fn from(Quaternion { x, y, z, w }: Quaternion) -> Self {
        Matrix([
            [1.0 - (y * y + z * z) * 2.0, (x * y + w * z) * 2.0, (x * z - w * y) * 2.0],
            [(x * y - w * z) * 2.0, 1.0 - (z * z + x * x) * 2.0, (x * w + z * y) * 2.0],
            [(w * y + x * z) * 2.0, (z * y - x * w) * 2.0, 1.0 - (y * y + x * x) * 2.0],
        ])
    }
}

impl Quaternion {
    /// Brings the length back to about 1, by [`coarse_root`].
    pub fn renewed(self) -> Quaternion {
        let Quaternion { x, y, z, w } = self;
        let length = coarse_root(w * w + (z * z + (y * y + x * x)));
        Quaternion { x: x / length, y: y / length, z: z / length, w: w / length }
    }
}

/// The square root of the original's physics: a first guess from the upper ten bits, made better once. It is off by a
/// few millionths at most, and the sizes of bodies come from it.
pub fn coarse_root(x: f32) -> f32 {
    const EXPONENT: u32 = 0x7f80_0000;
    // The lowest bit of the exponent and nine of the number, set to a number from 0.5 to 2.
    let upper = f32::from_bits(x.to_bits() >> 14 << 14 & 0x00ff_ffff | 0x3f00_0000);
    let digits = upper.sqrt().to_bits() & 0x007f_e000;
    let exponent = (x.to_bits() & EXPONENT).wrapping_add(0x3f80_0000) >> 1 & EXPONENT;
    let guess = f32::from_bits(exponent | digits);
    (3.0 - guess * guess / x) * guess * 0.5
}

/// One over the square root, by the first guess alone: good to about one part in a thousand. The directions of hits come
/// from it, so they are only nearly of length 1.
pub fn coarse_inverse_root(x: f32) -> f32 {
    const EXPONENT: u32 = 0x7f80_0000;
    let upper = f32::from_bits(x.to_bits() >> 14 << 14 & 0x00ff_ffff | 0x3f00_0000);
    // Exactly 1 counts as a little less.
    let digits = if upper == 1.0 { 0x007f_e000 } else { (1.0 / upper.sqrt()).to_bits() & 0x007f_e000 };
    let exponent = 0xbe00_0000_u32.wrapping_sub(x.to_bits() & EXPONENT) >> 1 & EXPONENT;
    f32::from_bits(exponent | digits)
}

/// Where the way from `start` to `end` meets the plane `normal` · place = `distance`, and at what part of the way.
pub fn meeting(start: Vector, end: Vector, normal: Vector, distance: f32) -> Option<(f32, Vector)> {
    let height = distance - start.dot(normal);
    let way = end - start;
    let along = way.dot(normal);
    let same_side = height >= 0.0 && along > 0.0 || height < 0.0 && along < 0.0;
    if !same_side || height.abs() > along.abs() {
        return None;
    }
    let part = height / along;
    Some((part, start + way * part))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_go_in_the_order_of_the_original() {
        // y and x cancel before z comes; in the usual order from x on nothing would be left of the 1.
        let (a, b) = (Vector::new(1e8, -1e8, 1.0), Vector::new(1.0, 1.0, 1.0));
        assert_eq!(a.dot(b), 1.0);
        assert_eq!(Vector::new(1.0, 1e8, 0.0).dot(Vector::new(1.0, 1.0, -1.0)), 1e8);
    }

    #[test]
    fn whole_numbers_as_the_processor_makes_them() {
        assert_eq!([1.9, -1.9, 40000.0, -40000.0].map(short), [1, -1, -25536, 25536]);
        assert_eq!([f32::NAN, f32::INFINITY, 1e30].map(short), [0; 3]);
    }

    #[test]
    fn angles_come_back() {
        for angles in [[0, 0, 0], [0, 100, 0], [0, 3000, 0], [100, 200, 300], [4000, 3900, 100], [1024, 512, 0]] {
            let back = Matrix::of_angles(angles).angles();
            for (a, b) in angles.iter().zip(back) {
                // Reading an angle cuts its fraction off towards zero, from whichever side it comes.
                assert!((a - b + 1).rem_euclid(FULL_TURN) <= 2, "{angles:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn a_turn_as_four_numbers_is_the_same_turn() {
        // Small turns, and large ones that take the other way through the diagonal.
        for angles in [[10, 20, 30], [2048, 100, 50], [100, 2048, 50], [70, 100, 2048], [2000, 2000, 10]] {
            let matrix = Matrix::of_angles(angles);
            let back = Matrix::from(Quaternion::from(matrix).renewed());
            for (row, other) in matrix.0.iter().zip(back.0) {
                for (a, b) in row.iter().zip(other) {
                    assert!((a - b).abs() < 1e-5, "{angles:?}: {matrix:?} came back as {back:?}");
                }
            }
        }
    }

    #[test]
    fn coarse_roots_are_nearly_right() {
        let mut worst = 0.0f64;
        for i in 1..20_000 {
            let x = i as f32 * 0.37;
            let error = (f64::from(coarse_root(x)) / f64::from(x).sqrt() - 1.0).abs();
            worst = worst.max(error);
        }
        // Nine bits choose the table's entry and ten are in it: the guess is off by up to 1/512, and one step makes 1.5 times
        // the square of that out of it.
        assert!(worst < 1.5 / 512.0 / 512.0 && worst > 1e-6, "{worst}");
    }

    #[test]
    fn a_way_meets_a_plane_only_inside() {
        let (up, down) = (Vector::new(0.0, 10.0, 0.0), Vector::new(4.0, -10.0, 0.0));
        assert_eq!(meeting(up, down, Vector::UP, 0.0), Some((0.5, Vector::new(2.0, 0.0, 0.0))));
        assert_eq!(meeting(up, down, Vector::UP, -11.0), None);
        assert_eq!(meeting(down, down, Vector::UP, 0.0), None);
    }
}
