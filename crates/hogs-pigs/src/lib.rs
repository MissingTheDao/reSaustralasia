//! Finer pigs, hats and faces, made on the player's computer from the player's own files. Nothing here is a finished picture or a finished body.
//! The references in Python are `tools/finepig.py`, `tools/tailor.py` and `tools/draw_pig.py`; names and order are the same.
//!
//! Every picture is drawn by itself, so any number of them can be drawn at once: [`patterns::uniform`], [`faces::face`], [`hats::hat`]. They are drawn
//! from the colours in the file; [`dyed`] then gives them the colours of a mission. How far the pieces stand out comes along with them, and
//! [`heights`] gathers it for [`body::body`] and [`body::hat`].

#![allow(clippy::too_many_arguments, clippy::needless_range_loop, reason = "it stays close to its reference in Python")]

pub mod body;
pub mod canvas;
mod chance;
pub mod faces;
pub mod hats;
pub mod net;
pub mod patterns;
pub mod shapes;
mod strokes;

use body::{Height, Heights};
use canvas::{Picture, blur};

/// What a set of pictures says of how far its pieces stand out. For pigs `is_body`: then eyes and soles are added, which their pictures do not tell.
/// All nations are cut alike, so the pictures of one are enough for all bodies.
pub fn heights(drawn: impl IntoIterator<Item = (usize, Height)>, is_body: bool) -> Heights {
    let mut out: Heights = drawn.into_iter().filter(|(_, height)| !is_body || height.out.iter().any(|v| v.abs() > 0.3)).map(|(n, height)| {
        let soft = blur(&height.out, [height.wide, height.high], 2.2 * height.fine as f64 / 8.0);
        (n, Height { out: soft, ..height })
    }).collect();
    if is_body {
        out.insert(40, Height { fine: 8, wide: 32, high: 32, out: vec![0.0; 32 * 32] });
        // Mouth and brows change with the mood: they stay flat; only the lids stand out.
        let lids = shapes::mask(&[shapes::ring(12.2, 11.3, 4.6, 3.2, 1.4), shapes::ring(43.4, 11.3, 4.6, 3.2, 1.4)], [56, 21], 8);
        out.insert(118, Height { fine: 8, wide: 448, high: 168, out: blur(&lids, [448, 168], 4.0).iter().map(|v| v * 2.0).collect() });
    }
    out
}

/// The drawn picture in the colours of a mission: it changes by as much as the original's points do.
pub fn dyed(drawn: &Picture, plain: &Picture, now: &Picture) -> Picture {
    let [wide, _] = drawn.size;
    let [w, h] = plain.size;
    let s = wide / w;
    let change: Vec<[f32; 3]> = plain.points.iter().zip(&now.points).map(|(a, b)| [0, 1, 2].map(|k| f32::from(b[k]) - f32::from(a[k]))).collect();
    let place = |at: usize, most: usize| {
        let at = (at as f32 + 0.5) / s as f32 - 0.5;
        let first = at.floor();
        (first.max(0.0) as usize, ((first + 1.0) as usize).min(most - 1), at - first)
    };
    let points = drawn.points.iter().enumerate().map(|(i, &[r, g, b, a])| {
        let ((x0, x1, right), (y0, y1, low)) = (place(i % wide, w), place(i / wide, h));
        let more = |k: usize| {
            let row = |y: usize| change[y * w + x0][k] * (1.0 - right) + change[y * w + x1][k] * right;
            row(y0) * (1.0 - low) + row(y1) * low
        };
        let solid = f32::from(a) / 255.0;
        let [r, g, b] = [(r, 0), (g, 1), (b, 2)].map(|(v, k)| (f32::from(v) + more(k) * solid).clamp(0.0, 255.0) as u8);
        [r, g, b, a]
    }).collect();
    Picture { size: drawn.size, points }
}
