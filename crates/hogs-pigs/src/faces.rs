//! Eyes and mouths in all moods; see `patterns.rs`. The reference in Python is `tools/draw_pig.py`.

use crate::canvas::{Canvas, Drawn, FINISH, Finish, Picture, Rgb, all, by, hex};
use crate::chance::Row;
use crate::patterns::f;
use crate::shapes::{Body, line, oval, path, rect};
use crate::strokes::{self, Hair};

const SKIN: &str = "df b5 82";
/// How far the colours may be brought back.
const FAR: f32 = 60.0;

fn cheeks(c: &mut Canvas, places: [[f64; 4]; 2]) {
    for [x, y, rx, ry] in places {
        c.soft(oval(x, y, rx, ry), "f4 90 7a", 1.1, 0.62);
        c.soft(oval(x + 0.2, y - 0.2, rx * 0.55, ry * 0.5), "fa 86 72", 0.8, 0.5);
        for k in 0..3 {
            c.soft(line(f!("M{} {} l.9 -1.7", x - rx * 0.45 + f64::from(k) * 1.5, y + 0.9), 0.22), "d9 60 4e", 0.07, 0.35);
        }
    }
}

fn both(a: &[f32], b: &[f32]) -> Vec<f32> {
    a.iter().zip(b).map(|(a, b)| a * b).collect()
}

struct Eye {
    at: [f64; 2],
    wide: f64,
    high: f64,
    iris: f64,
    look: [f64; 2],
    /// On which side the nose is.
    inner: f64,
}

/// A pig's eye: a heavy flat lid, a large dark iris that reaches both lids, white at its sides.
fn eye(c: &mut Canvas, of: Eye) {
    let Eye { at: [cx, cy], wide: w, high: h, iris, look, inner } = of;
    let x = |v: f64| cx + v * w * inner;
    let almond = format!("M{} {} Q{} {} {} {} Q{} {} {} {} Q{} {} {} {} Q{} {} {} {} Z", x(-1.0), cy - h * 0.15, x(-0.92), cy - h * 0.95, x(-0.25), cy - h, x(0.7), cy - h * 0.95, x(1.02), cy + h * 0.05, x(0.85), cy + h * 0.9, x(0.1), cy + h, x(-0.85), cy + h, x(-1.0), cy - h * 0.15);
    let lid = format!("M{} {} Q{} {} {} {} Q{} {} {} {}", x(-1.0), cy - h * 0.05, x(-0.95), cy - h * 1.0, x(-0.25), cy - h * 1.02, x(0.75), cy - h * 0.98, x(1.3), cy + h * 0.12);
    c.soft(oval(x(0.1), cy - h * 0.75, w * 1.15, h * 1.1), "a4 69 3f", 0.6, 0.62);
    c.soft(oval(x(1.15), cy - h * 0.1, w * 0.4, h * 0.9), "b0 7a 4e", 0.5, 0.6);
    c.soft(line(f!("M{} {} Q{} {} {} {}", x(-0.85), cy - h * 1.25, x(0.1), cy - h * 2.0, x(1.2), cy - h * 0.95), 0.55), "7a 4a 2a", 0.2, 0.8);
    let m = c.mask(path(&almond));
    c.put(&m, "ff f9 e6", 1.0);
    let under_lid = c.soften(&c.mask(rect(cx - w * 1.4, cy - h * 1.5, w * 2.8, h * 0.95, 0.0)), 0.5);
    c.shade(|i| 1.0 - 0.45 * m[i] * under_lid[i]);
    let (ix, iy) = (cx + look[0], cy + look[1]);
    c.put(&both(&c.mask(oval(ix, iy, iris, iris * 1.12)), &m), "2b 08 00", 1.0);
    let inside = both(&c.mask(oval(ix, iy + 0.1, iris * 0.86, iris * 0.96)), &m);
    let (wide, s) = (c.size()[0], c.s as f64);
    let row = |i: usize| (i / wide) as f64 / s;
    let lower: Vec<f32> = inside.iter().enumerate().map(|(i, m)| m * ((row(i) - iy) / (iris * 1.1)).clamp(0.0, 1.0) as f32).collect();
    c.put(&lower, "74 39 1a", 0.85);
    for k in 0..18 {
        let a = f64::from(k) / 18.0 * 2.0 * std::f64::consts::PI;
        let ray = c.mask(line(f!("M{:.2} {:.2} L{:.2} {:.2}", ix + a.cos() * iris * 0.5, iy + a.sin() * iris * 0.5, ix + a.cos() * iris * 0.84, iy + a.sin() * iris * 0.88), 0.09));
        let ray: Vec<f32> = ray.iter().zip(&inside).enumerate().map(|(i, (a, b))| a * b * ((row(i) - iy + 0.6) / 2.0).clamp(0.0, 1.0) as f32).collect();
        c.put(&ray, "b0 68 2e", 0.5);
    }
    c.put(&both(&c.mask(oval(ix, iy, iris * 0.56, iris * 0.66)), &m), "12 02 00", 1.0);
    c.put(&both(&c.mask(oval(ix - iris * 0.42, iy - iris * 0.28, iris * 0.27, iris * 0.3)), &m), "ff e9 cc", 0.95);
    c.put(&both(&c.mask(oval(ix + iris * 0.42, iy + iris * 0.5, iris * 0.16, iris * 0.1)), &m), "e0 a8 78", 0.6);
    c.haze(line(&lid, 1.15), 1.5, "45 1a 08", 0.95);
    c.lay(line(&lid, 0.5), "24 08 00", 0.9);
    c.lay(line(f!("M{} {} Q{} {} {} {} Q{} {} {} {}", x(-0.98), cy + h * 0.1, x(-0.85), cy + h * 1.0, x(0.1), cy + h * 1.06, x(0.8), cy + h * 0.95, x(1.02), cy + h * 0.2), 0.22), "9a 68 44", 0.7);
    c.soft(line(f!("M{} {} Q{} {} {} {}", x(-0.8), cy + h * 1.35, x(0.0), cy + h * 1.75, x(0.8), cy + h * 1.3), 0.6), "f6 dc b8", 0.22, 0.75);
}

/// Hair by hair along a line of points.
fn brow(c: &mut Canvas, points: &[[f64; 2]], width: f64, seed: u64) {
    let mut r = Row::new(seed);
    let d: Vec<String> = points.iter().map(|[x, y]| format!("{x} {y}")).collect();
    c.soft(line(f!("M{}", d.join(" L")), width * 0.72), "47 20 0e", 0.4, 0.95);
    let (s, size) = (c.s as f64, c.size());
    let k = s / 8.0;
    for _ in 0..150 {
        let u = r.within(0.0, 1.0);
        let q = u * (points.len() - 1) as f64;
        let i = (q as usize).min(points.len() - 2);
        let way = [0, 1].map(|n| points[i + 1][n] - points[i][n]);
        let at = [0, 1].map(|n| points[i][n] + way[n] * (q - i as f64));
        let angle = way[1].atan2(way[0]);
        let wide = width * (std::f64::consts::PI * (0.06 + 0.9 * u)).sin().powf(0.95);
        let off = r.bell(0.27).clamp(-0.5, 0.5) * wide;
        let length = r.within(1.3, 2.3) * s;
        let turn = angle - 0.16 + r.bell(0.09);
        let colour = by(hex("34 0e 02"), r.within(0.75, 1.35) as f32);
        strokes::draw(&mut c.im, size, &Hair { at: [((at[0] - angle.sin() * off) * s) as f32, ((at[1] + angle.cos() * off) * s) as f32], length: length as f32, width: (1.5 * k) as f32, angle: turn as f32, bend: (1.2 * k) as f32, colour, solid: 0.8, light: 0.4 });
    }
}

/// The same brow on the other side: its points the other way round.
fn mirrored(points: [[f64; 2]; 4], m: f64) -> [[f64; 2]; 4] {
    let mut points = points.map(|[x, y]| [m - x, y]);
    points.reverse();
    points
}

const BROW: [[f64; 2]; 4] = [[12.6, 3.5], [16.0, 3.5], [19.0, 3.5], [21.9, 3.6]];
const OTHER_BROW: [[f64; 2]; 4] = [[43.6, 3.5], [40.2, 3.5], [37.2, 3.5], [33.9, 3.6]];

fn calm_eyes(c: &mut Canvas) {
    eye(c, Eye { at: [12.2, 11.35], wide: 4.0, high: 2.35, iris: 2.55, look: [0.2, -0.1], inner: 1.0 });
    eye(c, Eye { at: [43.4, 11.35], wide: 4.3, high: 2.35, iris: 2.6, look: [-0.2, -0.1], inner: -1.0 });
    brow(c, &BROW, 2.1, 1);
    brow(c, &OTHER_BROW, 2.1, 2);
    c.soft(line("M18.6 12.6 Q19.4 11 18.4 9.4", 0.5), "b9 85 58", 0.3, 0.5);
    c.soft(line("M37.2 12.6 Q36.4 11 37.4 9.4", 0.5), "b9 85 58", 0.3, 0.5);
}

fn closed_eyes(c: &mut Canvas) {
    for (cx, q) in [(12.4, 1.0), (43.4, -1.0)] {
        let x = |v: f64| cx + v * q;
        c.soft(oval(cx, 10.0, 5.0, 3.4), "c0 8e 60", 0.7, 0.5);
        c.soft(path(f!("M{} 11.6 Q{} 8.4 {} 8.2 Q{} 8.6 {} 11.2 Q{} 12.9 {} 11.6Z", x(-5.0), x(-4.0), x(0.0), x(4.4), x(5.4), x(0.0), x(-5.0))), "ec cb 9e", 0.35, 0.85);
        c.haze(line(f!("M{} 11.9 Q{} 13.3 {} 11.5", x(-4.6), x(0.0), x(5.0)), 0.75), 1.5, "6e 3a 1c", 0.95);
        c.haze(line(f!("M{} 8.6 Q{} 6.7 {} 8.8", x(-4.0), x(0.0), x(5.0)), 0.6), 2.0, "9a 68 44", 0.8);
        for k in 0..7 {
            let u = -3.6 + f64::from(k) * 1.25;
            c.lay(line(f!("M{} {} l{} .9", x(u), 12.55 - u.abs() * 0.1, q * u * 0.12), 0.16), "4a 1c 0a", 0.75);
        }
    }
    brow(c, &BROW, 2.1, 1);
    brow(c, &OTHER_BROW, 2.1, 2);
}

fn worried_eyes(c: &mut Canvas) {
    for (q, m) in [(1.0, 0.0), (-1.0, 55.9)] {
        let x = |v: f64| if q > 0.0 { v } else { m - v };
        c.soft(line(f!("M{} 5 Q{} 7 {} 8.3", x(19.2), x(18.6), x(16.2)), 1.0), "9a 68 44", 0.35, 0.7);
        eye(c, Eye { at: [x(12.3), 11.2], wide: 4.0, high: 1.9, iris: 2.3, look: [0.1 * q, 0.0], inner: q });
        let points = [[11.9, 4.0], [15.0, 3.5], [18.0, 2.5], [20.9, 1.3]];
        brow(c, &if q > 0.0 { points } else { mirrored(points, m) }, 2.0, 3);
        c.soft(line(f!("M{} 13.4 h{}", x(4.6), 2.4 * q), 0.5), "b9 85 58", 0.2, 0.6);
    }
}

fn startled_eyes(c: &mut Canvas) {
    for (q, m) in [(1.0, 0.0), (-1.0, 55.6)] {
        eye(c, Eye { at: [if q > 0.0 { 12.7 } else { m - 12.7 }, 11.0], wide: 3.7, high: 2.9, iris: 2.5, look: [0.0, 0.0], inner: q });
        let points = [[12.6, 2.4], [16.0, 1.9], [19.0, 1.9], [21.6, 2.4]];
        brow(c, &if q > 0.0 { points } else { mirrored(points, m) }, 2.0, 4);
    }
}

fn furious_eyes(c: &mut Canvas) {
    for (q, m) in [(1.0, 0.0), (-1.0, 55.2)] {
        let x = |v: f64| if q > 0.0 { v } else { m - v };
        eye(c, Eye { at: [x(12.6), 11.1], wide: 4.3, high: 1.95, iris: 2.3, look: [0.2 * q, 0.0], inner: q });
        c.soft(line(f!("M{} 5.6 Q{} 7.2 {} 9.4", x(12.0), x(17.0), x(20.5)), 1.5), "8a 58 36", 0.5, 0.6);
        let points = [[11.4, 4.1], [14.5, 4.8], [18.0, 6.6], [21.8, 8.7]];
        brow(c, &if q > 0.0 { points } else { mirrored(points, m) }, 2.7, 5);
        c.haze(line(f!("M{} 4.6 Q{} 7 {} 9.2", x(24.6), x(25.4), x(24.0)), 0.5), 2.0, "9a 60 38", 0.75);
        c.soft(line(f!("M{} 4.6 Q{} 7 {} 9", x(23.7), x(24.3), x(23.0)), 0.5), "fb e2 c4", 0.2, 0.7);
        c.soft(line(f!("M{} 14.9 Q{} 15.7 {} 14.2", x(10.0), x(13.6), x(17.0)), 0.6), "a0 6a 42", 0.25, 0.7);
    }
}

fn smile(c: &mut Canvas) {
    c.soft(line("M14.3 7.8 Q15 4.3 18 3.3", 0.8), "8a 58 36", 0.3, 0.8);
    c.soft(line("M41.7 7.8 Q41 4.3 38 3.3", 0.8), "8a 58 36", 0.3, 0.8);
    c.soft(path("M18 4 Q28 5 38 4 Q36 11 28 11.2 Q20 11 18 4Z"), "a0 6a 42", 0.55, 0.55);
    let m = c.mask(path("M18.6 3.9 Q20 4.5 22.2 4.4 H33.8 Q36 4.5 37.4 3.9 Q36.2 7.0 33.6 7.5 Q28 7.9 22.4 7.5 Q19.8 7.0 18.6 3.9 Z"));
    c.put(&m, "3a 08 02", 1.0);
    let teeth = c.mask(path("M21.6 4.5 H34.4 Q34.0 5.9 33 6.15 Q28 6.5 23 6.15 Q22 5.9 21.6 4.5 Z"));
    c.put(&teeth, "f6 e6 cc", 1.0);
    c.light(&teeth, 0.6, 0.25);
    for x in [23.3, 25.2, 27.0, 29.0, 30.8, 32.7] {
        c.groove(line(f!("M{x} 4.5 V6.25"), 0.13), 0.45, 0.1);
    }
    let lip = c.soften_px(&c.mask(rect(18.0, 3.0, 20.0, 1.9, 0.0)), 4.0);
    c.shade(|i| 1.0 - 0.45 * m[i] * lip[i]);
    c.put(&both(&c.mask(path("M24.5 7.6 Q28 6.6 31.5 7.6 Q28 8 24.5 7.6Z")), &m), "b4 44 3a", 0.75);
    c.lay(line("M18.4 3.8 Q20 4.4 22.2 4.3 H33.8 Q36 4.4 37.6 3.8", 0.5), "4a 18 04", 0.9);
    c.soft(path("M21.4 7.85 Q28 8.3 34.6 7.85 Q32 9.5 28 9.6 Q24 9.5 21.4 7.85Z"), "f8 dc c0", 0.2, 0.95);
    c.soft(line("M23 8.3 Q28 8.9 33 8.3", 0.35), "ff f2 e2", 0.1, 0.7);
    c.soft(line("M23.6 9.6 Q28 10.5 32.4 9.6", 0.7), "7c 48 26", 0.25, 0.8);
    c.soft(line("M25.4 11.8 Q28 12.3 30.6 11.8", 0.5), "a8 76 4c", 0.3, 0.5);
    c.soft(oval(28.0, 14.0, 2.0, 1.5), "fb e2 c4", 0.55, 0.8);
}

fn closed_mouth(c: &mut Canvas) {
    c.soft(path("M19.4 6.4 Q23 5 28 5.6 Q33 5 36.6 6.4 Q33 7.4 28 7.2 Q23 7.4 19.4 6.4Z"), "a0 6a 42", 0.4, 0.75);
    c.haze(path("M20.2 6.3 Q24 5.9 28 6.3 Q32 5.9 35.8 6.3 Q32 7.1 28 7 Q24 7.1 20.2 6.3Z"), 1.2, "54 24 10", 0.95);
    for (x, d) in [(19.9, -1.0), (36.1, 1.0)] {
        c.soft(line(f!("M{x} 5.4 Q{} 6.4 {} 7.7", x + d * 0.9, x + d * 0.2), 0.5), "9a 68 44", 0.25, 0.7);
    }
    c.soft(path("M23 7.4 Q28 7.8 33 7.4 Q31 9 28 9 Q25 9 23 7.4Z"), "f8 dc c0", 0.25, 0.95);
    c.soft(line("M25.2 9.5 Q28 10.2 30.8 9.5", 0.9), "9a 68 44", 0.3, 0.8);
    c.soft(oval(28.0, 13.4, 2.4, 1.7), "fb e2 c4", 0.55, 0.85);
}

fn sad_mouth(c: &mut Canvas) {
    c.soft(path("M19 9 Q21 3.4 28 3.2 Q35 3.4 37 9 Q34 6.6 28 6.4 Q22 6.6 19 9Z"), "a0 6a 42", 0.5, 0.6);
    c.haze(path("M19.6 8.3 Q22 4.4 28 4.3 Q34 4.4 36.4 8.3 Q33.4 6.5 28 6.3 Q22.6 6.5 19.6 8.3Z"), 1.0, "34 08 02", 0.97);
    c.lay(path("M24 4.75 Q28 4.3 32 4.75 Q28 5.5 24 4.75Z"), "f0 dc c0", 0.85);
    c.soft(line("M23 7.4 Q28 6.8 33 7.4", 0.7), "f4 d6 b2", 0.2, 0.9);
    c.soft(path("M24.4 8.8 Q28 7.9 31.6 8.8 Q30.6 10.6 28 10.6 Q25.4 10.6 24.4 8.8Z"), "a0 6a 42", 0.35, 0.75);
    c.soft(oval(28.0, 13.0, 2.2, 1.7), "fb e2 c4", 0.55, 0.85);
}

fn open_mouth(c: &mut Canvas) {
    let lips = "M22.4 6.4 Q22.4 3.3 25.4 3.2 H30.6 Q33.6 3.3 33.6 6.4 Q33.2 9 28 9.1 Q22.8 9 22.4 6.4Z";
    c.soft(oval(28.0, 6.2, 6.9, 4.0), "a0 6a 42", 0.5, 0.65);
    let m = c.mask(path(lips));
    c.put(&m, "2e 06 02", 1.0);
    let tongue = c.soften_px(&both(&c.mask(path("M24.6 8.6 Q28 6.4 31.4 8.6 Q28 9.4 24.6 8.6Z")), &m), 2.0);
    c.put(&tongue, "9c 3a 30", 0.9);
    c.put(&both(&c.mask(path("M24.6 3.3 H31.4 Q31 4.3 28 4.4 Q25 4.3 24.6 3.3Z")), &m), "ec d8 bc", 0.85);
    c.haze(line(lips, 0.5), 1.0, "5c 24 10", 0.8);
    c.soft(path("M23.4 9.5 Q28 10.2 32.6 9.5 Q31 11.3 28 11.3 Q25 11.3 23.4 9.5Z"), "f8 dc c0", 0.25, 0.95);
    c.soft(line("M26 12.6 Q28 13 30 12.6", 0.7), "9a 68 44", 0.3, 0.7);
    c.soft(oval(28.0, 14.6, 2.0, 1.2), "fb e2 c4", 0.5, 0.85);
}

fn gnashing_mouth(c: &mut Canvas) {
    let lips = "M18.7 6.3 Q18.6 3.6 21.4 3.5 H34.6 Q37.4 3.6 37.3 6.3 Q37 8.9 33.6 9.2 H22.4 Q19 8.9 18.7 6.3Z";
    c.soft(path(lips), "a0 6a 42", 0.9, 0.8);
    c.lay(path(lips), "34 08 02", 1.0);
    let teeth = c.mask(path("M20.6 6.3 Q20.8 4.4 22.6 4.3 H33.4 Q35.2 4.4 35.4 6.3 Q35 8.2 33 8.4 H23 Q21 8.2 20.6 6.3Z"));
    c.put(&teeth, "f6 e8 d0", 1.0);
    c.light(&teeth, 0.7, 0.25);
    let gaps = [22.4, 24.4, 26.3, 28.1, 29.9, 31.7, 33.6].map(|x| line(f!("M{x} 4.3 V8.4"), 0.15));
    c.groove(all(gaps.into_iter().chain([line("M20.8 6.4 Q28 6.7 35.2 6.4", 0.3)])), 0.6, 0.1);
    c.soft(line("M21 10 Q28 11.2 35 10", 1.0), "f4 d6 b2", 0.25, 0.9);
    for (x, d) in [(17.6, 1.0), (38.4, -1.0)] {
        c.haze(line(f!("M{x} 4 Q{} 7.4 {} 10.4", x - 1.2 * d, x + 0.3 * d), 0.5), 2.0, "8a 58 36", 0.7);
        c.soft(line(f!("M{} 9.8 Q{} 12.6 {} 13", x - 1.6 * d, x - 0.4 * d, x + 2.4 * d), 0.6), "a0 6a 42", 0.25, 0.6);
    }
    c.soft(line("M25.6 12.4 Q28 12.9 30.4 12.4", 0.8), "9a 60 38", 0.3, 0.75);
    c.soft(oval(28.0, 14.2, 2.0, 1.2), "fb e2 c4", 0.5, 0.85);
}

/// A black woollen mask with holes.
fn mask(c: &mut Canvas, holes: &[&str]) {
    let holes: Body = holes.iter().map(|d| path(d)).collect();
    let wool = c.mask(all([rect(0.0, 0.0, 56.0, 21.0, 0.0)].into_iter().chain(holes.iter().map(|hole| hole.clone().hole()))));
    let threads = c.weave(0.5, 31, 1.6);
    c.shadow(&wool, [0.3, 0.8, 0.9], 0.6);
    let around = |width: f64| -> Body { holes.iter().map(|hole| hole.around(width)).collect() };
    c.haze(around(1.5), 2.0, "5a 2c 10", 0.9);
    c.put(&wool, "0a 0a 0a", 1.0);
    for (i, colour) in c.im.iter_mut().enumerate() {
        *colour = colour.map(|v| v + wool[i] * (threads[i] - 0.55).clamp(0.0, 1.0) * 14.0);
    }
    c.lay(around(0.9), "4a 26 0e", 0.85);
    c.lay(around(0.25).into_iter().map(|hole| hole.dashed(0.5, 0.4)).collect::<Body>(), "a8 78 48", 0.6);
}

/// Picture `n`: 0 to 6 eyes, 7 to 13 mouths.
pub fn face(n: usize, o: &Picture, s: usize) -> Option<Drawn> {
    let eyes_behind_mask = ["M19.5 7.6 V15.4 Q17.5 17.6 12 17.6 Q4.6 17.2 4.5 12 Q4.6 6.5 12 6.1 Q17.5 6.2 19.5 7.6Z", "M36.1 7.6 V15.4 Q38 17.6 43.6 17.6 Q51 17.2 51.1 12 Q51 6.5 43.6 6.1 Q38 6.2 36.1 7.6Z"];
    let mouth_behind_mask = ["M14.5 1 H41.5 Q42.4 1.2 42.4 3 L42 8.4 Q40 11.4 34.4 15.2 H21.6 Q16 11.4 13.6 8.4 L13.4 3 Q13.4 1.2 14.5 1Z"];
    let (seed, red) = match n {
        0..=6 => (5, [[9.8, 18.4, 4.9, 2.7], [46.4, 18.4, 4.9, 2.7]]),
        7 | 8 | 12 | 13 => (6, [[8.6, 0.2, 5.2, 3.6], [47.4, 0.2, 5.2, 3.6]]),
        9..=11 => (5, [[8.6, 0.2, 5.2, 3.6], [47.4, 0.2, 5.2, 3.6]]),
        _ => return None,
    };
    let (draw, width, strength): (fn(&mut Canvas), f64, f32) = match n {
        0 => (calm_eyes, 1.2, 0.75),
        1 => (closed_eyes, 1.2, 0.75),
        2 => (worried_eyes, 1.2, 0.75),
        3 => (startled_eyes, 0.9, 1.0),
        4 => (furious_eyes, 1.2, 0.75),
        5 => (calm_eyes, 1.2, 0.9),
        6 => (closed_eyes, 1.2, 0.9),
        7 => (smile, 1.2, 0.75),
        8 => (closed_mouth, 1.2, 0.75),
        9 => (sad_mouth, 1.2, 0.75),
        10 => (open_mouth, 1.2, 0.75),
        11 => (gnashing_mouth, 1.1, 0.95),
        12 => (smile, 1.2, 0.9),
        _ => (closed_mouth, 1.2, 0.9),
    };
    let base: Rgb = hex(SKIN);
    let mut c = Canvas::skin(o, n, s, base, seed, false);
    cheeks(&mut c, red);
    draw(&mut c);
    match n {
        5 | 6 => mask(&mut c, &eyes_behind_mask),
        12 | 13 => mask(&mut c, &mouth_behind_mask),
        _ => {}
    }
    let solid = vec![1.0; c.im.len()];
    Some(c.done_as(solid, Finish { width, strength, ..FINISH }, FAR))
}
