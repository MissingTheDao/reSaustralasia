//! What all tiles share: soft noise, strokes and broken rock that close over the edges. Near an edge they are the same for every tile, in the
//! middle there are several kinds of each, so that nothing is seen to repeat.

use crate::chance::{Chance, nth, seed_of};
use crate::strokes::Kind;
use crate::{M, N, PD};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

/// A stroke in points of the original, with a tone in place of a colour.
#[derive(Debug, Clone, Copy)]
pub struct Mark {
    pub at: [f32; 2],
    pub length: f32,
    pub width: f32,
    pub angle: f32,
    pub bend: f32,
    pub tone: f32,
    pub solid: f32,
    pub kind: Kind,
    pub light: f32,
    pub seed: i32,
    key: f64,
    root: [f64; 2],
}

/// Blades that stand out from one root to all sides, the long ones in the middle; they bow over.
#[derive(Debug, Clone, Copy)]
pub struct Tufts {
    pub count: usize,
    pub blades: (i32, i32),
    pub length: (f64, f64),
    pub width: (f64, f64),
    pub spread: f64,
    pub lean: f64,
    pub solid: f32,
    pub jitter: f64,
    pub light: f32,
}

/// Single strokes, strewn.
#[derive(Debug, Clone, Copy)]
pub struct Bits {
    pub count: usize,
    pub length: (f64, f64),
    pub width: (f64, f64),
    pub spread: f64,
    pub solid: f32,
    pub kind: Kind,
    pub light: f32,
    pub jitter: f64,
    pub flat: bool,
    pub bend: f64,
}

#[derive(Debug, Clone, Copy)]
pub enum Make {
    Tufts(Tufts),
    Bits(Bits),
}

/// Broken rock: for every fine point the middle of its block, how light the block is, how near the next one is, how deep the joint.
pub struct Blocks {
    pub middle: Vec<[f32; 2]>,
    pub light: Vec<f32>,
    pub gap: Vec<f32>,
    pub deep: Vec<f32>,
}

type Kept<T> = RwLock<HashMap<(&'static str, usize), Arc<OnceLock<Arc<T>>>>>;

pub struct Fields {
    s: usize,
    soft: Kept<Vec<f32>>,
    marks: Kept<Vec<Mark>>,
    blocks: Kept<Blocks>,
}

/// Made by whoever needs it first; the others wait for that one only.
fn kept<T>(all: &Kept<T>, name: &'static str, v: usize, make: impl FnOnce() -> T) -> Arc<T> {
    let found = all.read().unwrap().get(&(name, v)).cloned();
    let place = found.unwrap_or_else(|| all.write().unwrap().entry((name, v)).or_default().clone());
    place.get_or_init(|| Arc::new(make())).clone()
}

/// Which way the grass lies: slowly turning, the same on both sides of an edge.
fn comb(x: f64, y: f64) -> f64 {
    let p = std::f64::consts::TAU / N as f64;
    1.1 * (p * x + 0.7).sin() + (p * y + 2.1).sin() + 0.8 * (p * (x + y) + 4.0).sin() + 0.9
}

impl Make {
    fn marks(&self, r: &mut Chance) -> Vec<Mark> {
        let n = N as f64;
        let mut out = Vec::new();
        match *self {
            Make::Tufts(t) => for _ in 0..t.count {
                let (x, y) = (r.within((0.0, n)), r.within((0.0, n)));
                let lies = comb(x, y) + r.bell(0.55);
                let big = r.within((0.72, 1.25));
                let tone = 1.0 + r.bell(t.jitter * 0.6);
                let key = r.unit();
                let blades = r.whole(t.blades);
                for j in 0..blades {
                    let from_middle = f64::from(j) / f64::from(blades) - 0.5;
                    let a = lies + from_middle * t.spread + r.bell(0.16);
                    let l = r.within(t.length) * big * (1.0 - 0.35 * from_middle.abs() * 2.0);
                    let (off_x, off_y) = (r.bell(0.22), r.bell(0.22));
                    out.push(Mark {
                        at: [(x + a.cos() * l * 0.46 + off_x) as f32, (y + a.sin() * l * 0.46 + off_y) as f32],
                        length: l as f32,
                        width: r.within(t.width) as f32,
                        angle: a as f32,
                        bend: (r.bell(t.lean) * l) as f32,
                        tone: (tone * (1.0 + r.bell(t.jitter))) as f32,
                        solid: t.solid,
                        kind: Kind::Blade,
                        light: t.light,
                        seed: r.whole((0, 9999)),
                        key: key + 0.0006 * f64::from(j),
                        root: [x, y],
                    });
                }
            },
            Make::Bits(b) => for _ in 0..b.count {
                let (x, y) = (r.within((0.0, n)), r.within((0.0, n)));
                let (length, width) = (r.within(b.length) as f32, r.within(b.width) as f32);
                let angle = if b.flat { 0.0 } else { r.within((0.0, std::f64::consts::TAU)) } + r.bell(b.spread);
                out.push(Mark {
                    at: [x as f32, y as f32],
                    length,
                    width,
                    angle: angle as f32,
                    bend: (r.bell(1.0) * b.bend) as f32,
                    tone: (1.0 + r.bell(b.jitter)) as f32,
                    solid: b.solid,
                    kind: b.kind,
                    light: b.light,
                    seed: r.whole((0, 9999)),
                    key: r.unit(),
                    root: [x, y],
                });
            },
        }
        out
    }
}

/// From one value to the next without a corner.
fn eased(f: f64) -> f64 {
    f * f * f * (f * (f * 6.0 - 15.0) + 10.0)
}

impl Fields {
    pub fn new(s: usize) -> Fields {
        Fields { s, soft: Kept::default(), marks: Kept::default(), blocks: Kept::default() }
    }

    /// Soft noise about 0, mostly within -1 to 1, in cells of `size` points.
    fn noise(&self, size: [f64; 2], seed: u64, octaves: u64) -> Vec<f32> {
        let side = N * self.s;
        let mut out = vec![0f64; side * side];
        let mut gain = 1.0;
        for octave in 0..octaves {
            let n = size.map(|size| ((N as f64 / (size / f64::powi(2.0, octave as i32)) + 0.5) as usize).max(1));
            let value = |x: usize, y: usize| nth(seed * 16 + octave, (y * n[0] + x + 1) as u64) * 2.0 - 1.0;
            let values: Vec<f64> = (0..n[0] * n[1]).map(|i| value(i % n[0], i / n[0])).collect();
            let steps = n.map(|n| (0..side).map(|i| {
                let at = (i as f64 + 0.5) / side as f64 * n as f64;
                let first = at as usize;
                (first % n, (first + 1) % n, eased(at - first as f64))
            }).collect::<Vec<_>>());
            for (y, &(y0, y1, down)) in steps[1].iter().enumerate() {
                let (upper, lower) = (&values[y0 * n[0]..][..n[0]], &values[y1 * n[0]..][..n[0]]);
                for (out, &(x0, x1, right)) in out[y * side..][..side].iter_mut().zip(&steps[0]) {
                    let a = upper[x0] * (1.0 - right) + upper[x1] * right;
                    let b = lower[x0] * (1.0 - right) + lower[x1] * right;
                    *out += gain * (a * (1.0 - down) + b * down);
                }
            }
            gain *= 0.5;
        }
        out.into_iter().map(|v| v as f32).collect()
    }

    /// From one tile to all that is drawn: it goes on around it.
    fn around<T: Copy>(&self, a: &[T]) -> Vec<T> {
        let (side, c) = (N * self.s, M * self.s);
        let from = |i: usize| (i + side - PD * self.s) % side;
        (0..c * c).map(|i| a[from(i / c) * side + from(i % c)]).collect()
    }

    /// Noise whose middle is the `v`-th of several.
    pub fn soft(&self, name: &'static str, size: [f64; 2], v: usize, octaves: u64) -> Arc<Vec<f32>> {
        kept(&self.soft, name, v, || {
            let seed = seed_of(name);
            let (common, own) = (self.noise(size, seed, octaves), self.noise(size, seed + 1000 * (v as u64 + 1), octaves));
            let side = N * self.s;
            let edge = |i: usize| {
                let at = (i as f32 + 0.5) / self.s as f32;
                at.min(N as f32 - at)
            };
            let both: Vec<f32> = common.iter().zip(own).enumerate().map(|(i, (a, b))| {
                let w = ((edge(i % side).min(edge(i / side)) - 2.5) / 5.0).clamp(0.0, 1.0);
                let w = w * w * (3.0 - 2.0 * w);
                (a * (1.0 - w) + b * w) / ((1.0 - w).powi(2) + w * w).sqrt()
            }).collect();
            self.around(&both)
        })
    }

    /// Strokes: those rooted nearer than `reach` to an edge are the same for all tiles. Below 0: none there, for what one would know again.
    pub fn marks(&self, name: &'static str, make: Make, v: usize, reach: f64) -> Arc<Vec<Mark>> {
        kept(&self.marks, name, v, || {
            let (seed, n) = (seed_of(name), N as f64);
            let edge = |mark: &Mark| mark.root.into_iter().map(|at| at.min(n - at)).fold(n, f64::min);
            let mut all = if reach > 0.0 { make.marks(&mut Chance::new(seed)) } else { Vec::new() };
            all.retain(|mark| edge(mark) < reach);
            all.extend(make.marks(&mut Chance::new(seed + 77 * (v as u64 + 1))).into_iter().filter(|mark| edge(mark) >= reach.abs()));
            let seen = -3.0..M as f32 + 3.0;
            let mut out = Vec::new();
            for dx in [-1.0, 0.0, 1.0] {
                for dy in [-1.0, 0.0, 1.0] {
                    out.extend(all.iter().map(|mark| {
                        let at = [mark.at[0] + dx * N as f32 + PD as f32, mark.at[1] + dy * N as f32 + PD as f32];
                        Mark { at, ..*mark }
                    }).filter(|mark| mark.at.iter().all(|at| seen.contains(at))));
                }
            }
            out.sort_by(|a, b| a.key.total_cmp(&b.key));
            out
        })
    }

    pub fn blocks(&self, name: &'static str, seed: u64, size: f64, tall: f64, warp: f32) -> Arc<Blocks> {
        kept(&self.blocks, name, 0, || {
            let n = N as f32;
            let (across, down) = (((f64::from(n) / size + 0.5) as usize).max(2), ((f64::from(n) / size / tall + 0.5) as usize).max(2));
            let mut r = Chance::new(seed);
            let mut middles = Vec::new();
            for y in 0..down {
                for x in 0..across {
                    let px = (x as f64 + 0.5 + r.within((-0.42, 0.42)) + 0.5 * (y % 2) as f64) * N as f64 / across as f64;
                    let py = (y as f64 + 0.5 + r.within((-0.42, 0.42))) * N as f64 / down as f64;
                    middles.push([px.rem_euclid(N as f64) as f32, py.rem_euclid(N as f64) as f32]);
                }
            }
            let own: Vec<[f32; 4]> = middles.iter().map(|_| {
                let (lean_x, lean_y, light) = (r.bell(1.0), r.bell(1.0), r.bell(0.07));
                let u = r.unit();
                [lean_x as f32, lean_y as f32, light as f32, if u < 0.4 { 0.25 } else if u < 0.75 { 0.55 } else { 0.9 }]
            }).collect();
            let (bent_x, bent_y) = (self.noise([3.0; 2], seed + 1, 4), self.noise([3.0; 2], seed + 2, 4));
            let wrap = |a: f32| (a + n * 1.5).rem_euclid(n) - n / 2.0;
            let side = N * self.s;
            let (mut middle, mut light, mut gap, mut deep) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for i in 0..side * side {
                let [x, y] = [i % side, i / side].map(|at| (at as f32 + 0.5) / self.s as f32);
                let (bx, by) = (x + warp * bent_x[i], y + warp * bent_y[i]);
                let (mut one, mut two, mut who) = (1e9f32, 1e9f32, 0);
                for (k, &[px, py]) in middles.iter().enumerate() {
                    let (dx, dy) = (wrap(bx - px), wrap(by - py) / tall as f32);
                    let d = (dx * dx + dy * dy).sqrt() + 0.35 * (dx + 0.6 * dy).abs();
                    if d < one {
                        (two, one, who) = (one, d, k);
                    } else {
                        two = two.min(d);
                    }
                }
                let (u, w) = (wrap(x - middles[who][0]), wrap(y - middles[who][1]));
                let [lean_x, lean_y, own_light, own_deep] = own[who];
                middle.push([x - u, y - w]);
                light.push((1.0 + (lean_x * u + lean_y * w) / size as f32 * 0.17 + own_light).clamp(0.6, 1.4));
                gap.push(two - one);
                deep.push(own_deep);
            }
            let c = M * self.s;
            let tile = |i: usize| ((i as i32 - (PD * self.s) as i32).div_euclid(side as i32) * N as i32 + PD as i32) as f32;
            let middle = self.around(&middle).into_iter().enumerate().map(|(i, [x, y])| [x + tile(i % c), y + tile(i / c)]).collect();
            Blocks { middle, light: self.around(&light), gap: self.around(&gap), deep: self.around(&deep) }
        })
    }
}
