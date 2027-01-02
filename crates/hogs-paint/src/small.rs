//! Small tools for pictures: soft edges, enlarging, filling, slopes.

use crate::{Colour, M, Painter};

/// Numbers that can be added and weighed: a brightness or a colour.
pub trait Part: Copy + Default {
    fn plus(self, other: Self) -> Self;
    fn times(self, by: f32) -> Self;
}

impl Part for f32 {
    fn plus(self, other: f32) -> f32 {
        self + other
    }
    fn times(self, by: f32) -> f32 {
        self * by
    }
}

impl Part for Colour {
    fn plus(self, other: Colour) -> Colour {
        [self[0] + other[0], self[1] + other[1], self[2] + other[2], self[3] + other[3]]
    }
    fn times(self, by: f32) -> Colour {
        self.map(|part| part * by)
    }
}

pub fn mean(c: Colour) -> f32 {
    (c[0] + c[1] + c[2]) / 3.0
}

pub fn means(a: &[Colour]) -> Vec<f32> {
    a.iter().map(|&c| mean(c)).collect()
}

pub fn clamped(c: Colour, least: f32, most: f32) -> Colour {
    c.map(|part| part.clamp(least, most))
}

fn side(len: usize) -> usize {
    let side = len.isqrt();
    debug_assert_eq!(side * side, len);
    side
}

/// Three boxes of `2r + 1`, close to a bell curve of `width` fine points.
pub fn blur<T: Part>(a: &[T], width: f32) -> Vec<T> {
    let r = ((((4.0 * width * width + 1.0).sqrt() - 1.0) / 2.0) + 0.5) as usize;
    let mut a = a.to_vec();
    if r == 0 {
        return a;
    }
    let w = side(a.len());
    let part = 1.0 / (2 * r + 1) as f32;
    let mut line = vec![T::default(); w];
    let mut other = vec![T::default(); a.len()];
    for _ in 0..3 {
        for row in a.chunks_exact_mut(w) {
            let mut sum = row[0].times(r as f32);
            for i in 0..=r {
                sum = sum.plus(row[i.min(w - 1)]);
            }
            for i in 0..w {
                line[i] = sum.times(part);
                sum = sum.plus(row[(i + r + 1).min(w - 1)]).plus(row[i.saturating_sub(r)].times(-1.0));
            }
            row.copy_from_slice(&line);
        }
        // All columns at once, row by row.
        for (sum, &first) in line.iter_mut().zip(&a[..w]) {
            *sum = first.times(r as f32);
        }
        for i in 0..=r {
            let row = &a[i.min(w - 1) * w..][..w];
            line.iter_mut().zip(row).for_each(|(sum, &v)| *sum = sum.plus(v));
        }
        for y in 0..w {
            let (coming, going) = (&a[(y + r + 1).min(w - 1) * w..][..w], &a[y.saturating_sub(r) * w..][..w]);
            for (((out, sum), &more), &less) in other[y * w..][..w].iter_mut().zip(&mut line).zip(coming).zip(going) {
                *out = sum.times(part);
                *sum = sum.plus(more).plus(less.times(-1.0));
            }
        }
        std::mem::swap(&mut a, &mut other);
    }
    a
}

/// A bell curve on the original's points; its edges are held.
pub fn soft_low<T: Part>(a: &[T], width: f64) -> Vec<T> {
    let bell: Vec<f64> = (-8..=8).map(|i| (-0.5 * (f64::from(i) / width).powi(2)).exp()).collect();
    let sum: f64 = bell.iter().sum();
    let bell: Vec<(isize, f32)> = bell.iter().enumerate().map(|(i, v)| (i as isize - 8, (v / sum) as f32)).filter(|&(_, v)| v > 1e-7).collect();
    let held = |i: usize, by: isize| (i as isize - by).clamp(0, M as isize - 1) as usize;
    let mut across = vec![T::default(); M * M];
    for (row, out) in a.chunks_exact(M).zip(across.chunks_exact_mut(M)) {
        for (x, out) in out.iter_mut().enumerate() {
            *out = bell.iter().fold(T::default(), |sum, &(by, v)| sum.plus(row[held(x, by)].times(v)));
        }
    }
    let mut out = vec![T::default(); M * M];
    for (y, row) in out.chunks_exact_mut(M).enumerate() {
        for &(by, v) in &bell {
            let from = &across[held(y, by) * M..][..M];
            row.iter_mut().zip(from).for_each(|(out, &a)| *out = out.plus(a.times(v)));
        }
    }
    out
}

/// How much the brightness changes around every point.
pub fn unrest(l: &[f32], width: f64) -> Vec<f32> {
    let squares = soft_low(&l.iter().map(|l| l * l).collect::<Vec<_>>(), width);
    squares.iter().zip(soft_low(l, width)).map(|(square, l)| (square - l * l).max(0.0).sqrt()).collect()
}

/// Colours where nothing is, from what is beside.
pub fn fill<T: Part>(c: &[T], there: &[bool]) -> Vec<T> {
    let mut out = c.to_vec();
    let mut there = there.to_vec();
    if !there.contains(&true) {
        return out;
    }
    while there.contains(&false) {
        let mut next = Vec::new();
        for i in (0..M * M).filter(|&i| !there[i]) {
            let (x, y) = (i % M, i / M);
            let beside = [(x > 0).then(|| i - 1), (x + 1 < M).then(|| i + 1), (y > 0).then(|| i - M), (y + 1 < M).then(|| i + M)];
            let (sum, n) = beside.into_iter().flatten().filter(|&j| there[j]).fold((T::default(), 0.0), |(sum, n), j| (sum.plus(out[j]), n + 1.0));
            if n > 0.0 {
                next.push((i, sum.times(1.0 / n)));
            }
        }
        for (i, colour) in next {
            (out[i], there[i]) = (colour, true);
        }
    }
    out
}

/// The change across and down, per fine point.
pub fn change(a: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let w = side(a.len());
    let (mut across, mut along) = (vec![0.0; a.len()], vec![0.0; a.len()]);
    for y in 0..w {
        let (row, up, down) = (&a[y * w..][..w], &a[y.saturating_sub(1) * w..][..w], &a[(y + 1).min(w - 1) * w..][..w]);
        let half = if y == 0 || y == w - 1 { 1.0 } else { 0.5 };
        for x in 0..w {
            along[y * w + x] = (down[x] - up[x]) * half;
        }
        let out = &mut across[y * w..][..w];
        for x in 1..w - 1 {
            out[x] = (row[x + 1] - row[x - 1]) * 0.5;
        }
        (out[0], out[w - 1]) = (row[1] - row[0], row[w - 1] - row[w - 2]);
    }
    (across, along)
}

/// The plain good enlargement (Lanczos), as weights of up to six points for every fine one.
pub struct Enlarge {
    s: usize,
    weights: Vec<(usize, [f32; 6])>,
}

impl Enlarge {
    pub fn new(s: usize) -> Enlarge {
        let sinc = |x: f64| if x == 0.0 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
        let weights = (0..M * s).map(|x| {
            let middle = (x as f64 + 0.5) / s as f64;
            let from = (middle - 2.5).floor().max(0.0) as usize;
            let to = ((middle + 3.5).floor() as usize).min(M);
            let mut weights = [0.0; 6];
            for i in from..to {
                let d = i as f64 + 0.5 - middle;
                weights[i - from] = if d.abs() >= 3.0 { 0.0 } else { sinc(d) * sinc(d / 3.0) };
            }
            let sum: f64 = weights.iter().sum();
            // Six points from `first` on, even at the lower right end.
            let first = from.min(M - 6);
            let mut held = [0.0; 6];
            (from..to).for_each(|i| held[i - first] = (weights[i - from] / sum) as f32);
            (first, held)
        }).collect();
        Enlarge { s, weights }
    }

    pub fn smooth<T: Part>(&self, a: &[T]) -> Vec<T> {
        let c = M * self.s;
        let mut out = Vec::with_capacity(c * c);
        for &(from, ref weights) in &self.weights {
            let mut row = [T::default(); M];
            for (i, &v) in weights.iter().enumerate() {
                row.iter_mut().zip(&a[(from + i) * M..][..M]).for_each(|(out, &a)| *out = out.plus(a.times(v)));
            }
            out.extend(self.weights.iter().map(|&(from, ref weights)| {
                weights.iter().zip(&row[from..from + 6]).fold(T::default(), |sum, (&v, &a)| sum.plus(a.times(v)))
            }));
        }
        out
    }
}

impl Painter {
    pub fn smooth<T: Part>(&self, a: &[T]) -> Vec<T> {
        self.enlarge.smooth(a)
    }

    /// Softer by a bell curve of so many points of the original.
    pub fn soften<T: Part>(&self, a: &[T], points: f32) -> Vec<T> {
        blur(a, points * self.s as f32)
    }

    /// Every point as often as it is finer.
    pub fn up(&self, a: impl Fn(usize) -> f32) -> Vec<f32> {
        let (s, c) = (self.s, self.c());
        (0..c * c).map(|i| a(i / c / s * M + i % c / s)).collect()
    }

    pub fn down(&self, a: &[Colour]) -> Vec<Colour> {
        let (s, c) = (self.s, self.c());
        let mut out = vec![[0.0; 4]; M * M];
        for (y, row) in a.chunks_exact(c).enumerate() {
            for (x, part) in row.chunks_exact(s).enumerate() {
                let out = &mut out[y / s * M + x];
                *out = part.iter().fold(*out, |sum, &c| sum.plus(c));
            }
        }
        let part = 1.0 / (s * s) as f32;
        out.iter().map(|sum| sum.times(part)).collect()
    }

    /// How much a surface of this height turns to the left above, where the light is.
    pub fn slope(&self, a: &[f32]) -> Vec<f32> {
        let (across, along) = change(a);
        let k = self.s as f32 / 8.0;
        across.iter().zip(along).map(|(x, y)| (x * 0.6 + y * 0.8) * k).collect()
    }

    /// The picture put to the right and down by so many fine points, its edges held.
    pub fn shifted<T: Part>(&self, a: &[T], right: isize, down: isize) -> Vec<T> {
        let c = self.c() as isize;
        let mut out = Vec::with_capacity(a.len());
        for y in 0..c {
            let row = &a[((y - down).clamp(0, c - 1) * c) as usize..][..c as usize];
            out.extend((0..c).map(|x| row[(x - right).clamp(0, c - 1) as usize]));
        }
        out
    }
}
