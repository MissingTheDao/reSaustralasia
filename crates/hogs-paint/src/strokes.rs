//! Strokes of a brush: blades, pebbles, waves.

use crate::Colour;

fn scatter(x: i32, y: i32) -> f32 {
    let h = (x as u32).wrapping_mul(374_761_393).wrapping_add((y as u32).wrapping_mul(668_265_263));
    let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Bristles along it.
    Brush,
    /// Wide at the root, thin at the tip.
    Blade,
    /// Five to seven straight sides, its left upper one lit.
    Stone,
}

/// In fine points.
#[derive(Debug, Clone, Copy)]
pub struct Stroke {
    pub at: [f32; 2],
    pub length: f32,
    pub width: f32,
    pub angle: f32,
    pub bend: f32,
    pub colour: [f32; 3],
    pub solid: f32,
    pub kind: Kind,
    pub light: f32,
    pub seed: i32,
}

pub fn draw(picture: &mut [Colour], side: usize, stroke: &Stroke) {
    let (long, wide) = (stroke.length * 0.5, stroke.width * 0.5);
    let (sin, cos) = stroke.angle.sin_cos();
    let reach = (long * long + (wide + stroke.bend.abs()).powi(2)).sqrt() + 2.0;
    if reach.is_nan() || reach >= 2000.0 {
        return;
    }
    let [x0, y0] = stroke.at;
    let first = |at: f32| (at - reach).floor().max(0.0) as usize;
    let last = |at: f32| ((at + reach).floor() + 1.0).clamp(0.0, side as f32) as usize;
    let stones = if stroke.kind == Kind::Stone { [1, 2, 3].map(|i| scatter(stroke.seed, i)) } else { [0.0; 3] };
    for y in first(y0)..last(y0) {
        let row = &mut picture[y * side..][..side];
        let dy = y as f32 + 0.5 - y0;
        for x in first(x0)..last(x0) {
            let dx = x as f32 + 0.5 - x0;
            let u = (dx * cos + dy * sin) / long;
            if !(-1.2..=1.2).contains(&u) {
                continue;
            }
            let v = -dx * sin + dy * cos - stroke.bend * (1.0 - u * u);
            let along = u.abs();
            let shape = match stroke.kind {
                Kind::Blade => (if u > -1.0 { (0.5 - 0.5 * u).max(0.0) } else { 0.0 }) + if along < 1.0 { 0.08 } else { 0.0 },
                Kind::Stone => {
                    let flank = if v > 0.0 { stones[0] } else { stones[1] };
                    ((1.0 - along) * (1.6 + 1.6 * flank)).clamp(0.0, 1.0).min(0.72 + 0.28 * flank + (stones[2] - 0.5) * 0.5 * u)
                }
                Kind::Brush => (1.0 - along.powi(4)).max(0.0).sqrt(),
            };
            let half = wide * shape;
            let mut cover = (half - v.abs() + 0.5).clamp(0.0, 1.0);
            if half < 0.5 {
                cover *= half * 2.0;
            }
            if cover <= 0.0 {
                continue;
            }
            let t = v / wide.max(0.5);
            let lit = 1.0 + stroke.light * match stroke.kind {
                Kind::Blade => 0.6 * u + if t > 0.0 { -0.15 } else { 0.15 },
                Kind::Stone => {
                    let (nx, ny) = (u * cos * along - t * sin * t.abs(), u * sin * along + t * cos * t.abs());
                    -(nx * 0.6 + ny * 0.8)
                }
                Kind::Brush => {
                    cover *= 1.0 - 0.45 * scatter((v * 0.9 + 900.0) as i32, stroke.seed) * (along * 1.6 - 0.6).max(0.0);
                    scatter((v * 0.9 + 500.0) as i32, stroke.seed) - 0.5
                }
            };
            let solid = cover * stroke.solid;
            for (point, colour) in row[x].iter_mut().zip(stroke.colour) {
                *point += (colour * lit - *point) * solid;
            }
        }
    }
}
