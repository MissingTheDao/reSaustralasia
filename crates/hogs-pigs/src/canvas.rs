//! What the tailor draws on: pieces laid on each other with light, shadow, seams and grooves. All places and widths are in points of the
//! original, (0, 0) is its left upper corner; light comes from the left above. The reference in Python is `tools/paint.py`.

use crate::body::Height;
use crate::chance::{Row, nth};
use crate::shapes::{self, Body, Shape, dot, line, rect, ring};
use crate::strokes::{self, Hair};
use std::collections::HashMap;
use std::rc::Rc;

pub type Rgb = [f32; 3];

/// A picture of the original, or one drawn anew: red, green, blue, and whether it is there.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub size: [usize; 2],
    pub points: Vec<[u8; 4]>,
}

pub struct Drawn {
    pub picture: Picture,
    pub height: Option<Height>,
}

/// A colour: that of a point of the original, or one of its own.
#[derive(Debug, Clone, Copy)]
pub enum Ink {
    At(usize, usize),
    Is(Rgb),
}

impl From<(i32, i32)> for Ink {
    fn from((x, y): (i32, i32)) -> Ink {
        Ink::At(x as usize, y as usize)
    }
}

impl From<Rgb> for Ink {
    fn from(colour: Rgb) -> Ink {
        Ink::Is(colour)
    }
}

impl From<&str> for Ink {
    fn from(name: &str) -> Ink {
        Ink::Is(hex(name))
    }
}

pub fn hex(name: &str) -> Rgb {
    [0, 3, 6].map(|i| f32::from(u8::from_str_radix(&name[i..i + 2], 16).expect("six digits")))
}

pub fn by(colour: Rgb, factor: f32) -> Rgb {
    colour.map(|v| v * factor)
}

/// Brighter, but no brighter than a screen can show.
pub fn more(colour: Rgb, factor: f32, plus: f32) -> Rgb {
    colour.map(|v| (v * factor + plus).clamp(0.0, 255.0))
}

pub fn at_least(colour: Rgb, least: f32) -> Rgb {
    colour.map(|v| v.max(least))
}

pub fn mean(colour: Rgb) -> f32 {
    (colour[0] + colour[1] + colour[2]) / 3.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mat {
    Cloth,
    Leather,
    /// Webbing, its ribs upright or lying.
    Web,
    Weby,
    Metal,
    Plain,
}

/// How a piece lies on the others.
#[derive(Clone, Copy)]
pub struct Lay {
    pub mat: Mat,
    /// The dark line around it.
    pub edge: Option<Ink>,
    pub rim: f64,
    /// How far it stands out, in units of the model.
    pub up: f32,
    /// How round it is, and how strong light and dark are on it.
    pub size: f64,
    pub amount: f32,
    pub shadow: f32,
    /// How far its shadow falls, and how soft.
    pub sh: [f64; 3],
}

pub const LAY: Lay = Lay { mat: Mat::Cloth, edge: None, rim: 1.5, up: 3.5, size: 0.5, amount: 0.34, shadow: 0.5, sh: [0.35, 0.45, 0.5] };

/// How strongly the colour of the original is brought back in the end.
#[derive(Clone, Copy)]
pub struct Finish {
    pub width: f64,
    pub strength: f32,
    /// As drawn.
    pub is_raw: bool,
    /// From this row on nothing stands out: it lies against another piece there.
    pub level: Option<f32>,
}

pub const FINISH: Finish = Finish { width: 1.0, strength: 0.9, is_raw: false, level: None };

trait Part: Copy + Default {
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

impl Part for Rgb {
    fn plus(self, other: Rgb) -> Rgb {
        [self[0] + other[0], self[1] + other[1], self[2] + other[2]]
    }
    fn times(self, by: f32) -> Rgb {
        self.map(|v| v * by)
    }
}

/// Three boxes, close to a bell curve of `width` fine points.
pub fn blur(a: &[f32], [w, h]: [usize; 2], width: f64) -> Vec<f32> {
    let r = (((4.0 * width * width + 1.0).sqrt() - 1.0) / 2.0).round_ties_even() as usize;
    let r = r.min(w - 1).min(h - 1);
    let mut a = a.to_vec();
    if r == 0 {
        return a;
    }
    let part = 1.0 / (2 * r + 1) as f32;
    let mut line = vec![0.0; w];
    let mut other = vec![0.0; a.len()];
    for _ in 0..3 {
        for row in a.chunks_exact_mut(w) {
            let mut sum = row[0] * r as f32 + row[..=r].iter().sum::<f32>();
            for i in 0..w {
                line[i] = sum * part;
                sum += row[(i + r + 1).min(w - 1)] - row[i.saturating_sub(r)];
            }
            row.copy_from_slice(&line);
        }
        line.iter_mut().zip(&a[..w]).for_each(|(sum, first)| *sum = first * r as f32);
        for i in 0..=r {
            line.iter_mut().zip(&a[i * w..][..w]).for_each(|(sum, v)| *sum += v);
        }
        for y in 0..h {
            let (coming, going) = (&a[(y + r + 1).min(h - 1) * w..][..w], &a[y.saturating_sub(r) * w..][..w]);
            for (((out, sum), more), less) in other[y * w..][..w].iter_mut().zip(&mut line).zip(coming).zip(going) {
                *out = *sum * part;
                *sum += more - less;
            }
        }
        std::mem::swap(&mut a, &mut other);
    }
    a
}

/// A bell curve on the original's points; its edges are held.
fn blur_low<T: Part>(a: &[T], [w, h]: [usize; 2], width: f64) -> Vec<T> {
    let bell: Vec<f64> = (-8..=8).map(|i| (-0.5 * (f64::from(i) / width.max(0.01)).powi(2)).exp()).collect();
    let sum: f64 = bell.iter().sum();
    let held = |i: usize, by: usize, most: usize| (i as isize + 8 - by as isize).clamp(0, most as isize - 1) as usize;
    let gather = |at: &dyn Fn(usize) -> T| bell.iter().enumerate().fold(T::default(), |out, (i, v)| out.plus(at(i).times((v / sum) as f32)));
    let across: Vec<T> = (0..w * h).map(|i| gather(&|by| a[i / w * w + held(i % w, by, w)])).collect();
    (0..w * h).map(|i| gather(&|by| across[held(i / w, by, h) * w + i % w])).collect()
}

/// The plain good enlargement (Lanczos).
fn smooth(a: &[Rgb], [w, h]: [usize; 2], s: usize) -> Vec<Rgb> {
    let sinc = |x: f64| if x == 0.0 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
    // Six points for every place between two of them.
    let weights: Vec<(isize, [f32; 6])> = (0..s).map(|x| {
        let middle = (x as f64 + 0.5) / s as f64;
        let first = (middle - 2.5).floor() as isize;
        let raw: [f64; 6] = std::array::from_fn(|i| { let d = (first + i as isize) as f64 + 0.5 - middle; if d.abs() >= 3.0 { 0.0 } else { sinc(d) * sinc(d / 3.0) } });
        let sum: f64 = raw.iter().sum();
        (first, raw.map(|v| (v / sum) as f32))
    }).collect();
    let gather = |i: usize, most: usize, at: &dyn Fn(usize) -> Rgb| {
        let (first, weights) = &weights[i % s];
        weights.iter().enumerate().fold([0.0; 3], |out: Rgb, (k, &v)| out.plus(at(((i / s) as isize + first + k as isize).clamp(0, most as isize - 1) as usize).times(v)))
    };
    let wide: Vec<Rgb> = (0..w * s * h).map(|i| gather(i % (w * s), w, &|x| a[i / (w * s) * w + x])).collect();
    (0..w * s * h * s).map(|i| gather(i / (w * s), h, &|y| wide[y * w * s + i % (w * s)])).collect()
}

fn down(a: &[Rgb], [w, h]: [usize; 2], s: usize) -> Vec<Rgb> {
    let mut out = vec![[0.0; 3]; w * h];
    for (i, &v) in a.iter().enumerate() {
        let to = &mut out[i / (w * s) / s * w + i % (w * s) / s];
        *to = to.plus(v);
    }
    out.into_iter().map(|v| v.times(1.0 / (s * s) as f32)).collect()
}

type Key = (u64, u64, u64, usize);

pub struct Canvas<'a> {
    pub o: &'a Picture,
    pub n: usize,
    pub w: f64,
    pub h: f64,
    /// Fine points for one of the original.
    pub s: usize,
    pub im: Vec<Rgb>,
    /// How far everything stands out.
    pub out: Vec<f32>,
    /// What is lit gets a little paler, too.
    has_glow: bool,
    noises: HashMap<Key, Rc<Vec<f32>>>,
    cloths: HashMap<(Mat, u64), Rc<Vec<f32>>>,
}

impl<'a> Canvas<'a> {
    fn empty(o: &'a Picture, n: usize, s: usize) -> Canvas<'a> {
        let [w, h] = o.size;
        let count = w * s * h * s;
        Canvas { o, n, w: w as f64, h: h as f64, s, im: vec![[0.0; 3]; count], out: vec![0.0; count], has_glow: true, noises: HashMap::new(), cloths: HashMap::new() }
    }

    pub fn new(o: &'a Picture, n: usize, s: usize, base: (i32, i32), mat: Mat) -> Canvas<'a> {
        let mut c = Canvas::empty(o, n, s);
        let (colour, cloth) = (c.ink(base.into()), c.cloth(mat, n as u64));
        c.im = cloth.iter().map(|&v| by(colour, v)).collect();
        c
    }

    /// Skin with fine bristles.
    pub fn skin(o: &'a Picture, n: usize, s: usize, base: impl Into<Ink>, seed: u64, has_glow: bool) -> Canvas<'a> {
        let mut c = Canvas::empty(o, n, s);
        c.has_glow = has_glow;
        let colour = c.ink(base.into());
        let (lumps, grain) = (c.noise(9.0, 7.0, seed, 2), c.noise(0.45, 0.45, seed + 1, 2));
        c.im = lumps.iter().zip(grain.iter()).map(|(a, b)| by(colour, 1.0 + 0.018 * a + 0.016 * b)).collect();
        let k = s as f64 / 8.0;
        let mut r = Row::new(seed);
        let count = (c.w * c.h * 0.5) as usize;
        let [wide, high] = c.size().map(|v| v as f64);
        let x = r.many(count, |r| r.within(0.0, wide));
        let y = r.many(count, |r| r.within(0.0, high));
        let length = r.many(count, |r| r.within(5.0, 11.0) * k);
        let angle = r.many(count, |r| std::f64::consts::FRAC_PI_2 + r.bell(0.35));
        let bend = r.many(count, |r| r.bell(1.0) * k);
        let light = r.many(count, |r| r.one_of(if has_glow { [1.08, 0.93] } else { [1.07, 0.94] }));
        for i in 0..count {
            let hair = Hair { at: [x[i] as f32, y[i] as f32], length: length[i] as f32, width: k as f32, angle: angle[i] as f32, bend: bend[i] as f32, colour: by(colour, light[i]), solid: 0.28, light: 0.0 };
            strokes::draw(&mut c.im, [c.o.size[0] * s, c.o.size[1] * s], &hair);
        }
        c
    }

    /// In fine points.
    pub fn size(&self) -> [usize; 2] {
        self.o.size.map(|side| side * self.s)
    }

    /// A length given in fine points of the large size.
    fn px(&self, n: f64) -> isize {
        (n * self.s as f64 / 8.0 + 0.5).floor() as isize
    }

    pub fn at(&self, x: i32, y: i32) -> Rgb {
        let [r, g, b, _] = self.o.points[y as usize * self.o.size[0] + x as usize];
        [r, g, b].map(f32::from)
    }

    pub fn ink(&self, ink: Ink) -> Rgb {
        match ink {
            Ink::At(x, y) => self.at(x as i32, y as i32),
            Ink::Is(colour) => colour,
        }
    }

    /// Soft noise about 0, about -1 to 1, its cells so many points wide and high; it goes on over the edge.
    pub fn noise(&mut self, sx: f64, sy: f64, seed: u64, octaves: usize) -> Rc<Vec<f32>> {
        let key = (sx.to_bits(), sy.to_bits(), seed, octaves);
        if let Some(noise) = self.noises.get(&key) {
            return noise.clone();
        }
        let [wide, high] = self.size();
        let mut out = vec![0.0f32; wide * high];
        let (mut sx, mut sy, mut strength) = (sx, sy, 1.0);
        for q in 0..octaves as u64 {
            let (nx, ny) = ((self.w / sx).round_ties_even().max(1.0) as usize, (self.h / sy).round_ties_even().max(1.0) as usize);
            let v: Vec<f64> = (1..=nx * ny).map(|i| nth(seed * 16 + q, i as u64) * 2.0 - 1.0).collect();
            let places = |side: usize, n: usize| -> Vec<(usize, usize, f64)> {
                (0..side).map(|i| {
                    let x = (i as f64 + 0.5) / side as f64 * n as f64;
                    let (at, f) = (x as usize, x.fract());
                    (at % n, (at + 1) % n, f * f * f * (f * (f * 6.0 - 15.0) + 10.0))
                }).collect()
            };
            let xs = places(wide, nx);
            for (y, (y0, y1, fy)) in places(high, ny).into_iter().enumerate() {
                for (out, &(x0, x1, fx)) in out[y * wide..][..wide].iter_mut().zip(&xs) {
                    let row = |y: usize| v[y * nx + x0] * (1.0 - fx) + v[y * nx + x1] * fx;
                    *out = (f64::from(*out) + strength * (row(y0) * (1.0 - fy) + row(y1) * fy)) as f32;
                }
            }
            strength *= 0.5;
            (sx, sy) = (sx / 2.0, sy / 2.0);
        }
        let out = Rc::new(out);
        self.noises.insert(key, out.clone());
        out
    }

    /// Twill: fine slanting ribs, threads of unlike thickness, and worn places.
    pub fn weave(&mut self, amount: f32, seed: u64, pitch: f64) -> Vec<f32> {
        let (threads, worn) = (self.noise(0.35, 0.35, seed, 1), self.noise(5.0, 5.0, seed + 1, 3));
        let wide = self.size()[0];
        const TURN: f64 = std::f64::consts::TAU;
        (0..threads.len()).map(|i| {
            let (x, y) = ((i % wide) as f64, (i / wide) as f64);
            let ribs = ((x + y * 0.5) * TURN / (pitch * 1.7)).sin() * 0.5 + ((y - x * 0.5) * TURN / (pitch * 1.9)).sin() * 0.35;
            1.0 + amount * (ribs as f32 + 0.9 * threads[i] + 0.9 * worn[i])
        }).collect()
    }

    pub fn cloth(&mut self, mat: Mat, seed: u64) -> Rc<Vec<f32>> {
        if let Some(cloth) = self.cloths.get(&(mat, seed)) {
            return cloth.clone();
        }
        let wide = self.size()[0];
        let s = self.s;
        let rib = |at: usize| (at as f64 / s as f64 * std::f64::consts::TAU / 0.62).sin() as f32;
        let cloth: Vec<f32> = match mat {
            Mat::Cloth => {
                let (w, h) = (self.w.min(6.0), self.h.min(9.0));
                let lumps = self.noise(w, h, seed + 20, 2);
                self.weave(0.055, seed, 2.0).iter().zip(lumps.iter()).map(|(a, b)| a * (1.0 + 0.05 * b)).collect()
            }
            Mat::Leather => {
                let (pores, folds, worn) = (self.noise(0.7, 0.7, seed, 2), self.noise(1.3, 1.3, seed + 1, 2), self.noise(6.0, 6.0, seed + 2, 2));
                (0..pores.len()).map(|i| 1.0 + 0.065 * (pores[i] * 0.7 - 1.2 * (-folds[i].abs() * 14.0).exp() + worn[i])).collect()
            }
            Mat::Web => self.noise(0.4, 1.0, seed, 2).iter().enumerate().map(|(i, v)| 1.0 + 0.045 * rib(i % wide) + 0.05 * v).collect(),
            Mat::Weby => self.noise(1.0, 0.4, seed, 2).iter().enumerate().map(|(i, v)| 1.0 + 0.045 * rib(i / wide) + 0.05 * v).collect(),
            Mat::Metal => self.noise(0.4, 0.4, seed, 2).iter().map(|v| 1.0 + 0.04 * v).collect(),
            Mat::Plain => vec![1.0; self.im.len()],
        };
        let cloth = Rc::new(cloth);
        self.cloths.insert((mat, seed), cloth.clone());
        cloth
    }

    pub fn mask(&self, body: impl Into<Body>) -> Vec<f32> {
        shapes::mask(&body.into(), self.o.size, self.s)
    }

    /// Softer by so many points.
    pub fn soften(&self, m: &[f32], points: f64) -> Vec<f32> {
        blur(m, self.size(), points * self.s as f64)
    }

    /// Softer by so many fine points of the large size.
    pub fn soften_px(&self, m: &[f32], fine: f64) -> Vec<f32> {
        blur(m, self.size(), fine * self.s as f64 / 8.0)
    }

    pub fn put(&mut self, m: &[f32], colour: impl Into<Ink>, alpha: f32) {
        let colour = self.ink(colour.into());
        for (to, m) in self.im.iter_mut().zip(m) {
            let part = m * alpha;
            for (to, colour) in to.iter_mut().zip(colour) {
                *to += (colour - *to) * part;
            }
        }
    }

    /// A shape with hard edges.
    pub fn lay(&mut self, body: impl Into<Body>, colour: impl Into<Ink>, alpha: f32) {
        let m = self.mask(body);
        self.put(&m, colour, alpha);
    }

    /// A shape with edges so many fine points soft.
    pub fn haze(&mut self, body: impl Into<Body>, fine: f64, colour: impl Into<Ink>, alpha: f32) {
        let m = self.soften_px(&self.mask(body), fine);
        self.put(&m, colour, alpha);
    }

    /// A shape with edges so many points soft.
    pub fn soft(&mut self, body: impl Into<Body>, colour: impl Into<Ink>, points: f64, alpha: f32) {
        let m = self.soften(&self.mask(body), points);
        self.put(&m, colour, alpha);
    }

    /// Everything gets lighter or darker.
    pub fn shade(&mut self, by: impl Fn(usize) -> f32) {
        self.im.iter_mut().enumerate().for_each(|(i, colour)| { let by = by(i); colour.iter_mut().for_each(|v| *v *= by); });
    }

    /// Put right and down by so many fine points; what goes out on one side comes in on the other.
    fn rolled(&self, m: &[f32], right: isize, down: isize) -> Vec<f32> {
        let [w, h] = self.size().map(|side| side as isize);
        (0..m.len() as isize).map(|i| m[((i / w - down).rem_euclid(h) * w + (i % w - right).rem_euclid(w)) as usize]).collect()
    }

    /// The shape stands out: its left upper edge is lit, its right lower one dark. `size`: how round, in points.
    pub fn light(&mut self, m: &[f32], size: f64, amount: f32) {
        let s = self.s as f64;
        let b = blur(m, self.size(), size * s * 0.5);
        let [w, h] = self.size();
        for i in 0..m.len() {
            let (x, y) = (i % w, i / w);
            let change = |from: usize, to: usize| if to - from == 0 { 0.0 } else { b[to] - b[from] };
            let half = |at: usize, most: usize| if at == 0 || at == most - 1 { 1.0 } else { 0.5 };
            let across = change(y * w + x.saturating_sub(1), y * w + (x + 1).min(w - 1)) * half(x, w);
            let along = change(y.saturating_sub(1) * w + x, (y + 1).min(h - 1) * w + x) * half(y, h);
            let l = ((across * 0.6 + along * 0.8) * (size * s * 1.6) as f32).clamp(-1.0, 1.0);
            let glow = if self.has_glow { l.max(0.0) * m[i] * amount * 22.0 } else { 0.0 };
            self.im[i].iter_mut().for_each(|v| *v = *v * (1.0 + amount * l * m[i]) + glow);
        }
    }

    /// What `m` throws on that which lies under it. To be called before it is put.
    pub fn shadow(&mut self, m: &[f32], [dx, dy, size]: [f64; 3], amount: f32) {
        let s = self.s as f64;
        let mut thrown = self.rolled(m, (dx * s).round_ties_even() as isize, (dy * s).round_ties_even() as isize);
        let wide = self.size()[0];
        let gone = (dy * s).max(0.0) as usize;
        for y in 0..gone {
            thrown.copy_within(gone * wide..(gone + 1) * wide, y * wide);
        }
        let b = blur(&thrown, self.size(), size * s * 0.5);
        self.shade(|i| 1.0 - amount * b[i]);
    }

    /// Lays a piece on.
    pub fn on(&mut self, body: impl Into<Body>, colour: impl Into<Ink>, lay: Lay) {
        let body = body.into();
        let colour = self.ink(colour.into());
        let m = self.mask(body.clone());
        if let Some(edge) = lay.edge {
            // The dark line around, as the old pictures have it, drawn with a brush of uneven pressure.
            let around = self.mask(body.iter().map(|shape| shape.outlined(lay.rim)).collect::<Body>());
            let press = self.noise(2.2, 2.2, 77, 2);
            let around: Vec<f32> = self.soften_px(&around, 1.2).iter().zip(press.iter()).map(|(a, k)| (a * (1.0 + 0.25 * k)).clamp(0.0, 1.0)).collect();
            self.put(&around, edge, 0.8);
        }
        if lay.shadow != 0.0 {
            self.shadow(&m, lay.sh, lay.shadow);
        }
        let cloth = self.cloth(lay.mat, 5);
        for ((to, m), cloth) in self.im.iter_mut().zip(&m).zip(cloth.iter()) {
            for (to, colour) in to.iter_mut().zip(colour) {
                *to += (colour * cloth - *to) * m;
            }
        }
        self.light(&m, lay.size, lay.amount);
        self.raise(&m, lay.up, 0.25);
    }

    /// The shape stands out so far, its edges so many points round.
    pub fn raise(&mut self, m: &[f32], up: f32, points: f64) {
        let b = self.soften(m, points);
        self.out.iter_mut().zip(b).for_each(|(out, b)| *out += up * b);
    }

    pub fn groove(&mut self, body: impl Into<Body>, depth: f32, size: f64) {
        let m = self.mask(body);
        let s = self.s as f64;
        let low = self.rolled(&m, ((size * s * 0.4) as isize).max(1), ((size * s * 0.6) as isize).max(1));
        self.shade(|i| (1.0 - depth * m[i]) * (1.0 + depth * 0.45 * low[i] * (1.0 - m[i])));
    }

    /// Stitches so wide, in a colour that lets through.
    pub fn stitches(&mut self, d: &str, colour: impl Into<Ink>, every: f64, long: f64, width: f64, alpha: f32) {
        let m = self.mask(shapes::stitched(d, width, long, every - long));
        self.shadow(&m, [0.1, 0.12, 0.12], 0.35);
        self.put(&m, colour, alpha);
    }

    pub fn seam_as(&mut self, d: &str, colour: impl Into<Ink>, width: f64, alpha: f32) {
        self.stitches(d, colour, 0.62, 0.62 * 0.58, width, alpha);
    }

    pub fn seam_in(&mut self, d: &str, colour: impl Into<Ink>) {
        self.seam_as(d, colour, 0.12, 0.5);
    }

    /// A seam a little lighter than what is there.
    pub fn seam(&mut self, d: &str) {
        self.seam_wide(d, 0.12);
    }

    pub fn seam_wide(&mut self, d: &str, width: f64) {
        let sum = self.im.iter().fold([0.0f64; 3], |sum, c| std::array::from_fn(|i| sum[i] + f64::from(c[i])));
        let colour = sum.map(|v| (v / self.im.len() as f64) as f32);
        self.seam_as(d, more(colour, 1.45, 22.0), width, 0.5);
    }

    pub fn crease(&mut self, lines: &[&str], deep: f32, width: f64) {
        for d in lines {
            let m = self.soften_px(&self.mask(line(d, width)), 3.0);
            let lit = self.rolled(&m, self.px(-2.0), self.px(-5.0));
            self.shade(|i| (1.0 - deep * m[i]) * (1.0 + deep * 0.8 * lit[i]));
        }
    }

    /// Up by so many fine points.
    pub fn raised(&self, m: &[f32], by: usize) -> Vec<f32> {
        self.rolled(m, 0, -(by as isize))
    }

    pub fn button(&mut self, x: f64, y: f64, r: f64, colour: impl Into<Ink>, has_holes: bool) {
        let colour = self.ink(colour.into());
        self.on(dot(x, y, r), colour, Lay { mat: Mat::Plain, size: 0.7, amount: 0.7, up: 3.0, ..LAY });
        self.groove(ring(x, y, r * 0.68, r * 0.68, 0.16), 0.35, 0.15);
        if has_holes {
            for (dx, dy) in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
                self.lay(dot(x + dx * r * 0.9, y + dy * r * 0.9, 0.13 * r + 0.03), by(colour, 0.18), 0.8);
            }
        }
        self.lay(shapes::oval(x - r * 0.35, y - r * 0.45, r * 0.22, r * 0.14), more(colour, 1.2, 90.0), 0.5);
    }

    /// A polished button with a small star pressed in.
    pub fn metal(&mut self, x: f64, y: f64, r: f64, colour: impl Into<Ink>) {
        self.on(dot(x, y, r), colour, Lay { mat: Mat::Plain, size: 0.9, amount: 0.8, up: 3.4, ..LAY });
        self.groove(ring(x, y, r * 0.74, r * 0.74, 0.14), 0.35, 0.12);
        self.groove(line(&format!("M{} {y} H{} M{x} {} V{}", x - r * 0.32, x + r * 0.32, y - r * 0.32, y + r * 0.32), 0.16), 0.3, 0.1);
        self.lay(shapes::oval(x - r * 0.33, y - r * 0.4, r * 0.26, r * 0.17), "ff fb e0", 0.85);
    }

    /// `t`: how wide its frame is.
    pub fn buckle(&mut self, [x, y, w, h]: [f64; 4], colour: impl Into<Ink>, t: f64, has_tongue: bool) {
        let colour = self.ink(colour.into());
        let m = self.mask(vec![rect(x, y, w, h, 0.55), rect(x + t, y + t, w - 2.0 * t, h - 2.0 * t, 0.2).hole()]);
        self.shadow(&m, [0.3, 0.4, 0.4], 0.5);
        self.put(&m, colour, 1.0);
        self.light(&m, 0.5, 0.55);
        self.raise(&m, 3.4, 0.25);
        self.lay(rect(x + 0.3, y + 0.12, w - 0.6, 0.42, 0.2), more(colour, 1.12, 40.0), 0.85);
        self.lay(rect(x + 0.3, y + h - 0.5, w - 0.6, 0.35, 0.2), by(colour, 0.78), 0.7);
        if has_tongue {
            self.on(rect(x + w / 2.0 - 0.2, y + t * 0.5, 0.4, h - t * 0.9, 0.2), by(colour, 0.95), Lay { mat: Mat::Plain, size: 0.25, amount: 0.6, up: 0.8, ..LAY });
        }
    }

    /// The original's points, softened and enlarged.
    pub fn old(&self, width: f64) -> Vec<Rgb> {
        let old: Vec<Rgb> = self.o.points.iter().map(|&[r, g, b, _]| [r, g, b].map(f32::from)).collect();
        smooth(&blur_low(&old, self.o.size, width), self.o.size, self.s).into_iter().map(|c| c.map(|v| v.clamp(0.0, 255.0))).collect()
    }

    pub fn old_low(&self, width: f64) -> Vec<Rgb> {
        let old: Vec<Rgb> = self.o.points.iter().map(|&[r, g, b, _]| [r, g, b].map(f32::from)).collect();
        blur_low(&old, self.o.size, width)
    }

    /// Colours where nothing is, from what is beside.
    fn filled(&self) -> Vec<Rgb> {
        let [w, h] = self.o.size;
        let mut out: Vec<Rgb> = self.o.points.iter().map(|&[r, g, b, _]| [r, g, b].map(f32::from)).collect();
        let mut there: Vec<bool> = self.o.points.iter().map(|p| p[3] > 0).collect();
        for _ in 0..64 {
            let new: Vec<(usize, Rgb)> = (0..w * h).filter(|&i| !there[i]).filter_map(|i| {
                let (x, y) = (i % w, i / w);
                let beside = [y * w + (x + w - 1) % w, y * w + (x + 1) % w, (y + h - 1) % h * w + x, (y + 1) % h * w + x];
                let (sum, n) = beside.into_iter().filter(|&j| there[j]).fold(([0.0; 3], 0.0), |(sum, n): (Rgb, f32), j| (sum.plus(out[j]), n + 1.0));
                (n > 0.0).then(|| (i, sum.times(1.0 / n)))
            }).collect();
            if new.is_empty() {
                break;
            }
            new.into_iter().for_each(|(i, colour)| (out[i], there[i]) = (colour, true));
        }
        out
    }

    /// Brings the mean colour of every area back to that of the original: what differs after both are made soft is added, softly.
    fn keep_colour(&mut self, finish: &Finish, limit: f32) {
        let (size, s) = (self.o.size, self.s);
        let there: Vec<f32> = self.o.points.iter().map(|p| f32::from(u8::from(p[3] > 0))).collect();
        let low = self.filled();
        let off: Vec<Rgb> = low.iter().zip(down(&self.im, size, s)).zip(&there).map(|((low, im), &a)| low.plus(im.times(-1.0)).times(a)).collect();
        let many = blur_low(&there, size, finish.width);
        let off: Vec<Rgb> = blur_low(&off, size, finish.width).iter().zip(many).map(|(off, many)| off.map(|v| (v / many.max(1e-3)).clamp(-limit, limit) * finish.strength)).collect();
        for (to, off) in self.im.iter_mut().zip(smooth(&off, size, s)) {
            *to = to.plus(off).map(|v| v.clamp(0.0, 255.0));
        }
        // And the picture as a whole, which soft areas at its rim leave open.
        let many = there.iter().sum::<f32>().max(1.0);
        for _ in 0..3 {
            let sum = low.iter().zip(down(&self.im, size, s)).zip(&there).fold([0.0; 3], |sum: Rgb, ((low, im), &a)| sum.plus(low.plus(im.times(-1.0)).times(a)));
            let off = sum.map(|v| (v / many).clamp(-limit, limit));
            self.im.iter_mut().for_each(|to| *to = to.plus(off).map(|v| v.clamp(0.0, 255.0)));
        }
    }

    pub fn done(self, finish: Finish) -> Drawn {
        let wide = self.size()[0];
        let solid = (0..self.im.len()).map(|i| f32::from(self.o.points[i / wide / self.s * self.o.size[0] + i % wide / self.s][3]) / 255.0).collect();
        self.done_as(solid, finish, 26.0)
    }

    /// `solid`: how much of every fine point is there.
    pub fn done_as(mut self, solid: Vec<f32>, finish: Finish, limit: f32) -> Drawn {
        let [wide, high] = self.size();
        if let Some(level) = finish.level {
            self.flatten(level);
        }
        if finish.is_raw {
            self.im.iter_mut().for_each(|c| *c = c.map(|v| v.clamp(0.0, 255.0)));
        } else {
            self.keep_colour(&finish, limit);
        }
        let points = self.im.iter().zip(&solid).map(|(&[r, g, b], a)| {
            let a = (a.clamp(0.0, 1.0) * 255.0).round_ties_even() as u8;
            if a == 0 { [0; 4] } else { let [r, g, b] = [r, g, b].map(|v| v.round_ties_even() as u8); [r, g, b, a] }
        }).collect();
        Drawn { picture: Picture { size: [wide, high], points }, height: Some(Height { wide, high, fine: self.s, out: self.out }) }
    }

    /// From this row on nothing stands out.
    pub fn flatten(&mut self, level: f32) {
        let (wide, s) = (self.size()[0], self.s as f32);
        self.out.iter_mut().enumerate().for_each(|(i, out)| *out *= ((level - ((i / wide) as f32 + 0.5) / s) / 1.6).clamp(0.0, 1.0));
    }

    pub fn has_only_one_colour(o: &Picture) -> bool {
        o.points.iter().all(|point| point == &o.points[0])
    }

    /// One colour: pulled over whole arms and heads, a pattern would become streaks. A breath of grain only.
    pub fn plain(o: &'a Picture, n: usize, s: usize) -> Drawn {
        let mut c = Canvas::new(o, n, s, (0, 0), Mat::Plain);
        let grain = c.noise(0.35, 0.35, n as u64, 2);
        c.shade(|i| 1.0 + 0.012 * grain[i]);
        c.done(FINISH)
    }
}

/// Several shapes as one.
pub fn all(shapes: impl IntoIterator<Item = Shape>) -> Body {
    shapes.into_iter().collect()
}
