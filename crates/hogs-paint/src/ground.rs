//! What the ground is made of, and how each stuff is drawn.

use crate::fields::{Bits, Make, Mark, Tufts};
use crate::small::{Part, blur, change, clamped, fill, mean, means, soft_low, unrest};
use crate::strokes::{Kind, Stroke, draw};
use crate::{Colour, M, N, PD, Painter, RIM};

/// A tile as it lies, with what lies around it: `M` x `M` points, and which of them are there.
#[derive(Debug, Clone, Copy)]
pub struct Around<'a> {
    /// The colours as the mission dyes them.
    pub dyed: &'a [[u8; 3]],
    /// The colours of the file: they tell what a point is.
    pub plain: &'a [[u8; 3]],
    pub there: &'a [bool],
    /// The tile is of a kind on which nothing grows.
    pub is_bare: bool,
}

/// What a map has of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// Quilts and toys.
    pub is_toy: bool,
    /// Grey stone is carved and not broken.
    pub is_graveyard: bool,
    /// Drawn with a free hand: no stones laid square.
    pub is_wild: bool,
    /// How high the wind has made the sand.
    pub desert: f32,
}

impl Style {
    pub fn of(map: &str) -> Style {
        Style {
            is_toy: map.starts_with("play"),
            is_graveyard: matches!(map, "dval" | "dval2" | "creepy2"),
            is_wild: matches!(map, "dbowl" | "hell2" | "hell3" | "lunar1" | "bute" | "cmass" | "dval" | "dval2" | "creepy2"),
            desert: match map {
                "estu" => 0.45,
                "twin" => 0.3,
                _ => 1.0,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stuff {
    Grass,
    Snow,
    Water,
    Rock,
    Built,
    Earth,
    Slime,
    Plank,
    Mud,
    Cloth,
}
use Stuff::*;

const ALL: [Stuff; 10] = [Grass, Snow, Water, Rock, Built, Earth, Slime, Plank, Mud, Cloth];

const fn bits(count: usize, length: (f64, f64), width: (f64, f64), spread: f64, solid: f32, kind: Kind, light: f32, jitter: f64) -> Bits {
    Bits { count, length, width, spread, solid, kind, light, jitter, flat: false, bend: 0.0 }
}

const PEBBLES: [(&str, Bits, f32); 2] = [
    ("pebs", bits(22, (0.5, 1.5), (0.4, 1.1), 0.3, 0.95, Kind::Stone, 0.5, 0.13), 0.75),
    ("peb", bits(95, (0.18, 0.5), (0.16, 0.4), 0.3, 0.9, Kind::Stone, 0.5, 0.18), 0.6),
];
const MUD_PEBBLES: Bits = bits(26, (0.25, 0.9), (0.22, 0.7), 0.3, 0.9, Kind::Stone, 0.45, 0.16);
const WAVES: Bits = Bits { flat: true, bend: 0.3 / 8.0, ..bits(260, (2.0, 6.0), (0.3, 0.9), 0.15, 0.35, Kind::Brush, 0.15, 0.09) };
const UNDERGROWTH: Bits = Bits { bend: 0.15 / 8.0, ..bits(2300, (1.1, 2.3), (0.38, 0.62), 0.3, 0.8, Kind::Blade, 0.28, 0.10) };
const SHORT: Tufts = Tufts { count: 400, blades: (5, 9), length: (1.5, 2.7), width: (0.27, 0.44), spread: 1.7, lean: 0.055, solid: 0.92, jitter: 0.085, light: 0.42 };
const LONG: Tufts = Tufts { count: 100, blades: (7, 12), length: (2.3, 3.9), width: (0.26, 0.40), spread: 2.0, lean: 0.075, solid: 0.96, jitter: 0.075, light: 0.48 };
const DRY: Bits = Bits { bend: 0.5 / 8.0, ..bits(20, (1.8, 3.4), (0.22, 0.34), 0.3, 0.8, Kind::Blade, 0.3, 0.06) };

/// How lines are drawn clean.
#[derive(Debug, Clone, Copy)]
struct Clean {
    /// How far along a line is looked, in points, and in how many steps.
    reach: f32,
    steps: usize,
    rounds: usize,
    harder: f32,
    /// What is made harder is what differs from a picture as soft as this.
    than: f32,
}

const CLEAN: Clean = Clean { reach: 1.14, steps: 3, rounds: 2, harder: 1.5, than: 0.55 };

/// Each point of one picture with that of another.
fn with<A: Copy, B: Copy, O>(a: &[A], b: &[B], f: impl Fn(A, B) -> O) -> Vec<O> {
    a.iter().zip(b).map(|(&a, &b)| f(a, b)).collect()
}

fn scaled(a: Vec<Colour>, by: impl Fn(usize) -> f32) -> Vec<Colour> {
    a.into_iter().enumerate().map(|(i, c)| c.times(by(i))).collect()
}

fn towards(a: Colour, b: Colour, part: f32) -> Colour {
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * part)
}

fn kinds(c: &[Colour], is_bare: bool) -> Vec<Stuff> {
    let sd = if is_bare { unrest(&means(c), 1.6) } else { Vec::new() };
    c.iter().enumerate().map(|(i, &[r, g, b, _])| {
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let mut kind = Earth;
        if most - least < 36.0 {
            kind = Rock;
        }
        if g > r + 12.0 && b < 0.5 * g {
            kind = Grass;
        }
        if g > 120.0 && g > 2.1 * r && g > 2.0 * b {
            kind = Slime;
        }
        if b > r * 1.18 && b > 50.0 {
            kind = Water;
        }
        if least > 118.0 && b > r - 14.0 {
            kind = Snow;
        }
        if kind == Earth && b > 0.55 * r && most > 135.0 || kind == Rock && g > r + 2.0 && g > b + 9.0 {
            kind = Built;
        }
        if kind == Earth && g > 0.83 * r && b < 0.62 * r && most < 128.0 {
            kind = Mud;
        }
        // Grass beside stone stays grass.
        let is_growing = kind == Grass && b < 0.3 * g && g > r + 16.0;
        if is_bare && !matches!(kind, Snow | Water | Rock | Slime) && !(kind == Mud && sd[i] < 7.0) && !is_growing {
            kind = Built;
        }
        kind
    }).collect()
}

/// The dots of sixteen colours are mixed: each point goes to the mean of those beside it that are like it.
fn calm(c: &[Colour], far: f32) -> Vec<Colour> {
    let part = 1.0 / (far * 3.0);
    (0..M * M).map(|i| {
        let (x, y) = (i % M, i / M);
        let (mut sum, mut all) = ([0.0; 4], 0.0);
        for yy in [y.saturating_sub(1), y, (y + 1).min(M - 1)] {
            for xx in [x.saturating_sub(1), x, (x + 1).min(M - 1)] {
                let other = c[yy * M + xx];
                let differs: f32 = (0..3).map(|k| (other[k] - c[i][k]).abs()).sum();
                let w = (1.0 - differs * part).clamp(0.0, 1.0);
                sum = sum.plus(other.times(w));
                all += w;
            }
        }
        sum.times(1.0 / all)
    }).collect()
}

/// How much more the brightness changes downwards than across: above 1 streaks lie, below 1 they stand.
fn streaks(c: &[Colour]) -> Vec<f32> {
    let l = soft_low(&means(c), 0.5);
    let held = |i: usize| ((i / M).min(M - 2) * M) + (i % M).min(M - 2);
    let changes = |beside: usize| soft_low(&(0..M * M).map(|i| (l[held(i) + beside] - l[held(i)]).abs()).collect::<Vec<_>>(), 3.5);
    with(&changes(M), &changes(1), |down, across| (down + 0.4) / (across + 0.4))
}

/// Where the original draws stones and steps and not only dots.
struct Shown {
    /// How much of a drawing it is.
    drawn: Vec<f32>,
    /// How much of it is laid stones.
    stones: Vec<f32>,
    /// The picture with its points joined along its lines.
    joined: Vec<Colour>,
}

/// Edges that go on from point to point more often than by chance are stones, and so are blocks that differ much; where all lines go one way
/// there are steps.
fn drawing(c: &[Colour]) -> Shown {
    const WAYS: [(isize, isize); 4] = [(0, 1), (1, 0), (1, 1), (1, -1)];
    let held = |i: usize, (down, right): (isize, isize), by: isize| {
        let at = |at: usize, by: isize| (at as isize + by).clamp(0, M as isize - 1) as usize;
        at(i / M, by * down) * M + at(i % M, by * right)
    };
    let l = means(c);
    let varies = WAYS.map(|way| soft_low(&(0..M * M).map(|i| {
        let along: [f32; 5] = std::array::from_fn(|k| l[held(i, way, k as isize - 2)]);
        let mean = along.iter().sum::<f32>() / 5.0;
        along.iter().map(|l| (l - mean) * (l - mean)).sum::<f32>() / 5.0
    }).collect::<Vec<_>>(), 2.2));
    let best: Vec<usize> = (0..M * M).map(|i| (1..4).fold(0, |best, way| if varies[way][i] < varies[best][i] { way } else { best })).collect();
    let far = |a: Colour, b: Colour| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f32>();
    let across: Vec<f32> = (0..M * M).map(|i| if i % M + 1 < M { far(c[i + 1], c[i]) } else { 0.0 }).collect();
    let down: Vec<f32> = (0..M * M).map(|i| if i / M + 1 < M { far(c[i + M], c[i]) } else { 0.0 }).collect();
    let near = |a: &[f32]| soft_low(a, 2.5);
    let edges = |a: &[f32]| a.iter().map(|&a| f32::from(a > 14.0)).collect::<Vec<_>>();
    let (right_edges, lower_edges) = (edges(&across), edges(&down));
    let on_down: Vec<f32> = (0..M * M).map(|i| if i >= M { right_edges[i] * right_edges[i - M] } else { 0.0 }).collect();
    let on_across: Vec<f32> = (0..M * M).map(|i| if i % M > 0 { lower_edges[i] * lower_edges[i - 1] } else { 0.0 }).collect();
    let (r, d, rr, dd, steps) = (near(&right_edges), near(&lower_edges), near(&on_down), near(&on_across), with(&near(&across), &near(&down), |a, b| a + b));
    let more = |both: f32, one: f32| (both - one * one) / (one * (1.0 - one) + 0.06);
    let stones: Vec<f32> = (0..M * M).map(|i| {
        let goes_on = more(rr[i], r[i]).max(more(dd[i], d[i]));
        let step = steps[i] / (r[i] + d[i] + 0.05);
        ((goes_on - 0.24) / 0.12).clamp(0.0, 1.0).max(((step - 50.0) / 10.0).clamp(0.0, 1.0))
    }).collect();
    let one_way: Vec<f32> = (0..M * M).map(|i| {
        let mean = varies.iter().map(|varies| varies[i]).sum::<f32>() / 4.0;
        ((0.62 - varies[best[i]][i] / (mean + 4.0)) / 0.22).clamp(0.0, 1.0)
    }).collect();
    let mut joined = c.to_vec();
    for _ in 0..2 {
        joined = (0..M * M).map(|i| (-3..=3).fold([0.0; 4], |sum: Colour, by| sum.plus(joined[held(i, WAYS[best[i]], by)])).times(1.0 / 7.0)).collect();
    }
    let joined = (0..M * M).map(|i| towards(c[i], joined[i], one_way[i] * (1.0 - stones[i]))).collect();
    Shown { drawn: with(&stones, &one_way, f32::max), stones: soft_low(&stones, 0.8), joined }
}

fn share(kinds: &[Stuff], of: Stuff) -> Vec<f32> {
    soft_low(&kinds.iter().map(|&kind| f32::from(kind == of)).collect::<Vec<_>>(), 1.6)
}

/// Brown with streaks all one way is boards.
fn find_planks(kinds: &mut [Stuff], c: &[Colour]) {
    let is_ground = |kind: Stuff| matches!(kind, Earth | Built);
    let brown: Vec<f32> = with(kinds, c, |kind, [r, g, b, _]| f32::from(r > 1.28 * g && r > 2.2 * b && r > 95.0 && is_ground(kind)));
    if !brown.contains(&1.0) {
        return;
    }
    for ((kind, brown), streak) in kinds.iter_mut().zip(soft_low(&brown, 1.6)).zip(streaks(c)) {
        if brown > 0.45 && streak.max(1.0 / streak) > 1.55 && is_ground(*kind) {
            *kind = Plank;
        }
    }
}

/// Calm where the ground is even; where the original draws ruts, burns or joints it stays nearly as it is.
fn even(c: &[Colour]) -> Vec<Colour> {
    let (calmer, a_little) = (calm(&calm(c, 19.0), 19.0), calm(c, 12.0));
    unrest(&means(c), 1.6).into_iter().enumerate().map(|(i, sd)| {
        let t = ((sd - 7.5) / 5.0).clamp(0.0, 1.0);
        calmer[i].times(1.0 - t).plus(c[i].times(0.7).plus(a_little[i].times(0.3)).times(t))
    }).collect()
}

/// Threads that go over and under each other, two points wide: how light they are.
fn weave(at: [f32; 2]) -> f32 {
    let [x, y] = at.map(|at| at / 2.0);
    let (i, j) = (x.floor(), y.floor());
    let (a, b) = (x - i - 0.5, y - j - 0.5);
    let (t, s) = if (i + j).rem_euclid(2.0) == 0.0 { (b, a) } else { (a, b) };
    0.72 - 3.2 * t * t - 2.2 * s * s - 0.9 * t
}

/// Seams of the quilt itself, slanting, two that cross in every tile: how near the next one is, and how much of a stitch is there.
fn quilting([x, y]: [f32; 2]) -> (f32, f32) {
    let n = N as f32;
    let [one, two] = [(x + y, x - y), (x - y, x + y)].map(|(across, along)| {
        let near = ((across + n / 2.0).rem_euclid(n) - n / 2.0).abs() / std::f32::consts::SQRT_2;
        let is_stitch = (along / 2.0).floor().rem_euclid(2.0) == 0.0;
        (near, if is_stitch { (1.0 - near * 2.2).clamp(0.0, 1.0) } else { 0.0 })
    });
    (one.0.min(two.0), one.1.max(two.1))
}

/// What is drawn of one cell.
struct Drawing<'a> {
    by: &'a Painter,
    /// The number of its middle.
    v: usize,
    picture: Vec<Colour>,
    kinds: Vec<Stuff>,
    /// How much of each stuff is at a fine point; empty where the cell has none of it.
    parts: [Vec<f32>; 10],
    is_one: bool,
}

impl Painter {
    fn sharper(&self, a: &[Colour], by: f32, than: f32) -> Vec<Colour> {
        with(a, &self.soften(a, than), |a, soft| clamped([0, 1, 2, 3].map(|i| a[i] + by * (a[i] - soft[i])), 0.0, 255.0))
    }

    /// Every point takes the mean along the line it lies on, then the edges across are made hard, but never beyond what lies close by.
    fn clean(&self, a: Vec<Colour>, how: Clean) -> Vec<Colour> {
        let (s, c) = (self.s as f32, self.c());
        let near = (0.5 * s) as usize;
        let (mut least, mut most) = (a.clone(), a.clone());
        for y in 0..c {
            for (from, by_x) in [(y.saturating_sub(near), 0), ((y + near).min(c - 1), 0), (y, near as isize), (y, -(near as isize))] {
                for x in 0..c {
                    let other = a[from * c + (x as isize - by_x).clamp(0, c as isize - 1) as usize];
                    let at = y * c + x;
                    least[at] = [0, 1, 2, 3].map(|i| least[at][i].min(other[i]));
                    most[at] = [0, 1, 2, 3].map(|i| most[at][i].max(other[i]));
                }
            }
        }
        let mut a = a;
        for _ in 0..how.rounds {
            let (across, along) = change(&self.soften(&means(&a), 0.34));
            let k = s / 8.0;
            let squares: Vec<Colour> = with(&across, &along, |x, y| {
                let (x, y) = (x * k, y * k);
                [x * x, y * y, x * y, 0.0]
            });
            let squares = self.soften(&squares, 0.75);
            let mut next = Vec::with_capacity(c * c);
            let steps: Vec<(f32, f32)> = (1..=how.steps).map(|i| {
                let part = i as f32 / how.steps as f32;
                (how.reach * part * s, (-0.5 * (part * 1.6).powi(2)).exp())
            }).collect();
            for (i, &[xx, yy, xy, _]) in squares.iter().enumerate() {
                let (x, y) = ((i % c) as f32, (i / c) as f32);
                let d = ((xx - yy).powi(2) + 4.0 * xy * xy).sqrt();
                let sure = d / (xx + yy + 0.02);
                // The line goes across the steepest way: half of the angle, turned by a quarter.
                let cos = (xx - yy) / (d + 1e-9);
                let ty = ((1.0 + cos) / 2.0).max(0.0).sqrt();
                let tx = -((1.0 - cos) / 2.0).max(0.0).sqrt().copysign(xy);
                let (mut sum, mut all) = (a[i], 1.0);
                let held = |at: f32| ((at + 0.5).max(0.0) as usize).min(c - 1);
                for &(far, weight) in &steps {
                    let weight = weight * sure;
                    for far in [-far, far] {
                        sum = sum.plus(a[held(y + ty * far) * c + held(x + tx * far)].times(weight));
                        all += weight;
                    }
                }
                next.push(sum.times(1.0 / all));
            }
            let soft = self.soften(&next, how.than);
            for (i, next) in next.iter_mut().enumerate() {
                *next = [0, 1, 2, 3].map(|k| (soft[i][k] + (next[k] - soft[i][k]) * (1.0 + how.harder)).max(least[i][k]).min(most[i][k]));
            }
            a = next;
        }
        a
    }

    /// Edges with light and shadow.
    fn with_relief(&self, a: Vec<Colour>, far: f32, most: f32, soft: f32) -> Vec<Colour> {
        let slope = self.slope(&self.soften(&means(&a), soft));
        scaled(a, |i| 1.0 + (slope[i] * far).clamp(-most, most))
    }

    fn soft(&self, name: &'static str, size: [f64; 2], v: usize, octaves: u64) -> std::sync::Arc<Vec<f32>> {
        self.fields.soft(name, size, v, octaves)
    }

    /// Every block has the colour the original has at its middle, leans its own way, and catches light at its lower right edge.
    fn rock(&self, low: &[Colour]) -> Vec<Colour> {
        let (big, small) = (self.fields.blocks("big", 61, 6.2, 1.45, 0.55), self.fields.blocks("small", 75, 2.7, 1.25, 0.35));
        let of = |[x, y]: [f32; 2]| {
            let held = |at: f32| (at.max(0.0) as usize).min(M - 1);
            low[held(y) * M + held(x)]
        };
        let joints: Vec<f32> = (0..big.gap.len()).map(|i| {
            let (one, two) = ((1.0 - big.gap[i] / 0.34).clamp(0.0, 1.0) * big.deep[i], (1.0 - small.gap[i] / 0.26).clamp(0.0, 1.0) * small.deep[i] * 0.6);
            one.max(two)
        }).collect();
        let dark = self.soften(&joints, 0.09);
        let by = (self.s / 4).max(1) as isize;
        let lit = self.shifted(&joints, by, by);
        let (fine, rough) = (self.soft("stone", [0.35; 2], 0, 2), self.soft("stone2", [1.6; 2], 0, 3));
        (0..joints.len()).map(|i| {
            let colour = of(big.middle[i]).times(0.45).plus(of(small.middle[i]).times(0.55));
            let light = big.light[i] * (0.45 + 0.55 * small.light[i]) * (1.0 - 0.62 * dark[i]) * (1.0 + 0.42 * lit[i] * (1.0 - joints[i]));
            colour.times(light * (1.0 + 0.07 * fine[i] + 0.05 * rough[i]))
        }).collect()
    }

    /// What the original shows of ruts, paths and burns with clean edges, ripples of the wind where nothing else is, and grain on grain.
    fn sand(&self, c: &[Colour], v: usize, quiet: &[f32], desert: f32) -> Vec<Colour> {
        let a = self.smooth(&soft_low(&even(c), 0.42));
        let a = self.sharper(&self.sharper(&a, 1.1, 0.8), 0.3, 2.2);
        let (way, way2, still) = (self.soft("way", [11.0; 2], v, 2), self.soft("way2", [3.0; 2], v, 2), self.soft("calm", [10.0, 8.0], v, 2));
        let (grain, grain2, lumps, glint) = (self.soft("grain", [0.14; 2], v, 1), self.soft("grain2", [0.3; 2], v, 1), self.soft("lumps", [2.2, 2.0], v, 3), self.soft("glint", [0.13; 2], v, 1));
        let (side, s) = (self.c(), self.s as f32);
        scaled(a, |i| {
            let [x, y] = [i % side, i / side].map(|at| (at as f32 + 0.5) / s - PD as f32);
            let mut light = 1.0;
            let high = (0.62 + 0.75 * still[i]).clamp(0.0, 1.15) * quiet[i] * desert;
            if high > 0.0 {
                let phase = (y * 8.0 + x * 2.0) / N as f32 * std::f32::consts::TAU + way[i] * 2.3 + 0.15 * way2[i];
                let (sin, cos) = phase.sin_cos();
                let (wave, slope) = (phase + 0.45 * sin).sin_cos();
                light += -0.095 * high * slope * (1.0 + 0.45 * cos) + 0.045 * high * wave;
            }
            light *= 1.0 + 0.06 * grain[i] + 0.045 * grain2[i] + 0.03 * lumps[i];
            light * (1.0 + 0.6 * (glint[i] - 0.72).clamp(0.0, 1.0) - 0.66 * (-glint[i] - 0.74).clamp(0.0, 1.0))
        })
    }

    /// What the original draws square stays square: there its own points are taken, with a narrow soft edge, in place of the rounded lines.
    fn squared(&self, c: &[Colour], rounded: Vec<Colour>, stones: &[f32]) -> Vec<Colour> {
        let (across, along) = change(&self.soften(&means(&self.smooth(&soft_low(c, 0.34))), 0.1));
        let k = self.s as f32 / 8.0;
        let steep = with(&across, &along, |x, y| (x * k) * (x * k) + (y * k) * (y * k));
        let square = with(&across, &along, |x, y| {
            let (a, b) = ((x * k) * (x * k), (y * k) * (y * k));
            (a * a + b * b - 6.0 * a * b) / (a + b).max(1e-6)
        });
        let share = with(&self.soften(&square, 1.25), &self.soften(&steep, 1.25), |square, steep| ((square / (steep + 0.03) - 0.30) / 0.25).clamp(0.0, 1.0));
        let (share, laid) = (self.soften(&share, 0.4), self.smooth(stones));
        let (s, side) = (self.s, self.c());
        let own: Vec<Colour> = (0..side * side).map(|i| c[i / side / s * M + i % side / s]).collect();
        let own = self.soften(&own, 0.17);
        rounded.into_iter().enumerate().map(|(i, a)| towards(a, own[i], share[i].max((laid[i] * 1.4).clamp(0.0, 1.0)))).collect()
    }

    /// Laid, carved, marked: the original's own drawing with clean lines and the grain of stone. Fine dots without a drawing are grit, and stay it.
    fn built(&self, c: &[Colour], style: Style) -> Vec<Colour> {
        let shown = drawing(c);
        let even = calm(&shown.joined, 12.0);
        let mut a = self.clean(self.smooth(&soft_low(&even, 0.38)), CLEAN);
        if !style.is_wild {
            a = self.squared(&even, a, &shown.stones);
        }
        let mut a = self.with_relief(a, 0.030, 0.17, 0.16);
        if !style.is_graveyard {
            let l = means(c);
            let m = soft_low(&l, 0.95);
            let dots: Vec<f32> = soft_low(&with(&l, &m, |l, m| (l - m) * (l - m)), 1.5).into_iter().map(f32::sqrt).collect();
            let grit = with(&dots, &unrest(&m, 2.0), |dots, drawn| ((dots / (drawn + 1.2) - 0.8) * 2.0).clamp(0.0, 1.0));
            let grit = with(&grit, &shown.drawn, |grit, drawn| grit * (1.0 - drawn));
            if grit.iter().any(|&grit| grit > 0.0) {
                let (fine, rough) = (self.soft("grit", [0.22; 2], 0, 2), self.soft("grit2", [0.5; 2], 0, 2));
                let high = with(&fine, &rough, |fine, rough| fine + 0.55 * rough);
                let slope = self.slope(&self.soften(&high, 0.125));
                let (even, dots, grit) = (self.smooth(&soft_low(c, 0.85)), self.smooth(&dots), self.smooth(&soft_low(&grit, 0.8)));
                for (i, a) in a.iter_mut().enumerate() {
                    let light = 1.0 + (0.62 * high[i] - 1.7 * slope[i]).clamp(-2.2, 2.2) * dots[i] * 1.25 / mean(even[i]).max(1.0);
                    *a = a.times(1.0 - grit[i]).plus(even[i].times(light * grit[i]));
                }
            }
        }
        let (grain, lumps, pits) = (self.soft("grain2", [0.3; 2], 0, 1), self.soft("lumps", [2.2, 2.0], 0, 3), self.soft("pits", [0.5; 2], 0, 2));
        a.into_iter().enumerate().map(|(i, c)| clamped(c, 0.0, 255.0).times(1.0 + 0.05 * grain[i] + 0.05 * lumps[i] - 0.10 * (pits[i] - 1.1).clamp(0.0, 1.0))).collect()
    }

    /// Boards: the original's own, with fibres drawn along them.
    fn planks(&self, c: &[Colour], is_lying: bool) -> Vec<Colour> {
        let a = self.clean(self.smooth(&soft_low(c, 0.35)), Clean { reach: 1.8, steps: 4, harder: 1.2, ..CLEAN });
        let a = self.with_relief(a, 0.05, 0.22, 0.16);
        let (long, short) = if is_lying {
            (self.soft("fibre", [7.0, 0.25], 0, 2), self.soft("fibre3", [3.5, 0.3], 0, 2))
        } else {
            (self.soft("fibre2", [0.25, 7.0], 0, 2), self.soft("fibre4", [0.3, 3.5], 0, 2))
        };
        a.into_iter().enumerate().map(|(i, c)| clamped(c, 0.0, 255.0).times(1.0 + 0.075 * long[i] + 0.07 * short[i] - 0.20 * (short[i] - 1.25).clamp(0.0, 1.0))).collect()
    }

    /// Patches of cloth sewn together: woven where the original has its dots, felt where it is plain, padded, with deep seams and stitches
    /// of thick yarn.
    fn quilt(&self, c: &[Colour], v: usize) -> Vec<Colour> {
        let (side, s) = (self.c(), self.s as f32);
        let differs = with(c, &soft_low(c, 0.95), |a, soft| (0..3).map(|i| (a[i] - soft[i]).abs()).sum::<f32>().min(40.0));
        let woven: Vec<f32> = soft_low(&differs, 1.5).into_iter().map(|dots| ((dots - 9.0) / 10.0).clamp(0.0, 1.0)).collect();
        let plain = calm(&calm(&calm(c, 60.0), 60.0), 40.0);
        let yellow: Vec<bool> = plain.iter().map(|&[r, g, b, _]| r > 185.0 && g > 172.0 && b < 120.0 && (r - g).abs() < 80.0).collect();
        // Yellow that is thin is yarn.
        let yarn = with(&yellow, &soft_low(&yellow.iter().map(|&is| f32::from(is)).collect::<Vec<_>>(), 1.6), |is, share| is && share < 0.44);
        let has_yarn = yarn.contains(&true);
        let cloth = if has_yarn { fill(&plain, &yarn.iter().map(|is| !is).collect::<Vec<_>>()) } else { plain.clone() };
        // Nor are the black lines of a figure seams.
        let other = with(&plain, &yarn, |[r, g, b, _], is_yarn| !is_yarn && r.max(g).max(b) >= 60.0);
        let p = soft_low(&if other.contains(&false) { fill(&plain, &other) } else { plain.clone() }, 0.45);
        let far = |a: Colour, b: Colour| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f32>();
        let seam: Vec<f32> = (0..M * M).map(|i| {
            let (x, y) = (i % M, i / M);
            let across = if (1..M - 1).contains(&x) { far(p[i + 1], p[i - 1]) } else { 0.0 };
            let down = if (1..M - 1).contains(&y) { far(p[i + M], p[i - M]) } else { 0.0 };
            ((across + down - 60.0) / 120.0).clamp(0.0, 1.0)
        }).collect();

        let a = self.clean(self.smooth(&soft_low(&cloth, 0.32)), Clean { reach: 0.98, harder: 2.0, than: 0.5, ..CLEAN });
        let woven = self.smooth(&woven);
        let deep = self.up(|i| seam[i]);
        let (pad, groove, wide) = (self.soften(&deep, 1.5), self.soften(&deep, 0.3), self.soften(&deep, 2.2));
        let (fold, felt, lumps) = (self.soft("fold", [1.6, 1.4], v, 2), self.soft("felt", [0.35; 2], 0, 2), self.soft("lumps", [2.2, 2.0], v, 3));
        let at = |i: usize| [i % side, i / side].map(|at| (at as f32 + 0.5) / s - PD as f32);
        let quilted: Vec<(f32, f32, f32)> = (0..side * side).map(|i| {
            let (near, sewn) = quilting(at(i));
            (near, sewn, (1.0 - pad[i] * 2.2).clamp(0.0, 1.0) * woven[i])
        }).collect();
        let high: Vec<f32> = quilted.iter().enumerate().map(|(i, &(near, _, plain))| {
            -pad[i] * 12.0 - groove[i] * 3.0 + fold[i] * (wide[i] + 0.35 * (-near * 0.4).exp() * plain) * 4.0 + near.sqrt() * plain * 9.0
        }).collect();
        let (slope, seams) = (self.slope(&high), self.soften(&deep, 0.28));
        let mut a: Vec<Colour> = a.into_iter().enumerate().map(|(i, c)| {
            let (near, sewn, plain) = quilted[i];
            let light = 1.0 + (slope[i] * 0.42).clamp(-0.36, 0.30) - 0.34 * seams[i].clamp(0.0, 1.0) - (0.26 * sewn + 0.20 * (-near * 1.3).exp()) * plain
                + woven[i] * 0.20 * weave(at(i)) + (1.0 - woven[i]) * 0.045 * felt[i] + 0.03 * lumps[i];
            // What is lit gets paler, or pure colours would show no light.
            c.map(|part| part * light.min(1.0) + (127.0 + part * 0.2) * (light - 1.0).max(0.0))
        }).collect();
        if has_yarn {
            let soft = self.soften(&self.up(|i| f32::from(yarn[i])), 0.34);
            let yarns: Vec<f32> = soft.into_iter().map(|soft| ((soft - 0.34) * 5.0).clamp(0.0, 1.0)).collect();
            let by = (self.s / 2) as isize;
            let (shade, round) = (self.soften(&self.shifted(&yarns, by, by), 0.2), self.soften(&yarns, 0.3));
            let slope = self.slope(&round);
            let thread = self.smooth(&soft_low(&fill(&plain, &yarn), 0.4));
            for (i, point) in a.iter_mut().enumerate() {
                let y = yarns[i];
                let twist = ((i % side) as f32 - (i / side) as f32) / s * std::f32::consts::TAU * 1.1;
                let light = 0.80 + (slope[i] * 1.9).clamp(-0.34, 0.30) + 0.26 * round[i] + 0.07 * twist.sin();
                *point = towards(point.times(1.0 - 0.55 * shade[i] * (1.0 - y)), thread[i].times(light), y);
            }
        }
        a.into_iter().map(|c| clamped(c, 0.0, 255.0)).collect()
    }

    /// Thick and smooth, with lights on it.
    fn slime(&self, c: &[Colour], v: usize) -> Vec<Colour> {
        let high = self.soft("ooze", [3.2, 2.4], v, 3);
        let slope = self.slope(&self.soften(&high, 0.25));
        self.smooth(&soft_low(c, 0.9)).into_iter().enumerate().map(|(i, c)| {
            let (light, gleam) = (1.0 + (-slope[i] * 2.6).clamp(-0.28, 0.28) + 0.06 * high[i], (-slope[i] * 5.0 - 0.52).clamp(0.0, 1.0) * 95.0);
            clamped(c.map(|part| part * light + gleam), 0.0, 255.0)
        }).collect()
    }

    /// Wet earth: clods with soft light, here and there a wet gleam.
    fn mud(&self, c: &[Colour], v: usize) -> Vec<Colour> {
        let a = self.sharper(&self.smooth(&soft_low(&even(c), 0.42)), 1.1, 0.8);
        let a = self.clean(a, Clean { reach: 0.98, rounds: 1, harder: 0.6, ..CLEAN });
        let high = with(&self.soft("clod", [1.15, 1.0], v, 3), &self.soft("clod2", [0.5, 0.45], v, 2), |clod, small| clod + 0.55 * small);
        let slope = self.slope(&self.soften(&high, 0.1625));
        let (grain, wet) = (self.soft("grain", [0.14; 2], v, 1), self.soft("wet", [5.0, 4.0], v, 2));
        a.into_iter().enumerate().map(|(i, c)| {
            let light = 1.0 + (-slope[i] * 0.75).clamp(-0.24, 0.22) + 0.035 * high[i] + 0.04 * grain[i];
            let gleam = (-wet[i] - 0.9).clamp(0.0, 1.0) * (-slope[i] * 1.3 - 0.05).clamp(0.0, 1.0) * 60.0;
            clamped(c.map(|part| part * light + gleam), 0.0, 255.0)
        }).collect()
    }

    /// Paints one tile with its rim: red, green, blue and whether it is there, 0 or 255. Points that are not there have a colour, too.
    /// `v` is the number of its middle; tiles with any numbers fit beside each other.
    pub fn paint(&self, around: &Around, v: usize, style: Style) -> Vec<[u8; 4]> {
        let cell = self.cell();
        if !around.there.contains(&true) {
            return vec![[0; 4]; cell * cell];
        }
        let colours = |from: &[[u8; 3]]| {
            let colours: Vec<Colour> = from.iter().map(|&[r, g, b]| [f32::from(r), f32::from(g), f32::from(b), 0.0]).collect();
            if around.there.contains(&false) { fill(&colours, around.there) } else { colours }
        };
        let (c, plain) = (colours(around.dyed), colours(around.plain));
        let mut kinds = self::kinds(&soft_low(&calm(&plain, 34.0), 0.75), around.is_bare);
        let raw = self::kinds(&soft_low(&plain, 0.3), around.is_bare);
        for ((kind, raw), pale) in kinds.iter_mut().zip(&raw).zip(share(&raw, Built)) {
            if pale > 0.12 {
                *kind = *raw;
            }
        }
        if style.is_toy {
            kinds.fill(Cloth);
        } else {
            find_planks(&mut kinds, &plain);
        }
        if style.is_graveyard {
            kinds.iter_mut().filter(|kind| **kind == Rock).for_each(|kind| *kind = Built);
        }
        // A grate is no rock.
        let is_dark: Vec<f32> = with(&kinds, &plain, |kind, [r, g, b, _]| f32::from(kind == Rock && r.max(g).max(b) < 30.0));
        if is_dark.contains(&1.0) {
            let dark = soft_low(&is_dark, 1.6);
            kinds.iter_mut().zip(dark).filter(|(kind, dark)| **kind == Rock && *dark > 0.25).for_each(|(kind, _)| *kind = Built);
        }
        // Grey dots in concrete are concrete.
        if kinds.contains(&Rock) && kinds.contains(&Built) {
            let built = share(&kinds, Built);
            for (kind, built) in kinds.iter_mut().zip(built) {
                if *kind == Rock && built > 0.3 {
                    *kind = Built;
                }
            }
        }
        let low = soft_low(&calm(&c, 34.0), 0.7);
        let is_one = kinds.iter().all(|&kind| kind == kinds[0]);
        let mut parts = ALL.map(|stuff| if kinds.contains(&stuff) { self.soften(&self.up(|i| f32::from(kinds[i] == stuff)), 0.45) } else { Vec::new() });
        if kinds.contains(&Grass) {
            let edge = self.soft("edge", [1.3; 2], 0, 3);
            parts[Grass as usize].iter_mut().zip(edge.iter()).for_each(|(part, edge)| *part += 0.05 * edge);
        }
        let picture = self.smooth(&soft_low(&c, 0.6)).into_iter().map(|c| clamped(c, 0.0, 255.0)).collect();
        let mut drawing = Drawing { by: self, v, picture, kinds, parts, is_one };
        drawing.all(&c, &low, style);
        let picture = drawing.picture;

        // The colours of the original come back, softly.
        let wanted = if drawing.kinds.contains(&Earth) { even(&c) } else { c };
        let differs = soft_low(&with(&wanted, &self.down(&picture), |a, b| [a[0] - b[0], a[1] - b[1], a[2] - b[2], 0.0]), 0.8);
        let more = self.smooth(&differs);
        let (side, from) = (self.c(), (PD - RIM) * self.s);
        let mut out = Vec::with_capacity(cell * cell);
        let is_whole = !around.there.contains(&false);
        for y in from..from + cell {
            for x in from..from + cell {
                let i = y * side + x;
                let [r, g, b] = [0, 1, 2].map(|k| ((picture[i][k] + more[i][k] * 0.95).clamp(0.0, 255.0) + 0.5) as u8);
                out.push([r, g, b, if is_whole || self.is_there(around.there, x, y) { 255 } else { 0 }]);
            }
        }
        out
    }

    /// The edge lies half way between the middles of points that are there and points that are not.
    fn is_there(&self, there: &[bool], x: usize, y: usize) -> bool {
        let place = |at: usize| {
            let at = (at as f64 + 0.5) / self.s as f64 - 0.5;
            let first = at.floor();
            (first.max(0.0) as usize, ((first + 1.0) as usize).min(M - 1), at - first)
        };
        let ((x0, x1, right), (y0, y1, down)) = (place(x), place(y));
        let at = |x: usize, y: usize| f64::from(u8::from(there[y * M + x]));
        (at(x0, y0) * (1.0 - right) + at(x1, y0) * right) * (1.0 - down) + (at(x0, y1) * (1.0 - right) + at(x1, y1) * right) * down >= 0.5
    }
}

impl Drawing<'_> {
    fn has(&self, stuff: Stuff) -> bool {
        !self.parts[stuff as usize].is_empty()
    }

    /// The colours of one stuff, and beside it what it would be there.
    fn only(&self, stuff: Stuff, c: &[Colour]) -> Vec<Colour> {
        if self.is_one { c.to_vec() } else { fill(c, &self.kinds.iter().map(|&kind| kind == stuff).collect::<Vec<_>>()) }
    }

    fn put(&mut self, stuff: Stuff, drawn: Vec<Colour>, hard: f32) {
        if self.is_one {
            self.picture = drawn;
            return;
        }
        for ((point, drawn), part) in self.picture.iter_mut().zip(drawn).zip(&self.parts[stuff as usize]) {
            *point = towards(*point, drawn, ((part - 0.5) * hard + 0.5).clamp(0.0, 1.0));
        }
    }

    /// Strokes where the stuff is, each with the colour the original has at its middle. `shade`: how dark is what each throws on those below.
    fn lay(&mut self, stuff: Stuff, (name, make, v, reach): (&'static str, Make, usize, f64), colours: impl Fn(Colour) -> Colour, c: &[Colour], (shade, by, least): (f32, [f32; 2], f32)) {
        let (s, side) = (self.by.s as f32, self.by.c());
        let marks = self.by.fields.marks(name, make, v, reach);
        let held = |at: f32, most: usize| (at.max(0.0) as usize).min(most - 1);
        for &Mark { at: [x, y], length, width, angle, bend, tone, solid, kind, light, seed, .. } in marks.iter() {
            if self.parts[stuff as usize][held(y * s, side) * side + held(x * s, side)] < least {
                continue;
            }
            let [r, g, b, _] = colours(c[held(y, M) * M + held(x, M)]);
            let colour = [r, g, b].map(|part| (part * tone).clamp(0.0, 255.0));
            let stroke = Stroke { at: [x * s, y * s], length: length * s, width: width * s, angle, bend: bend * s, colour, solid, kind, light, seed };
            if shade > 0.0 {
                let at = [0, 1].map(|i| stroke.at[i] + by[i] * s / 8.0);
                draw(&mut self.picture, side, &Stroke { at, colour: colour.map(|part| part * 0.42), solid: solid * shade, ..stroke });
            }
            draw(&mut self.picture, side, &stroke);
        }
    }

    fn all(&mut self, c: &[Colour], low: &[Colour], style: Style) {
        let (by, v) = (self.by, self.v);
        let same = |c: Colour| c;
        const ON_GROUND: ([f32; 2], f32) = ([1.2, 1.8], 0.62);
        if self.has(Earth) {
            let earth = self.only(Earth, c);
            let (l, calmer) = (unrest(&means(&earth), 1.6), means(&calm(&earth, 19.0)));
            let (near, far) = (soft_low(&calmer, 0.8), soft_low(&calmer, 3.0));
            let flat: Vec<f32> = (0..M * M).map(|i| {
                (1.0 - ((l[i] - 7.0) / 5.0).clamp(0.0, 1.0)) * (1.0 - (near[i] - far[i]).abs() / 9.0).clamp(0.0, 1.0) * ((calmer[i] - 60.0) / 40.0).clamp(0.0, 1.0)
            }).collect();
            let quiet = with(&share(&self.kinds, Earth), &soft_low(&flat, 1.0), |share, flat| (share * 2.0 - 1.0).clamp(0.0, 1.0) * flat);
            let quiet: Vec<f32> = by.smooth(&quiet).into_iter().map(|quiet| quiet.clamp(0.0, 1.0)).collect();
            self.put(Earth, by.sand(&earth, v, &quiet, style.desert), 5.0);
            for (name, make, shade) in PEBBLES {
                self.lay(Earth, (name, Make::Bits(make), v, -1.3), same, low, (shade, ON_GROUND.0, ON_GROUND.1));
            }
        }
        if self.has(Cloth) {
            self.put(Cloth, by.quilt(c, v), 5.0);
        }
        if self.has(Slime) {
            self.put(Slime, by.slime(&self.only(Slime, c), v), 5.0);
        }
        if self.has(Mud) {
            self.put(Mud, by.mud(&self.only(Mud, c), v), 5.0);
            self.lay(Mud, ("mudpeb", Make::Bits(MUD_PEBBLES), v, -1.3), same, low, (0.65, ON_GROUND.0, ON_GROUND.1));
        }
        if self.has(Plank) {
            let mut ways: Vec<f32> = streaks(c).into_iter().zip(&self.kinds).filter(|(_, kind)| **kind == Plank).map(|(way, _)| way).collect();
            ways.sort_by(f32::total_cmp);
            self.put(Plank, by.planks(&self.only(Plank, c), ways[ways.len() / 2] > 1.0), 5.0);
        }
        if self.has(Built) {
            self.put(Built, by.built(&self.only(Built, c), style), 5.0);
        }
        if self.has(Rock) {
            self.put(Rock, by.rock(&soft_low(&self.only(Rock, c), 0.6)), 5.0);
        }
        if self.has(Water) {
            self.lay(Water, ("wave", Make::Bits(WAVES), 0, 3.6), same, low, (0.0, [0.0; 2], 0.5));
        }
        if self.has(Grass) {
            let grass = self.only(Grass, low);
            let below = by.smooth(&soft_low(&grass, 0.8)).into_iter().map(|c| clamped(c, 0.0, 255.0).times(0.74)).collect();
            self.put(Grass, below, 6.0);
            self.lay(Grass, ("under", Make::Bits(UNDERGROWTH), v, 3.6), same, &grass, (0.25, [1.1, 1.5], 0.5));
            self.lay(Grass, ("short", Make::Tufts(SHORT), v, 3.6), same, &grass, (0.42, [1.1, 1.5], 0.5));
            self.lay(Grass, ("long", Make::Tufts(LONG), v, 3.6), |c| c.times(1.05), &grass, (0.5, [1.3, 1.9], 0.5));
            self.lay(Grass, ("dry", Make::Bits(DRY), v, -2.5), |[r, g, b, _]| [r * 1.34, g * 1.16, b * 1.1, 0.0], &grass, (0.3, [1.1, 1.5], 0.5));
        }
        if self.has(Snow) {
            self.snow(c);
        }
    }

    /// Snow lies on everything else: a soft edge, a shade below it, light on its slopes.
    fn snow(&mut self, c: &[Colour]) {
        let (by, side) = (self.by, self.by.c());
        let covers = if self.is_one {
            vec![1.0; side * side]
        } else {
            let thaw = by.soft("thaw", [1.5, 1.3], 0, 4);
            let soft = blur(&by.up(|i| f32::from(self.kinds[i] == Snow)), 0.5 * by.s as f32);
            with(&soft, &thaw, |soft, thaw| ((soft + 0.09 * thaw - 0.48) * 6.4 + 0.5).clamp(0.0, 1.0))
        };
        let snow = by.smooth(&self.only(Snow, c));
        let throws = (by.s / 2) as isize;
        let shade = by.soften(&by.shifted(&covers, throws, throws), 0.3125);
        let slope = by.slope(&by.soften(&covers, 0.5));
        let (grain, lumps) = (by.soft("grain2", [0.3; 2], 0, 1), by.soft("lumps", [2.2, 2.0], self.v, 3));
        for (i, point) in self.picture.iter_mut().enumerate() {
            let m = covers[i];
            let lies = towards(point.times(1.0 - 0.42 * shade[i]), clamped(snow[i], 105.0, 250.0), m);
            *point = lies.times(1.0 + (slope[i] * 7.0).clamp(-1.0, 1.0) * 0.13 * m + m * (0.018 * grain[i] + 0.03 * lumps[i]));
        }
    }
}
