//! The cut of the uniforms: where every seam, pocket, strap and button lies. All numbers here were read by eye from the original pictures; they
//! are kept in this file and in `hats.rs` and `faces.rs`, and nowhere else. The colours come from the player's own files.
//! The reference in Python is `tools/tailor.py`; the order is the same.

use crate::canvas::{Canvas, Drawn, FINISH, Finish, Ink, LAY, Lay, Mat, Picture, Rgb, all, at_least, by, hex, mean, more};
use crate::shapes::{Shape, dot, leaf, line, oval, path, rect, ring};
use Mat::{Cloth, Leather, Metal, Plain, Web, Weby};

/// A text with places filled in.
macro_rules! f {
    ($($part:tt)*) => { &format!($($part)*) };
}
pub(crate) use f;

type At = (i32, i32);

/// As it is written with so many digits: so the reference and this draw the same.
pub(crate) fn short(v: f64, digits: usize) -> f64 {
    format!("{v:.digits$}").parse().unwrap_or(v)
}

/// Thread that can be seen on this colour.
fn thread(colour: Rgb) -> Rgb {
    if mean(colour) < 200.0 { more(colour, 1.35, 20.0) } else { by(colour, 0.8) }
}

const SKIN: Finish = Finish { width: 1.1, strength: 0.8, ..FINISH };
const HALF: Finish = Finish { width: 0.9, strength: 0.5, ..FINISH };
const RAW: Finish = Finish { is_raw: true, ..FINISH };

fn ink(at: impl Into<Ink>) -> Option<Ink> {
    Some(at.into())
}

fn collar(c: &mut Canvas, dark: At) {
    let own = if c.n == 85 { c.at(1, 1) } else { c.at(3, 2) };
    for d in ["M11.4 -1 H19.6 L12.4 7.7 Q11.6 6 11.4 4 Z", "M28.6 -1 H20.4 L27.6 7.7 Q28.4 6 28.6 4 Z"] {
        c.on(path(d), by(own, 1.05), Lay { edge: ink(dark), rim: 0.9, up: 2.6, sh: [0.3, 0.7, 0.6], amount: 0.3, ..LAY });
    }
    for d in ["M19.55 0 L12.3 7.6", "M20.45 0 L27.7 7.6"] {
        c.groove(line(d, 0.42), 0.42, 0.2);
    }
    c.seam("M18.2 0 L12.55 5.9");
    c.seam("M21.8 0 L27.45 5.9");
}

/// The row of buttons: one side of the coat lies on the other.
fn placket(c: &mut Canvas, dark: At, end: f64) {
    let (over, near) = (c.mask(rect(18.4, 1.5, 22.0, 40.0, 0.0)), c.mask(rect(15.0, 1.5, 6.0, end - 1.4, 0.0)));
    let m: Vec<f32> = over.iter().zip(near).map(|(a, b)| a * b).collect();
    c.shadow(&m, [-0.35, 0.1, 0.5], 0.4);
    c.lay(line(f!("M18.4 2.2 V{end}"), 0.75), dark, 0.8);
    c.groove(line(f!("M18.45 2.2 V{end}"), 0.4), 0.5, 0.3);
    c.seam_wide(f!("M19.15 3 V{end}"), 0.13);
}

fn pocket(c: &mut Canvas, x: f64, edge: At, h: f64, own: At) {
    let own = c.at(own.0, own.1);
    c.on(rect(x, 13.0, 10.8, h - 1.4, 1.1), own, Lay { edge: ink(edge), up: 2.2, amount: 0.3, ..LAY });
    c.groove(rect(x + 4.9, 15.0, 1.0, h - 3.4, 0.0), 0.28, 0.3);
    c.seam(f!("M{} 15.5 V{} Q{} {} {} {} H{} Q{} {} {} {} V15.5", x + 0.75, h + 10.0, x + 0.8, h + 10.9, x + 1.6, h + 10.9, x + 9.2, x + 10.0, h + 10.9, x + 10.05, h + 10.0));
    c.on(path(f!("M{} 11.4 H{} V15.2 Q{} 15.5 {} 16.5 Q{} 15.5 {} 15.2 Z", x - 0.1, x + 10.9, x + 8.2, x + 5.4, x + 2.6, x - 0.1)), by(own, 1.06), Lay { edge: ink(edge), up: 2.0, shadow: 0.55, ..LAY });
    c.seam(f!("M{} 14.6 Q{} 15 {} 15.8 Q{} 15 {} 14.6", x + 0.6, x + 3.0, x + 5.4, x + 7.8, x + 10.2));
}

fn folds(c: &mut Canvas) {
    c.crease(&["M12.5 9 Q15 12 17.5 11", "M13 24 Q15.5 23 18 24.6", "M21.5 13 Q23 14.5 24 14", "M1 9 Q3.5 10.5 6.5 9.5", "M33 9.5 Q36 10.6 39.5 9.4", "M36.5 20 Q38 22 40 21.5", "M0 22.5 Q2 23 4 22.2"], 0.15, 0.7);
}

fn folds_behind(c: &mut Canvas) {
    c.crease(&["M4 12 Q9 15 16 12.5", "M36 12 Q31 15 24 12.5", "M3 20 Q8 22 15.5 20", "M37 20.5 Q32 22.5 24.5 20", "M6 25 Q11 24 16 25.3", "M34 25 Q29 24 24.4 25.3", "M15.5 4.5 Q20 6.5 24.5 4.5"], 0.15, 0.7);
}

fn belt_between(c: &mut Canvas, [x0, x1]: [f64; 2], y: f64, h: f64, colour: At, edge: At, mat: Mat) {
    c.on(rect(x0, y, x1 - x0, h, 0.3), colour, Lay { mat, edge: ink(edge), up: 3.8, ..LAY });
    let thread = thread(c.at(colour.0, colour.1));
    c.seam_in(f!("M{x0} {} H{x1}", y + 0.8), thread);
    c.seam_in(f!("M{x0} {} H{x1}", y + h - 0.8), thread);
}

fn belt(c: &mut Canvas, y: f64, h: f64, colour: At, edge: At, mat: Mat) {
    let end = c.w + 2.0;
    belt_between(c, [-2.0, end], y, h, colour, edge, mat);
}

/// From `y0` to `y1`, with a round end or going on.
fn brace(c: &mut Canvas, x: f64, w: f64, [y0, y1]: [f64; 2], colour: At, edge: At, mat: Mat, has_end: bool) {
    let body = if has_end {
        path(f!("M{x} {y0} H{} V{} Q{} {y1} {} {y1} Q{} {y1} {x} {} Z", x + w, y1 - 1.9, x + w - 0.15, x + w / 2.0, x + 0.15, y1 - 1.9))
    } else {
        rect(x, y0, w, y1 - y0, 0.0)
    };
    c.on(body, colour, Lay { mat, edge: ink(edge), up: 4.2, size: 0.45, ..LAY });
    let thread = thread(c.at(colour.0, colour.1));
    for dx in [0.55, w - 0.55] {
        c.seam_in(f!("M{} {} V{}", x + dx, y0.max(0.0), if has_end { y1 - 2.2 } else { y1 }), thread);
    }
}

fn neck(c: &mut Canvas, at: At) {
    let colour = by(c.at(at.0, at.1), 1.1);
    c.on(path("M12.8 -1 H27.8 Q27.2 1.9 26.4 2 H14.2 Q13.4 1.9 12.8 -1 Z"), colour, Lay { up: 1.5, amount: 0.4, ..LAY });
}

fn front_of_legionnaire(c: &mut Canvas) {
    folds(c);
    placket(c, (18, 10), 26.0);
    collar(c, (12, 7));
    for y in [4.1, 11.6, 19.6] {
        c.button(20.1, y, 1.28, (19, 3), true);
    }
    for x in [4.6, 24.6] {
        pocket(c, x, (7, 2), 11.0, (3, 24));
    }
    belt(c, 26.6, 4.8, (2, 28), (7, 2), Weby);
    c.on(path("M-1 26.9 H25.2 Q26.7 27.4 26.7 28.9 Q26.7 30.5 25.2 31 H-1 Z"), (2, 28), Lay { mat: Weby, shadow: 0.0, up: 0.5, ..LAY });
    c.groove(line("M25.2 26.9 Q26.7 27.4 26.7 28.9 Q26.7 30.5 25.2 31", 0.35), 0.5, 0.2);
    for x in [14.6, 22.4, 24.3] {
        c.lay(dot(x, 29.0, 0.36), by(c.at(12, 7), 0.6), 0.9);
    }
    c.buckle([16.1, 26.3, 4.9, 5.3], by(c.at(7, 2), 1.25), 0.85, true);
    for x in [7.55, 27.55] {
        brace(c, x, 4.0, [-1.0, 29.0], (9, 5), (7, 2), Web, true);
        c.groove(line(f!("M{} 11.5 H{}", x + 1.35, x + 2.65), 0.55), 0.6, 0.2);
        c.buckle([x - 0.3, 18.9, 4.6, 3.5], by(c.at(9, 19), 1.12), 0.85, true);
    }
}

fn front_with_leather(c: &mut Canvas) {
    let is_heavy = c.n == 43;
    folds(c);
    placket(c, (18, 10), 26.0);
    collar(c, if is_heavy { (13, 6) } else { (12, 7) });
    for y in [4.1, 11.6, 19.6] {
        if is_heavy { c.button(20.1, y, 1.28, (19, 3), true) } else { c.metal(20.1, y - 0.6, 1.35, (19, 3)) }
    }
    for x in [4.6, 24.6] {
        pocket(c, x, (4, 14), 11.0, (2, 2));
    }
    belt(c, 26.6, 4.8, (2, 28), (2, 31), Leather);
    for x in [7.9, 28.9] {
        brace(c, x, 3.2, [-1.0, 29.4], (9, 5), (7, 2), Leather, true);
        if is_heavy {
            for y in [17.5, 19.5, 21.5, 23.5] {
                c.lay(dot(x + 1.6, y, 0.36), by(c.at(7, 2), 0.6), 0.95);
                c.lay(ring(x + 1.6, y, 0.52, 0.52, 0.13), more(c.at(9, 5), 1.5, 20.0), 0.5);
            }
        } else {
            // Two cartridge pouches on each side.
            for px in [x - 2.4, x + 1.5] {
                c.on(rect(px, 19.4, 4.1, 8.4, 0.6), (7, 26), Lay { mat: Leather, edge: ink((5, 20)), rim: 1.0, up: 4.5, ..LAY });
                c.on(path(f!("M{} 19.2 H{} V23 Q{} 24.4 {} 23 Z", px - 0.1, px + 4.2, px + 2.05, px - 0.1)), by(c.at(7, 26), 1.15), Lay { mat: Leather, edge: ink((5, 20)), rim: 0.7, up: 1.5, ..LAY });
                c.metal(px + 2.05, 23.2, 0.55, (19, 2));
                c.seam_in(f!("M{} 27.2 H{}", px + 0.4, px + 3.7), [120.0, 120.0, 116.0]);
            }
        }
    }
    c.buckle([17.1, 26.1, 4.9, 5.8], if is_heavy { (17, 27) } else { (17, 28) }, 0.85, true);
}

fn front_of_leader(c: &mut Canvas) {
    folds(c);
    placket(c, (18, 14), 26.0);
    collar(c, (12, 7));
    for x in [4.6, 24.6] {
        pocket(c, x, (4, 14), 11.0, (2, 2));
        let middle = x + 5.4;
        c.metal(if middle < 15.0 { middle - 0.2 } else { middle + 0.3 }, 18.2, 1.15, (30, 18));
    }
    for y in [3.0, 11.0, 20.0] {
        c.metal(20.0, y, 1.25, (20, 20));
    }
    for x in 26..35 {
        c.on(rect(f64::from(x) + 0.04, 8.9, 0.94, 1.25, 0.1), (x, 9), Lay { mat: Plain, size: 0.2, amount: 0.25, shadow: 0.25, up: 0.8, ..LAY });
    }
    belt(c, 26.5, 4.9, (2, 28), (2, 31), Leather);
    let d = "M35 -2 L6.2 26.6";
    c.haze(line(d, 3.0), 1.2, (31, 1), 0.85);
    c.on(line(d, 1.9), (32, 1), Lay { mat: Leather, up: 4.0, ..LAY });
    c.seam_in("M34.6 -2.2 L5.9 26.3", more(c.at(32, 1), 1.5, 20.0));
    for x in [11.9, 23.5, 26.5] {
        c.lay(dot(x, 29.0, 0.42), by(c.at(2, 31), 0.7), 0.95);
    }
    c.buckle([14.1, 25.9, 1.2, 6.2], (14, 29), 0.3, false);
    c.buckle([16.9, 25.9, 5.1, 6.2], (17, 29), 0.85, true);
    c.seam("M0 36.3 H40");
}

fn front_of_medic(c: &mut Canvas) {
    folds(c);
    placket(c, (18, 8), 26.0);
    collar(c, (12, 7));
    for y in [4.1, 11.6] {
        c.button(20.1, y, 1.28, (19, 3), true);
    }
    for x in [4.6, 24.6] {
        pocket(c, x, (4, 14), 11.0, (2, 24));
    }
    let strap = Lay { mat: Web, edge: ink(by(c.at(7, 3), 0.75)), rim: 1.0, up: 3.5, ..LAY };
    c.on(path("M28.6 -1 H33 Q32.4 9 28.3 20.2 Q26 21.6 24 20 Q27.8 9 28.6 -1Z"), (30, 2), strap);
    c.on(path("M7 -1 H11.2 Q12 10 16 19.6 Q14.6 21.6 12.8 20.6 Q7.8 11 7 -1Z"), (9, 2), strap);
    let white = c.at(5, 1);
    let scarf = Lay { edge: ink(by(white, 0.62)), rim: 1.0, up: 4.0, ..LAY };
    c.on(path("M4 -1 H7.2 Q7.6 12 15.6 26 H12.6 Q4.2 14 4 -1Z"), by(white, 0.97), scarf);
    c.on(path("M14.6 6.4 Q16.4 12 25.4 26.4 H15 L13 14 Q12.4 9 14.6 6.4Z"), by(white, 0.98), scarf);
    dark_folds(c, &["M5.4 2 Q6.4 13 13.6 25.4", "M14.6 9 Q16 16 20.6 25.6", "M15.6 20 Q17 23 18.4 25.8"], 0.16);
    belt(c, 27.0, 4.0, (2, 29), (2, 31), Weby);
    c.buckle([16.9, 25.9, 5.1, 6.2], (17, 29), 0.85, true);
    c.lay(line("M18.4 32 V37", 0.7), (18, 33), 0.85);
    c.seam("M0 35.6 H40");
}

fn dark_folds(c: &mut Canvas, lines: &[&str], deep: f32) {
    for d in lines {
        let m = c.soften_px(&c.mask(line(d, 0.5)), 2.5);
        c.shade(|i| 1.0 - deep * m[i]);
    }
}

fn front_of_engineer(c: &mut Canvas) {
    let is_sapper = c.n == 81;
    folds(c);
    placket(c, (18, 8), 24.0);
    collar(c, (12, 7));
    for y in if is_sapper { [4.1, 11.6, 27.6] } else { [4.1, 11.6, 19.6] } {
        c.button(20.1, y, 1.28, (19, 3), true);
    }
    if is_sapper {
        for x in [4.6, 24.6] {
            pocket(c, x, (4, 14), 8.0, (20, 14));
        }
        belt(c, 19.0, 3.9, (2, 20), (2, 18), Weby);
        for x in [15.2, 23.5, 26.5, 9.5, 34.5] {
            c.lay(dot(x, 20.9, 0.38), by(c.at(2, 18), 0.6), 0.95);
        }
        for x in [7.7, 28.9] {
            brace(c, x, 3.4, [-1.0, 23.2], (9, 10), (7, 4), Web, true);
            c.buckle([x - 0.5, 6.9, 4.4, 1.6], by(c.at(7, 8), 1.3), 0.45, false);
            c.lay(dot(x + 1.7, 20.9, 0.38), by(c.at(2, 18), 0.6), 0.95);
        }
        c.buckle([16.9, 17.9, 5.1, 5.2], (17, 21), 0.85, true);
        for x in [2.5, 5.5, 34.5, 37.5] {
            c.groove(line(f!("M{x} 25 V31"), 0.35), 0.4, 0.3);
        }
        c.seam("M0 30.9 H40");
    } else {
        for x in [7.6, 24.4] {
            pocket(c, x, (5, 15), 11.0, (20, 16));
            let middle = x + 5.4;
            c.button(if middle < 20.0 { middle - 2.6 } else { middle - 0.2 }, 17.4, 1.1, (10, 16), true);
        }
        for d in ["M8.6 -1.5 Q7.6 13 -2 28.5", "M31.4 -1.5 Q32.4 13 42 28.5"] {
            c.haze(line(d, 5.0), 1.2, by(c.at(8, 4), 0.6), 0.8);
            c.on(line(d, 3.4), (8, 3), Lay { mat: Web, up: 4.2, ..LAY });
        }
        for (x, w) in [(5.4, 5.6), (13.4, 12.6), (29.4, 5.6)] {
            c.on(rect(x, 24.5, w, 4.0, 0.6), (8, 26), Lay { mat: Weby, edge: ink((5, 24)), up: 3.8, ..LAY });
        }
        c.buckle([16.9, 23.9, 5.1, 5.2], (17, 27), 0.85, true);
    }
}

fn back_of_legionnaire(c: &mut Canvas) {
    let edge = (2, 26);
    folds_behind(c);
    c.groove(line("M20 11 V27", 0.4), 0.3, 0.2);
    neck(c, (20, 0));
    belt(c, 26.6, 4.8, (2, 28), edge, Weby);
    let crossed = ["M5.9 -1.5 L19.6 10.6", "M34.1 -1.5 L20.4 10.6"];
    for d in crossed {
        c.haze(line(d, 5.1), 1.2, edge, 0.8);
    }
    for d in crossed {
        c.on(line(d, 3.7), (20, 20), Lay { mat: Web, up: 4.2, size: 0.45, ..LAY });
    }
    let thread = more(c.at(20, 20), 1.35, 20.0);
    for d in ["M5.05 -0.6 L18.9 11.6", "M6.7 -2.4 L20.3 9.6", "M34.95 -0.6 L21.1 11.6", "M33.3 -2.4 L19.7 9.6"] {
        c.seam_in(d, thread);
    }
    brace(c, 18.2, 3.6, [9.0, 29.9], (20, 20), edge, Web, true);
    c.on(path("M17.2 8.6 L20 6.4 L22.8 8.6 L22.5 12.2 Q20 13.6 17.5 12.2 Z"), by(c.at(20, 20), 0.93), Lay { mat: Leather, edge: ink(edge), rim: 0.9, up: 2.4, ..LAY });
    c.seam_in("M17.8 9 L20 7.2 L22.2 9 L21.95 11.8 Q20 12.8 18.05 11.8 Z", thread);
}

fn back_with_leather(c: &mut Canvas) {
    folds_behind(c);
    c.groove(line("M20 2 V26", 0.4), 0.3, 0.2);
    belt(c, 26.6, 4.8, (2, 28), (2, 31), Leather);
    for x in [7.8, 28.8] {
        brace(c, x, 3.3, [-1.0, if c.n == 44 { 27.4 } else { 29.4 }], (9, 5), (7, 2), Leather, true);
    }
}

fn back_of_leader(c: &mut Canvas) {
    folds_behind(c);
    neck(c, (20, 0));
    c.lay(line("M20.4 2 V26", 0.6), (20, 12), 0.8);
    c.seam("M21.1 2 V26");
    belt(c, 26.5, 4.9, (2, 28), (2, 31), Leather);
    let d = "M5.2 -2 L33.3 27.2";
    c.haze(line(d, 3.0), 1.2, (6, 1), 0.85);
    c.on(line(d, 1.9), (7, 1), Lay { mat: Leather, up: 4.0, ..LAY });
    c.seam_in("M5.6 -2.2 L33.7 27", more(c.at(7, 1), 1.5, 20.0));
    c.seam("M0 36.3 H40");
}

fn back_of_medic(c: &mut Canvas) {
    folds_behind(c);
    let white = c.at(30, 2);
    c.on(path("M28.2 -1 H36.2 Q36.4 15 24 27.5 H12.6 Q28 14 28.2 -1Z"), by(white, 0.97), Lay { edge: ink(by(white, 0.6)), rim: 1.0, up: 4.0, ..LAY });
    dark_folds(c, &["M30.4 0 Q30.4 14 16.4 26.6", "M33.6 0 Q33.4 15 20.6 26.8"], 0.15);
    belt(c, 27.9, 4.2, (2, 29), (2, 27), Weby);
    c.seam("M0 35.6 H40");
}

fn back_of_engineer(c: &mut Canvas) {
    let is_sniper = c.n == 86;
    folds_behind(c);
    if is_sniper { neck(c, (20, 0)) } else { c.groove(line("M12 .6 H28", 0.5), 0.3, 0.3) }
    belt(c, 19.0, if is_sniper { 3.4 } else { 3.9 }, (2, 20), (2, 18), Weby);
    for x in [7.8, 28.8] {
        brace(c, x, 3.4, [-1.0, if is_sniper { 18.6 } else { 23.2 }], (9, 8), (7, 4), Web, !is_sniper);
    }
    if !is_sniper {
        for x in [2.5, 5.5, 34.5, 37.5] {
            c.groove(line(f!("M{x} 25 V31"), 0.35), 0.4, 0.3);
        }
    }
    c.seam("M0 30.9 H40");
}

/// Where the colours of a knapsack are.
struct Sack {
    main: At,
    low: At,
    dark: At,
    line: At,
    lit: At,
    mat: Mat,
    gold: At,
}

/// 24 points wide, from `x0` on; its flap `y` lower than usual.
fn sack(c: &mut Canvas, x0: f64, of: &Sack, y: f64, b: f64) {
    const W: f64 = 24.0;
    let x = |v: f64| x0 + v;
    let (main, low, lit) = (c.at(of.main.0, of.main.1), c.at(of.low.0, of.low.1), c.at(of.lit.0, of.lit.1));
    let (mat, thread) = (of.mat, more(main, 1.4, 30.0));
    c.on(path(f!("M{} -1 H{} V{} Q{} {b} {} {b} H{} Q{} {b} {} {} Z", x(1.0), x(W - 1.0), b - 2.2, x(W - 1.2), x(W - 3.0), x(3.0), x(1.2), x(1.0), b - 2.2)), of.low, Lay { mat, edge: ink(of.dark), rim: 0.8, size: 1.3, up: 3.0, ..LAY });
    c.on(path(f!("M{} {} H{} V{} Q{} {} {} {} H{} Q{} {} {} {} Z", x(2.2), y + 12.5, x(W - 2.2), b - 3.0, x(W - 3.0), b - 1.2, x(W - 5.0), b - 1.1, x(5.0), x(3.0), b - 1.2, x(2.2), b - 3.0)), by(low, 1.05), Lay { mat, size: 1.1, amount: 0.3, up: 2.6, ..LAY });
    let flap = std::array::from_fn(|i| (main[i] + lit[i]) / 2.0);
    c.on(path(f!("M{} -1 H{} V{} Q{} {} {} {} Q{} {} {} {} Z", x(0.9), x(W - 0.9), y + 10.4, x(W * 0.75), y + 11.9, x(W / 2.0), y + 12.1, x(W * 0.25), y + 11.9, x(0.9), y + 10.4)), flap, Lay { mat, edge: ink(of.line), rim: 1.1, size: 1.3, amount: 0.3, shadow: 0.6, sh: [0.2, 0.9, 0.9], up: 3.4 });
    let glow = c.soften_px(&c.mask(path(f!("M{} 1.2 H{} Q{} 5.5 {} 6.3 Q{} 5.5 {} 1.2 Z", x(5.0), x(W - 5.0), x(W - 7.0), x(W / 2.0), x(7.0), x(5.0)))), 9.0);
    c.shade(|i| 1.0 + 0.13 * glow[i]);
    c.groove(line(f!("M{} {} Q{} {} {} {} Q{} {} {} {}", x(0.9), y + 11.2, x(W * 0.25), y + 12.4, x(W / 2.0), y + 12.5, x(W * 0.75), y + 12.4, x(W - 0.9), y + 11.2), 0.5), 0.6, 0.2);
    c.seam_as(f!("M{} {} Q{} {} {} {} Q{} {} {} {}", x(1.6), y + 9.7, x(W * 0.25), y + 11.1, x(W / 2.0), y + 11.3, x(W * 0.75), y + 11.1, x(W - 1.6), y + 9.7), thread, 0.15, 0.65);
    c.seam_as(f!("M{} {} V{} Q{} {} {} {} H{} Q{} {} {} {} V{}", x(3.0), y + 13.6, b - 3.4, x(3.6), b - 2.0, x(5.4), b - 1.9, x(W - 5.4), x(W - 3.6), b - 2.0, x(W - 3.0), b - 3.4, y + 13.6), thread, 0.14, 0.55);
    c.crease(&[f!("M{} {} Q{} {} {} {}", x(8.5), y + 14.6, x(12.0), y + 16.0, x(15.5), y + 14.6), f!("M{} {} Q{} {} {} {}", x(6.0), y + 20.2, x(12.0), y + 21.4, x(18.0), y + 20.2)], 0.18, 0.7);
    for v in [6.0, 18.0] {
        c.on(path(f!("M{} -1 H{} V{} Q{} {} {} {} Q{} {} {} {} Z", x(v - 1.25), x(v + 1.25), y + 17.0, x(v + 1.1), y + 18.6, x(v), y + 18.7, x(v - 1.1), y + 18.6, x(v - 1.25), y + 17.0)), by(main, 0.86), Lay { mat, edge: ink(of.line), rim: 0.9, up: 3.0, size: 0.4, amount: 0.42, ..LAY });
        for dx in [-0.85, 0.85] {
            c.seam_as(f!("M{} 0 V{}", x(v + dx), y + 16.8), thread, 0.11, 0.45);
        }
        for q in [15.2, 16.6] {
            c.lay(oval(x(v), y + q, 0.25, 0.3), by(c.at(of.dark.0, of.dark.1), 0.3), 0.85);
        }
        c.buckle([x(v - 2.0), y + 9.7, 4.0, 4.3], of.gold, 0.85, true);
    }
}

/// The saboteur's: a board with two straps and a steel rod under the sack.
fn tools(c: &mut Canvas, x0: f64) {
    let x = |v: f64| x0 + v;
    let at = |v: f64| x(v) as i32;
    c.on(rect(x(0.2), 24.2, 23.6, 6.2, 0.7), by(c.at(at(2.0), 24), 1.15), Lay { mat: Leather, up: 3.0, ..LAY });
    c.on(rect(x(1.0), 27.1, 22.0, 2.2, 1.1), (at(13.0), 28), Lay { mat: Metal, size: 1.0, amount: 0.7, up: 2.6, ..LAY });
    c.lay(line(f!("M{} 27.7 H{}", x(2.0), x(22.0)), 0.25), [235.0, 235.0, 230.0], 0.5);
    for v in [7.0, 17.6] {
        c.on(rect(x(v - 0.95), 23.6, 1.9, 7.6, 0.2), (at(if v < 10.0 { 7.0 } else { 17.0 }), 25), Lay { mat: Web, edge: ink((at(4.0), 24)), rim: 0.7, up: 2.2, ..LAY });
        c.buckle([x(v - 1.2), 25.2, 2.4, 1.8], (at(5.0), 12), 0.45, false);
    }
}

fn leather_sack(c: &mut Canvas) {
    sack(c, 0.0, &Sack { main: (12, 8), low: (14, 18), dark: (0, 10), line: (12, 11), lit: (12, 2), mat: Leather, gold: (4, 11) }, 0.0, 23.6);
    // A rolled blanket.
    c.on(rect(0.4, 23.9, 23.2, 6.6, 2.6), (12, 26), Lay { size: 2.6, amount: 0.5, up: 5.0, ..LAY });
    c.groove(line("M1.5 26.9 H22.5", 0.3), 0.3, 0.2);
    for x in [5.1, 18.9] {
        c.on(path(f!("M{} 23.2 Q{} 27 {} 31.2 H{} Q{} 27 {} 23.2 Z", x - 0.9, x - 0.5, x - 0.9, x + 0.9, x + 1.3, x + 0.9)), by(c.at(4, 26), 1.3), Lay { mat: Leather, size: 0.4, amount: 0.5, up: 1.6, ..LAY });
        c.seam_in(f!("M{x} 23.6 Q{} 27 {x} 31", x + 0.3), more(c.at(12, 8), 1.4, 30.0));
    }
}

fn pouches(c: &mut Canvas) {
    let thread = more(c.at(3, 8), 1.4, 30.0);
    for (y, h, own) in [(0.5, 10.3, (3, 3)), (12.6, 9.8, (4, 18)), (24.0, 6.2, (3, 26))] {
        c.on(rect(0.8, y, 6.2, h, 0.9), own, Lay { mat: Leather, edge: ink((3, 11)), rim: 0.9, size: 0.9, up: 3.5, ..LAY });
        c.seam_in(f!("M1.5 {} H6.3 V{} H1.5 Z", y + 0.8, y + h - 0.8), thread);
    }
}

fn side_of_tools(c: &mut Canvas) {
    for (y, h, own) in [(1.8, 9.6, (2, 10)), (12.9, 10.6, (3, 20))] {
        c.on(rect(0.8, y, 6.3, h, 0.8), own, Lay { edge: ink((0, 5)), rim: 0.9, size: 0.9, up: 3.5, ..LAY });
    }
    for (y, h, own) in [(3.0, 6.2, (3, 6)), (14.0, 2.6, (3, 15))] {
        c.on(rect(2.2, y, 3.6, h, 0.5), own, Lay { edge: ink((2, 4)), rim: 1.3, up: 2.4, ..LAY });
    }
    c.on(rect(-1.0, 25.8, 10.0, 2.0, 0.5), (3, 26), Lay { mat: Web, up: 2.0, ..LAY });
    c.on(rect(-1.0, 28.2, 10.0, 1.6, 0.6), (3, 28), Lay { mat: Metal, size: 0.8, amount: 0.6, up: 2.0, ..LAY });
}

fn coat_of_leader(c: &mut Canvas) {
    let (own, inner) = (c.at(5, 55), c.at(15, 8));
    c.on(rect(11.5, 35.6, 17.0, 25.0, 0.0), (20, 45), Lay { edge: ink((11, 45)), up: 1.0, shadow: 0.0, ..LAY });
    c.crease(&["M15 38 Q16 48 15.5 58", "M24.5 38 Q24 48 24.8 58", "M19.8 37 Q20.4 46 19.8 54"], 0.16, 0.7);
    c.on(path("M11.5 -1 H28.8 V31.5 H11.8 Z"), inner, Lay { shadow: 0.0, up: 1.0, ..LAY });
    c.groove(line("M18.5 2 V31", 0.4), 0.5, 0.3);
    c.seam("M19.3 4 V31");
    c.crease(&["M13 27 Q16 25.4 18 28", "M21 27.6 Q24 25.4 27 27.4", "M13.4 29.6 Q15.6 28.4 17.8 30", "M22 30 Q25 28.6 27.4 29.8"], 0.2, 0.7);
    for d in ["M20 -1 L11.8 7.2 V-1 Z", "M20 -1 L28.2 7.2 V-1 Z"] {
        c.on(path(d), by(inner, 1.06), Lay { edge: ink((15, 5)), rim: 0.9, up: 2.0, ..LAY });
    }
    for x in [12.0, 24.4] {
        c.on(rect(x, 12.6, 4.0, 8.4, 0.5), inner, Lay { edge: ink((16, 13)), rim: 0.9, up: 1.6, ..LAY });
        c.on(rect(x - 0.1, 12.4, 4.2, 2.7, 0.4), by(inner, 1.06), Lay { edge: ink((16, 13)), rim: 0.8, up: 1.2, ..LAY });
    }
    for x in 24..29 {
        c.on(rect(f64::from(x) + 0.04, 9.9, 0.94, 1.25, 0.1), (x, 10), Lay { mat: Plain, size: 0.2, amount: 0.25, shadow: 0.25, up: 0.8, ..LAY });
    }
    for y in [4, 11, 18, 25] {
        c.metal(20.0, f64::from(y), 1.2, (19, y));
    }
    belt_between(c, [11.6, 28.2], 31.3, 4.4, (14, 32), (14, 31), Leather);
    c.buckle([16.0, 30.8, 1.2, 5.8], (16, 33), 0.3, false);
    c.buckle([18.0, 30.6, 4.1, 6.2], (21, 33), 0.85, true);
    let fronts = [("M-2 -2 H11.2 L3.6 6.4 L5.4 10 L7.6 13 L9 18 Q11.8 21 11.9 24 V61 H-2 Z", 0.5, "M11.1 24 V60"), ("M42 -2 H29.4 L36.4 6.4 L34.6 10 L32.4 13 L31 18 Q28.5 21 28.4 24 V61 H42 Z", -0.5, "M29.2 24 V60")];
    for (d, side, seam) in fronts {
        c.on(path(d), own, Lay { edge: ink((11, 45)), up: 3.2, sh: [side, 0.5, 0.7], ..LAY });
        c.seam(seam);
    }
    for d in ["M10.4 -1 L3.5 6.6 L5.2 10 H-1", "M29.8 -1 L36.5 6.6 L34.8 10 H41"] {
        c.lay(line(d, 0.8), (4, 8), 0.9);
        c.groove(line(d, 0.45), 0.35, 0.25);
    }
    for d in ["M8.6 1.2 L4.6 6.4", "M31.6 1.2 L35.4 6.4"] {
        c.seam(d);
    }
    for d in ["M1.3 30.6 L5.6 26.6 V31.4 L2.6 34.3 H1.3 Z", "M38.7 30.6 L34.4 26.6 V31.4 L37.4 34.3 H38.7 Z"] {
        c.on(path(d), by(own, 1.05), Lay { edge: ink((1, 31)), rim: 1.1, up: 2.0, ..LAY });
    }
    for (x, y) in [(7, 19), (8, 27), (8, 35), (8, 43), (33, 19), (32, 27), (32, 35), (32, 43)] {
        c.metal(f64::from(x), f64::from(y), 1.25, (if x < 20 { x - 1 } else { x }, y - 1));
    }
    c.crease(&["M2 40 Q3 48 2.4 58", "M37.6 40 Q37 48 37.8 58"], 0.16, 0.7);
}

fn coat_of_leader_behind(c: &mut Canvas) {
    let edge = (2, 7);
    let own = c.at(2, 20);
    c.crease(&["M6 14 Q12 17 18 14", "M34 14 Q28 17 22 14", "M8 24 Q14 26 18 24", "M32 24 Q26 26 22 24", "M12 40 Q11 50 12 58", "M28 40 Q29 50 28 58", "M5 42 Q5 50 4 58", "M35 42 Q35 50 36 58"], 0.16, 0.9);
    c.on(rect(-2.0, -2.0, 44.0, 9.6, 0.0), by(c.at(2, 2), 1.03), Lay { edge: ink(edge), rim: 0.9, up: 2.0, ..LAY });
    c.seam("M0 6.7 H40");
    c.on(rect(8.7, 30.9, 22.8, 5.4, 0.7), by(own, 1.05), Lay { edge: ink(edge), ..LAY });
    c.seam("M9.5 31.8 H30.7");
    c.seam("M9.5 35.5 H30.7");
    for x in [7.6, 31.2] {
        c.on(rect(x - 0.2, 30.0, 1.7, 7.8, 0.3), by(own, 1.07), Lay { edge: ink(edge), rim: 0.9, up: 2.0, ..LAY });
    }
    for x in [12, 28] {
        c.metal(f64::from(x), 33.9, 1.25, (x - 1, 33));
    }
    c.lay(line("M19.5 41 V60", 0.8), edge, 0.9);
    c.groove(line("M19.5 41 V60", 0.45), 0.45, 0.4);
    c.seam("M20.5 41.6 V60");
}

fn holster(c: &mut Canvas) {
    let edge = ink((5, 9));
    c.crease(&["M3 24 Q5 32 4 42", "M17.4 34 Q16.6 40 17.2 45"], 0.15, 0.7);
    for x in [0.9, 14.8] {
        c.on(rect(x, 12.2, 4.4, 6.4, 0.5), by(c.at(2, 2), 1.03), Lay { edge, up: 3.0, ..LAY });
    }
    c.on(path("M5.3 9.6 H15.2 V30.6 Q15 31.4 14.2 31.4 H13.4 L10.6 28.6 V24 L5.2 18.6 Z"), by(c.at(8, 20), 1.06), Lay { mat: Leather, edge, up: 5.0, ..LAY });
    c.haze(line("M13.9 17 V29.6", 0.9), 3.0, (14, 20), 0.8);
    c.on(path("M4.7 9.4 Q5 8.8 6 8.8 H14.4 Q15.4 8.8 15.6 9.6 V14.6 Q10.4 17.6 4.8 14.6 Z"), (8, 11), Lay { mat: Leather, edge, rim: 1.1, up: 3.0, ..LAY });
    c.seam("M5.5 10 H14.8 V14 Q10.4 16.4 5.6 14 Z");
    c.metal(10.0, 14.9, 1.15, (9, 14));
}

fn coat_of_spy(c: &mut Canvas) {
    let own = c.at(2, 20);
    let edge = (7, 2);
    c.crease(&["M4 40 Q5 50 4 58", "M12 39 Q13 48 12 58", "M20 39 Q20.6 48 20 58", "M34 40 Q33.4 50 34.4 58", "M3 20 Q6 23 10 21", "M36 18 Q33 21 29 20"], 0.17, 0.9);
    c.on(path("M-2 14 H27.3 V61 H-2Z"), by(own, 1.02), Lay { shadow: 0.0, up: 1.2, ..LAY });
    c.lay(line("M27.3 16 V60", 0.8), edge, 0.9);
    c.groove(line("M27.3 16 V60", 0.45), 0.4, 0.3);
    c.seam("M26.4 17 V60");
    c.on(path("M9 -1 H31 L20.5 9.2 Z"), (19, 2), Lay { mat: Plain, shadow: 0.0, amount: 0.0, up: -2.0, ..LAY });
    c.on(path("M30.8 -1 H33 V11.6 L29 12 L24.6 13.4 L20 8.8 Z"), by(own, 1.05), Lay { edge: ink(edge), rim: 1.1, up: 3.4, ..LAY });
    c.on(path("M9.2 -1 H7.2 V11.6 L11 12 L15 13.4 L20 14.4 L27 16.2 Q23.8 13 20 8.8 Z"), by(own, 1.07), Lay { edge: ink(edge), rim: 1.1, up: 3.8, ..LAY });
    c.seam("M8 1 V10.8 L11.2 11.2 L15.2 12.6 L24 14.6");
    c.seam("M32.2 1 V10.8 L28.8 11.2 L25 12.4");
    belt(c, 31.4, 4.9, (2, 33), edge, Cloth);
    for y in [17.3, 23.3, 29.2] {
        for x in [14.5, 25.4] {
            c.button(x, y, 1.5, at_least(c.at(14, 17), 22.0), true);
        }
    }
    for x in [7.7, 31.7] {
        c.on(rect(x - 0.3, 30.2, 2.2, 7.6, 0.3), by(own, 1.07), Lay { edge: ink(edge), rim: 0.9, up: 2.0, ..LAY });
    }
    for x in [15.5, 24.5] {
        c.lay(dot(x, 33.9, 0.4), by(c.at(14, 17), 0.6), 0.9);
    }
    c.buckle([17.9, 30.9, 4.1, 5.9], at_least(c.at(18, 32), 44.0), 0.85, true);
    c.groove(line("M4.6 32 Q3 33.9 4.6 35.8", 0.35), 0.5, 0.2);
}

fn coat_of_spy_behind(c: &mut Canvas) {
    let edge = (2, 31);
    folds_behind(c);
    c.crease(&["M8 40 Q9 50 8 58", "M15 39 Q14 50 15 58", "M26 39 Q27 50 26 58", "M33 40 Q32 50 33 58"], 0.17, 0.9);
    c.groove(line("M20 0 V31", 0.4), 0.3, 0.2);
    c.seam("M20.8 0 V31");
    belt(c, 31.4, 4.9, (2, 33), edge, Cloth);
    for x in [8.0, 31.0] {
        c.on(rect(x - 0.2, 30.2, 2.2, 7.6, 0.3), by(c.at(2, 33), 1.06), Lay { edge: ink(edge), rim: 0.9, up: 2.0, ..LAY });
    }
}

fn shoulder(c: &mut Canvas, is_left: bool) {
    let n = c.n;
    let x = |v: f64| if is_left { v } else { 16.0 - v };
    let board = |at: f64, y: f64, w: f64, h: f64, r: f64| rect(if is_left { at } else { 16.0 - at - w }, y, w, h, r);
    let p = |x: i32, y: i32| (if is_left { x } else { 15 - x }, y);
    let own = |c: &Canvas, x: i32, y: i32| { let (x, y) = p(x, y); c.at(x, y) };
    match n {
        29 | 30 => c.on(board(14.9, -1.0, 5.0, 17.0, 0.0), p(15, 1), Lay { mat: Web, edge: ink(p(13, 1)), rim: 2.0, up: 4.0, ..LAY }),
        46 | 47 => c.on(board(13.2, -1.0, 2.6, 17.0, 0.0), own(c, 13, 1).map(|v| v * 1.5 + 6.0), Lay { mat: Leather, edge: ink(p(13, 1)), rim: 1.2, up: 4.0, ..LAY }),
        57 => c.on(board(11.8, -1.0, 2.0, 17.0, 0.0), p(12, 1), Lay { mat: Leather, edge: ink(by(own(c, 12, 1), 0.5)), rim: 0.8, up: 4.0, ..LAY }),
        68 => {
            c.on(path("M7 -1 H13.8 L12 16 H7Z"), p(8, 1), Lay { edge: ink(by(own(c, 8, 1), 0.6)), rim: 0.8, ..LAY });
            c.on(rect(13.6, -1.0, 4.0, 17.0, 0.0), (15, 2), Lay { mat: Web, edge: ink((13, 2)), rim: 0.8, up: 3.0, ..LAY });
        }
        69 => {
            let sum = |colour: Rgb| colour.iter().sum::<f32>();
            let strap = if sum(c.at(1, 1)) != sum(c.at(12, 1)) { (1, 1) } else { (0, 1) };
            c.on(path("M-2 -1 H3.5 L5 3 L2 16 H-2Z"), strap, Lay { mat: Web, up: 2.0, ..LAY });
        }
        74 | 75 => c.on(board(13.0, -1.0, 4.0, 17.0, 0.0), p(14, 1), Lay { mat: Leather, edge: ink(p(12, 1)), rim: 1.4, up: 4.0, ..LAY }),
        _ => {}
    }
    let is_board = matches!(n, 4 | 5);
    let loop_ = if is_board { own(c, 1, 1) } else { own(c, 13, 7) };
    let body = if is_board { board(1.9, 3.8, 13.0, 7.6, 0.6) } else { board(3.5, 4.5, 15.0, 6.0, 0.9) };
    c.on(body, by(loop_, 1.03), Lay { edge: ink(if is_board { p(6, 3) } else { p(8, 4) }), up: 3.2, ..LAY });
    let d = if is_board { format!("M{} 4.5 H{} V10.7 H{}", x(14.0), x(2.6), x(14.0)) } else { format!("M{} 5.4 H{} V9.6 H{}", x(16.0), x(4.6), x(16.0)) };
    if mean(loop_) < 200.0 { c.seam(&d) } else { c.seam_in(&d, by(loop_, 0.78)) }
    match n {
        29 | 30 | 46 | 47 => c.button(x(6.8), 7.4, 1.5, p(6, 7), true),
        56 | 57 => c.metal(x(7.0), 7.5, 1.55, if is_left { (6, 7) } else { (9, 7) }),
        74 | 75 => c.metal(x(7.0), 7.5, 1.15, if is_left { (7, 8) } else { (8, 8) }),
        92 | 93 => c.button(x(6.1), 7.4, 1.0, at_least(own(c, 6, 7), 40.0), false),
        4 | 5 => {
            for i in 0..4 {
                c.on(board(3.0 + f64::from(i) * 0.98, 4.2, 0.9, 6.6, 0.4), p(3 + i, 7), Lay { mat: Metal, size: 0.45, amount: 0.6, up: 1.2, ..LAY });
            }
            for i in 0..9 {
                let y = 4.6 + f64::from(i) * 0.75;
                c.groove(line(f!("M{} {y} L{} {}", x(3.0), x(6.9), y + 0.3), 0.16), 0.35, 0.1);
            }
            c.on(board(8.0, 4.1, 2.0, 6.8, 0.2), p(8, 7), Lay { size: 0.3, amount: 0.3, up: 1.2, ..LAY });
        }
        _ => {}
    }
}

fn side(c: &mut Canvas, y: f64, h: f64, own: At, edge: At, mat: Mat) {
    let end = c.w;
    c.on(rect(-1.0, y, end + 2.0, h, 0.2), own, Lay { mat, edge: ink(edge), rim: 2.0, up: 3.8, ..LAY });
    let thread = thread(c.at(own.0, own.1));
    c.seam_in(f!("M0 {} H{end}", y + 0.8), thread);
    c.seam_in(f!("M0 {} H{end}", y + h - 0.8), thread);
}

fn cuff(c: &mut Canvas) {
    let n = c.n;
    let y = if n == 13 { 1.6 } else { 1.9 };
    let end = if n == 13 { 8.6 } else { 11.8 };
    let edge = format!("M-1 {} L32.6 {end}", y - 0.7);
    c.haze(line(&edge, 1.8), 3.0, if n == 103 { (30, 1) } else { (6, 2) }, 0.75);
    c.on(path(f!("M-1 {} L32.6 {end} V12 H-1 Z", y - 0.7)), (1, 6), Lay { size: 0.4, amount: 0.12, shadow: 0.0, up: 2.5, ..LAY });
    c.seam(f!("M-1 {} L31.4 {}", y + 0.25, end + 0.95));
    let m = c.soften_px(&c.mask(path("M-1 9 H14 L16 12 H-1Z")), 6.0);
    c.shade(|i| 1.0 - 0.35 * m[i]);
}

fn cuff_strip(c: &mut Canvas) {
    let y = if c.n == 32 { 2.9 } else { 3.0 };
    c.haze(rect(-1.0, y - 1.3, 6.0, 1.3, 0.0), 3.0, (1, 2), 0.7);
    c.on(rect(-1.0, y, 6.0, 9.0, 0.0), (1, 6), Lay { amount: 0.3, shadow: 0.2, up: 2.5, ..LAY });
    c.seam(f!("M0 {} H4", y + 0.8));
    if c.n == 32 {
        let m = c.soften_px(&c.mask(rect(-1.0, 9.2, 6.0, 3.0, 0.0)), 5.0);
        c.shade(|i| 1.0 - 0.45 * m[i]);
    }
}

fn hem(c: &mut Canvas) {
    let is_long = c.n == 41;
    let y = if is_long { 4.9 } else { 1.6 };
    let (w, last) = (c.w, c.h as i32 - 1);
    c.haze(rect(-1.0, y - 1.3, w + 2.0, 1.3, 0.0), 3.0, (2, if is_long { 4 } else { 1 }), 0.7);
    c.on(rect(-1.0, y, w + 2.0, 5.0, 0.0), (3, last), Lay { amount: 0.3, shadow: 0.2, up: 2.2, ..LAY });
    c.seam(f!("M0 {} H{w}", y + 0.8));
    c.haze(rect(w / 2.0 - 1.0, y + 0.2, w / 10.0, 5.0, 0.0), 3.0, (w as i32 / 2, last), 0.7);
}

fn nape(c: &mut Canvas) {
    let is_mask = c.n == 113;
    c.haze(rect(if is_mask { 2.4 } else { 4.2 }, -1.0, 1.2, 6.0, 0.0), 3.0, by(c.at(1, 1), 0.72), 0.6);
    if is_mask {
        c.on(rect(3.0, -1.0, 2.4, 6.0, 0.2), (3, 1), Lay { mat: Leather, up: 2.0, ..LAY });
    }
    c.on(rect(5.0, -1.0, 14.0, 6.0, 0.0), (12, 2), Lay { amount: 0.3, shadow: 0.3, up: 2.0, ..LAY });
    c.seam("M5.8 0 V4");
}

fn masked_cheek(c: &mut Canvas) {
    c.soft(line("M-1 6.4 H5.4", 2.0), by(c.at(2, 6), 1.1), 0.4, 0.5);
    c.haze(line("M-1 6.5 H6", 0.9), 1.5, by(c.at(2, 6), 0.75), 0.85);
    c.on(rect(6.2, -1.0, 12.0, 14.0, 0.5), at_least(c.at(12, 3), 14.0), Lay { mat: Leather, size: 0.7, up: 3.0, ..LAY });
    c.seam_in("M7 0 V12", [70.0, 70.0, 68.0]);
    c.groove(line("M8 6.5 H15", 0.3), 0.4, 0.2);
}

fn corner_of_mouth(c: &mut Canvas) {
    let is_left = c.n == 97;
    let x = |v: f64| if is_left { v } else { 16.0 - v };
    c.soft(line(f!("M{} 6.4 H{}", x(-1.0), x(5.6)), 2.2), "b9 85 58", 0.45, 0.6);
    c.haze(path(f!("M{} 5.9 Q{} 5.9 {} 6.5 Q{} 7.2 {} 7.1Z", x(-1.0), x(4.0), x(7.6), x(4.0), x(-1.0))), 1.5, "5e 2c 14", 0.95);
    c.lay(path(f!("M{} 6.2 Q{} 6.2 {} 6.5 Q{} 6.8 {} 6.8Z", x(-1.0), x(3.0), x(5.6), x(3.0), x(-1.0))), "34 0c 04", 0.8);
    c.soft(line(f!("M{} 7.9 Q{} 7.9 {} 7.3", x(-1.0), x(3.0), x(6.0)), 0.6), "f4 d8 b4", 0.25, 0.6);
    let m = c.mask(path(f!("M{} 5.3 Q{} 5.5 {} 6.5 Q{} 7.5 {} 7.7Z", x(-1.0), x(4.0), x(7.0), x(4.0), x(-1.0))));
    c.raise(&m, -8.0, 0.55);
}

fn snout(c: &mut Canvas) {
    for x in [5.0, 11.0] {
        c.soft(oval(x, 4.0, 2.0, 3.3), "a0 6a 42", 0.45, 0.75);
        c.soft(oval(x, 8.0, 1.9, 1.1), "fb df c0", 0.4, 0.9);
        c.haze(path(f!("M{x} 1.5 Q{} 1.7 {} 4 Q{} 6.5 {x} 6.6 Q{} 6.5 {} 4 Q{} 1.7 {x} 1.5Z", x + 1.25, x + 1.2, x + 1.1, x - 1.1, x - 1.2, x - 1.25)), 1.0, "2c 08 02", 1.0);
        c.raise(&c.mask(oval(x, 4.0, 1.35, 2.7)), -8.0, 0.35);
        c.raise(&c.mask(ring(x, 4.0, 2.0, 3.3, 1.1)), 2.6, 0.3);
    }
    c.soft(line("M8 1 V9", 0.5), "c4 96 6a", 0.4, 0.5);
}

fn ear(c: &mut Canvas) {
    c.soft(path("M3.4 3 Q5 2.6 7.4 4.2 Q11 6.4 12.4 8 Q10.6 11.6 8 12.2 Q5.4 11 4.3 8 Q3 5 3.4 3Z"), "a8 70 4a", 0.5, 0.8);
    c.soft(path("M4.6 4.2 Q7.4 5 10 6.8 Q11 8 10.6 9 Q9 10.2 7.6 10 Q5.8 8.6 5 6.6Z"), "5c 2c 16", 0.4, 0.9);
    c.soft(path("M6 5.9 Q8.6 6.2 10.3 7.9 Q9.8 9.2 8.8 9.2 Q7 8.4 6 5.9Z"), "2a 06 02", 0.25, 0.95);
    c.lay(line("M3.5 3 Q7 3.6 11.9 7.4", 0.3), "f2 d2 a8", 0.6);
    c.raise(&c.mask(path("M4 3.6 Q8 4.6 11.6 7.6 Q10.4 10.6 8 11 Q5.6 9.6 4.6 7Z")), -9.0, 0.6);
}

/// The welt: a strip of lighter leather with its seam, and below it the dark edge of the sole.
fn sole(c: &mut Canvas, y: f64, at: At, dark: f32) {
    const UP: f32 = 5.0;
    let (own, w) = (c.at(2, 2), c.w);
    let m = c.soften_px(&c.mask(rect(-1.0, y - 1.6, w + 2.0, 1.8, 0.0)), 5.0);
    c.shade(|i| 1.0 - dark * m[i]);
    c.on(rect(-1.0, y - 0.95, w + 2.0, 1.05, 0.2), more(own, 1.18, 6.0), Lay { mat: Leather, amount: 0.6, shadow: 0.6, up: UP, ..LAY });
    c.seam_as(f!("M0 {} H{w}", y - 0.45), more(own, 2.1, 44.0), 0.17, 0.75);
    c.on(rect(-1.0, y + 0.05, w + 2.0, 4.0, 0.0), by(c.at(at.0, at.1), 0.9), Lay { mat: Plain, size: 0.3, amount: 0.5, shadow: 0.3, up: UP * 0.8, ..LAY });
}

/// Polish: a wide soft light and in it a narrow hard one.
fn shine(c: &mut Canvas, wide: Shape, colour: Rgb, soft: f64, hard: Shape) {
    c.soft(wide, colour, soft, 0.55);
    c.soft(hard, more(colour, 1.35, 38.0), 0.35, 0.8);
}

/// Laces that go through eyelets: crossed from row to row, straight across where they come out.
fn lacing(c: &mut Canvas, rows: &[f64], [x0, x1]: [f64; 2], own: At) {
    const WIDE: f64 = 0.50;
    let (colour, dark) = (more(c.at(own.0, own.1), 1.12, 22.0), more(c.at(1, 1), 0.35, 0.0));
    let lace = |c: &mut Canvas, [a, b, d, e]: [f64; 4]| {
        let t = format!("M{a:.2} {b:.2} Q{:.2} {:.2} {d:.2} {e:.2}", (a + d) / 2.0, (b + e) / 2.0 - 0.16);
        c.shadow(&c.mask(line(&t, WIDE + 0.22)), [0.3, 0.35, 0.4], 0.55);
        c.on(line(&t, WIDE), colour, Lay { mat: Plain, size: 0.2, amount: 0.5, shadow: 0.0, up: 0.25, ..LAY });
        c.lay(line(&t, WIDE * 0.34), more(colour, 1.18, 14.0), 0.55);
    };
    // Brass rings with dark holes, steel ones on black.
    let is_brown = c.at(3, 4)[0] > c.at(3, 4)[2] + 20.0;
    let ring = if is_brown { by([176.0, 138.0, 62.0], 0.55 + 0.45 * (mean(c.at(1, 1)) / 60.0).min(1.0)) } else { [150.0, 152.0, 156.0] };
    for x in [x0, x1] {
        for &y in rows {
            c.on(dot(x, y, 0.74), ring, Lay { mat: Metal, size: 0.3, amount: 0.9, up: 0.2, ..LAY });
            c.lay(dot(x, y, 0.40), dark, 0.95);
        }
    }
    lace(c, [x0, rows[0], x1, rows[0]]);
    for pair in rows.windows(2) {
        lace(c, [x0, pair[0], x1, pair[1]]);
        lace(c, [x1, pair[0], x0, pair[1]]);
    }
}

/// The front of a boot. The model's middle lies at 5.6, its sides at .5 and 10.8.
fn front_of_boot(c: &mut Canvas) {
    let (tongue, own, polish) = (c.at(5, 4), c.at(1, 18), c.at(6, 21));
    let thread = more(own, 2.0, 40.0);
    c.on(path("M3.9 -1 H7.3 V13.6 Q5.6 15 3.9 13.6Z"), std::array::from_fn(|i| tongue[i] * 1.05 + own[i] * 0.12), Lay { mat: Leather, amount: 0.5, shadow: 0.0, up: -1.5, ..LAY });
    for x in [5.0, 6.2] {
        c.groove(line(f!("M{x} 0 V13.4"), 0.2), 0.3, 0.15);
    }
    for d in ["M-1 -1 H4.1 V13.2 Q4.2 14.3 5.5 14.6 L5.3 15.3 Q2.2 15.2 -1 15.8Z", "M13 -1 H7.1 V13.2 Q7 14.3 5.7 14.6 L5.9 15.3 Q9.4 15.2 13 15.8Z"] {
        c.on(path(d), by(own, 1.06), Lay { mat: Leather, size: 0.6, amount: 0.6, shadow: 0.75, up: 1.6, ..LAY });
    }
    c.seam_as("M2.15 -1 V13.2 Q2.2 14.6 4.8 14.95", thread, 0.14, 0.6);
    c.seam_as("M9.05 -1 V13.2 Q9 14.6 6.4 14.95", thread, 0.14, 0.6);
    lacing(c, &[3.6, 6.6, 9.4, 11.7], [3.15, 8.05], (3, 4));
    // The cap of the toe.
    c.on(path("M-1 17.4 Q5.6 15 13 17.4 V27 H-1Z"), by(own, 1.03), Lay { mat: Leather, size: 0.6, amount: 0.6, shadow: 0.55, up: 2.2, ..LAY });
    c.seam_as("M-1 18 Q5.6 15.6 13 18", thread, 0.15, 0.7);
    c.seam_as("M-1 18.45 Q5.6 16.05 13 18.45", thread, 0.15, 0.5);
    shine(c, oval(5.8, 18.9, 3.4, 1.0), polish, 0.5, oval(5.0, 18.5, 1.5, 0.28));
}

fn side_of_boot(c: &mut Canvas) {
    let is_black = c.n == 104;
    let (own, polish) = (c.at(1, 1), if is_black { c.at(18, 11) } else { c.at(17, 11) });
    let thread = more(own, 2.0, 40.0);
    // The shaft over the vamp.
    c.on(path("M10.6 -1 Q11.8 4.4 11 8.2 Q10 11.3 5.4 13.2 H-1 V-1Z"), by(own, 1.05), Lay { mat: Leather, size: 0.6, amount: 0.6, shadow: 0.65, up: 2.5, ..LAY });
    c.seam_as("M10.0 -1 Q11.1 4.4 10.3 8 Q9.3 10.8 4.8 12.6", thread, 0.15, 0.7);
    c.seam_as("M9.45 -1 Q10.5 4.4 9.7 7.8 Q8.7 10.3 4.3 12", thread, 0.15, 0.5);
    for d in ["M4.0 4.6 Q6.8 3.6 9.4 4.6", "M4.6 7.4 Q7 6.5 9 7.4"] {
        c.crease(&[d], 0.34, 0.7);
        let m = c.soften(&c.raised(&c.mask(line(d, 0.55)), (0.55 * c.s as f64) as usize), 0.25);
        c.put(&m, polish, 0.6);
    }
    // Where the foot bends.
    c.crease(&["M12.6 3.4 Q14.4 5.2 14.2 7.8", "M14.6 2.4 Q17 4.6 17.2 7.2"], 0.22, 0.7);
    c.on(path("M23.2 -1 Q22.2 5.4 24.6 8.4 Q26 10 29 10.4 V-1Z"), by(own, 1.03), Lay { mat: Leather, size: 0.6, amount: 0.5, shadow: 0.45, up: 1.5, ..LAY });
    c.seam_as("M23.9 -1 Q22.9 5.4 25.1 8 Q26.4 9.4 29 9.8", thread, 0.15, 0.6);
    shine(c, path("M11.8 9.4 Q15.6 7.4 20 8.4 Q23.4 9.3 24.6 10.9 Q20.6 12.2 16.6 10.9 Q13.8 10.3 11.8 9.4Z"), polish, 0.5, path("M15.2 8.7 Q18.7 8.3 22 9.8 Q18.7 9.7 15.2 8.7Z"));
    c.flatten(12.3);
    if is_black {
        sole(c, 15.5, (3, 16), 0.30);
    }
}

fn plain_leather(c: &mut Canvas) {
    shine(c, oval(6.6, 6.9, 2.6, 0.55), c.at(3, 8), 0.34, oval(5.9, 6.6, 1.25, 0.2));
    c.crease(&["M7.5 2.4 Q10.5 4.0 16 2.8", "M9 4.4 Q12 5.4 16 4.6"], 0.24, 0.7);
}

fn riding_boot(c: &mut Canvas) {
    let thread = more(c.at(1, 14), 1.7, 30.0);
    c.on(rect(-1.0, -2.0, 22.0, 7.2, 0.0), (2, 1), Lay { edge: ink((2, 5)), rim: 1.2, up: 3.0, ..LAY });
    if c.n == 7 {
        c.on(rect(7.9, -2.0, 4.2, 7.2, 0.0), (9, 1), Lay { edge: ink((7, 1)), rim: 1.0, up: 1.5, ..LAY });
        c.haze(path("M8.3 7 H10.9 V16 Q9.7 20 9.6 25 Q9.4 20 8.3 16Z"), 6.0, (9, 10), 0.75);
        c.haze(line("M9.6 8 V15", 0.6), 3.0, more(c.at(9, 10), 1.25, 30.0), 0.7);
    } else {
        c.haze(line("M2.6 7 V24", 0.8), 4.0, (2, 10), 0.75);
    }
    c.on(rect(-1.0, 6.1, 22.0, 2.4, 0.3), by(c.at(1, 14), 1.12), Lay { mat: Leather, edge: ink((1, 8)), rim: 0.9, up: 2.5, ..LAY });
    c.seam_in("M0 7.9 H20", thread);
    c.crease(&["M1 20 Q6 22.4 12 20.4", "M13 23 Q17 24.6 20 22.8", "M2 25.6 Q8 27 15 25.4"], 0.24, 0.7);
}

fn far_boot(c: &mut Canvas) {
    c.on(rect(-1.0, -2.0, 10.0, 7.0, 0.2), (1, 1), Lay { up: 3.0, shadow: 0.6, ..LAY });
    c.seam("M0 4.2 H8");
    if c.n == 60 {
        c.crease(&["M1 9 Q4 10.6 7.6 9.2", "M.6 12.6 Q4 14 7.4 12.4"], 0.22, 0.7);
    } else {
        lacing(c, &[6.6, 8.8, 11.0], [2.3, 5.7], (2, 6));
    }
}

/// A star of eight rays about a place.
fn star(c: &mut Canvas, [x, y]: [f64; 2], [far, near]: [f64; 2], from: f64, [open, root]: [f64; 2], colour: impl Into<Ink>, up: f32) {
    let colour = colour.into();
    for k in 0..8 {
        let a = f64::from(k) * std::f64::consts::FRAC_PI_4 + from;
        let r = if k % 2 == 0 { far } else { near };
        let to = |a: f64, r: f64| format!("{:.2} {:.2}", x + a.cos() * r, y + a.sin() * r);
        c.on(path(f!("M{} L{} L{} Z", to(a, r), to(a + open, root), to(a - open, root))), colour, Lay { mat: Metal, size: 0.3, amount: 0.6, up, ..LAY });
    }
}

fn cap(c: &mut Canvas, has_sign_on_white: bool) {
    let n = c.n;
    let own = c.at(3, 13);
    let q = "M-1 5.3 H11 Q12.4 5.4 13.3 7 Q14 8.4 15.4 8.4 H33";
    c.on(path(f!("{q} V19 H-1Z")), by(own, 1.02), Lay { up: 4.0, shadow: 0.55, amount: 0.3, ..LAY });
    c.lay(line(q, 0.8), (5, 5), 0.92);
    let seam = "M-1 6.5 H10.6 Q11.6 6.6 12.3 8 Q13.2 9.6 15.2 9.6 H33";
    if mean(own) > 200.0 { c.seam_in(seam, by(own, 0.8)) } else { c.seam(seam) }
    c.crease(&["M3 12 Q9 13.6 16 12.4", "M4 2.2 Q12 3.3 22 2.1"], 0.13, 0.7);
    if n == 42 {
        for y in [10.5, 12.5] {
            c.on(rect(30.0, y - 0.45, 3.0, 0.95, 0.3), (31, 10), Lay { size: 0.3, amount: 0.5, up: 1.2, ..LAY });
        }
    }
    if n == 0 {
        star(c, [27.5, 4.5], [3.4, 2.3], 0.0, [0.45, 1.3], (27, 2), 1.2);
        c.on(dot(27.5, 4.5, 1.5), more(c.at(27, 2), 1.1, 0.0), Lay { mat: Metal, size: 0.6, amount: 0.7, up: 1.5, ..LAY });
        c.on(dot(27.5, 4.5, 0.7), (3, 1), Lay { mat: Plain, size: 0.3, amount: 0.5, up: 0.5, ..LAY });
    }
    // Three nations wear the medic's sign on the white, the others on its edge.
    if n == 72 && has_sign_on_white {
        c.on(dot(31.4, 12.0, 2.35), by(c.at(29, 12), 0.96), Lay { mat: Metal, amount: 0.5, up: 2.5, ..LAY });
        c.on(dot(31.4, 12.0, 1.25), more(c.at(31, 12), 1.04, 0.0), Lay { mat: Metal, size: 0.4, amount: 0.4, up: 1.5, ..LAY });
    } else if matches!(n, 72 | 84) {
        c.metal(31.4, 8.5, if n == 72 { 2.0 } else { 2.1 }, (30, 8));
    }
    if n == 72 {
        c.metal(26.5, 3.5, 1.6, (25, 3));
    }
}

fn badge(c: &mut Canvas) {
    let gold = c.at(13, 5);
    c.on(oval(14.0, 6.5, 3.0, 2.4), (12, 5), Lay { up: 1.0, ..LAY });
    for s in [-1.0, 1.0] {
        c.on(path(f!("M{} 6.5 Q{} 5.6 {} 6.5 Q{} 7.4 {} 6.5Z", 14.0 + s * 2.0, 14.0 + s * 4.0, 14.0 + s * 5.4, 14.0 + s * 4.0, 14.0 + s * 2.0)), by(gold, 0.9), Lay { mat: Metal, size: 0.3, amount: 0.6, up: 1.2, ..LAY });
    }
    star(c, [14.0, 6.5], [2.7, 1.9], std::f64::consts::FRAC_PI_2, [0.5, 1.0], gold, 1.4);
    c.metal(14.0, 6.5, 1.05, (13, 6));
}

fn peak(c: &mut Canvas) {
    let gold = c.at(2, 3);
    c.lay(line("M1.5 .9 Q3 6.4 10 6.6 Q17 6.4 18.5 .9", 0.3), by(gold, 0.8), 0.9);
    // Oak leaves of gold thread.
    for i in 0..19 {
        let u = f64::from(i) / 18.0 * std::f64::consts::PI;
        let (x, y) = (10.0 - 8.6 * u.cos(), 0.9 + 5.7 * u.sin());
        let (turn, s) = ((5.7 * u.cos()).atan2(8.6 * u.sin()).to_degrees(), if i % 2 == 1 { 1.0 } else { -1.0 });
        c.on(leaf(short(x, 2), short(y + s * 0.42, 2), 0.95, 0.42, short(turn + s * 28.0, 0)), gold, Lay { mat: Metal, size: 0.3, amount: 0.6, up: 1.0, ..LAY });
    }
    c.on(path("M7 3.4 Q10 5.6 13 3.4 Q12 5 10 5.1 Q8 5 7 3.4Z"), (9, 4), Lay { mat: Metal, size: 0.3, amount: 0.6, up: 1.0, ..LAY });
}

fn hat_band(c: &mut Canvas) {
    c.seam("M0 .8 H32");
    c.seam("M0 6.2 H32");
    c.on(oval(16.0, 3.5, 3.0, 3.4), (13, 3), Lay { mat: Plain, size: 0.4, up: 1.5, ..LAY });
    c.on(oval(16.0, 3.5, 2.2, 2.6), (16, 4), Lay { mat: Metal, size: 0.9, amount: 0.7, up: 2.5, ..LAY });
    c.groove(ring(16.0, 3.5, 1.5, 1.9, 0.2), 0.4, 0.15);
    c.lay(oval(15.3, 2.4, 0.6, 0.4), "ff fb e0", 0.8);
}

fn cord(c: &mut Canvas) {
    for y in [1, 3] {
        c.on(rect(-1.0, f64::from(y), 18.0, 1.0, 0.2), (1, y), Lay { mat: Metal, size: 0.3, amount: 0.4, up: 1.0, ..LAY });
    }
    for i in 0..30 {
        let x = f64::from(i) * 0.55;
        c.groove(line(f!("M{x} 1 L{} 4", x + 0.3), 0.1), 0.2, 0.08);
    }
    if c.n == 19 {
        c.on(rect(6.6, 0.0, 3.0, 5.0, 0.4), (8, 1), Lay { mat: Metal, amount: 0.7, up: 2.0, ..LAY });
        c.lay(oval(7.6, 1.4, 0.5, 0.35), "ff fb e0", 0.8);
    }
}

/// Lengthwise bands of the colours the original has, the dark ones first.
fn strips(c: &mut Canvas) {
    let (w, h, y) = (c.w as i32, c.h, c.h as i32 / 2);
    let mut bands: Vec<(i32, i32)> = Vec::new();
    let mut x = 0;
    while x < w {
        let mut end = x;
        while end + 1 < w && c.at(end + 1, y).iter().zip(c.at(x, y)).map(|(a, b)| (a - b).abs()).sum::<f32>() < 8.0 {
            end += 1;
        }
        bands.push((x, end + 1));
        x = end + 1;
    }
    bands.sort_by(|a, b| mean(c.at(a.0, y)).total_cmp(&mean(c.at(b.0, y))));
    for (a, b) in bands {
        let (left, right) = (if a == 0 { a - 1 } else { a }, if b == w { b + 1 } else { b });
        c.on(rect(f64::from(left), -1.0, f64::from(right - left), h + 2.0, 0.15), (a, y), Lay { size: 0.3, amount: 0.3, shadow: 0.35, up: 1.5, ..LAY });
    }
}

fn spectacles(mut c: Canvas) -> Drawn {
    let frame = if c.n == 59 {
        all([ring(6.0, 5.5, 5.4, 5.0, 1.0)])
    } else {
        all([ring(6.5, 6.5, 5.9, 5.9, 1.0), ring(33.5, 6.5, 5.9, 5.9, 1.0), line("M11.6 3.4 Q13.4 .6 16.5 .6 H23.5 Q26.6 .6 28.4 3.4", 1.0)])
    };
    let m = c.mask(frame);
    let colour = c.at(4, 0);
    c.im.fill(colour);
    c.light(&m, 0.5, 0.9);
    let glow = c.soften_px(&m, 1.0);
    c.im.iter_mut().zip(glow).for_each(|(c, glow)| *c = c.map(|v| v + glow.clamp(0.0, 1.0) * 6.0));
    c.done_as(m.iter().map(|m| ((m - 0.5) * 3.0 + 0.5).clamp(0.0, 1.0)).collect(), Finish { strength: 0.7, ..FINISH }, 26.0)
}

fn sunglasses(mut c: Canvas) -> Drawn {
    let glass = "M.5 .5 H15.4 L14.4 5.6 L13.4 9.4 H.5 Z";
    let colour = c.at(3, 3);
    c.im.fill(colour);
    c.lay(path("M2 1.6 H9 L4 8.2 H1.4Z"), more(colour, 1.5, 26.0), 0.35);
    let m = c.mask(all([line(glass, 1.0), line("M15.5 1.5 H24.5", 1.0)]));
    c.put(&m, (5, 0), 1.0);
    c.light(&m, 0.4, 0.8);
    let solid = c.mask(path(glass)).iter().zip(&m).map(|(a, b)| ((a.max(*b) - 0.5) * 3.0 + 0.5).clamp(0.0, 1.0)).collect();
    c.done_as(solid, Finish { strength: 0.7, ..FINISH }, 26.0)
}

fn tail(mut c: Canvas) -> Drawn {
    let (wide, s) = (c.size()[0], c.s);
    let there: Vec<f32> = (0..c.im.len()).map(|i| f32::from(u8::from(c.o.points[i / wide / s * c.o.size[0] + i % wide / s][3] > 0))).collect();
    for d in ["M8 5.2 Q7.6 11 11.4 14 Q16 15.2 19.4 9.4 Q22 4.6 23.4 -1", "M-.5 1.5 Q2 7.6 6.5 9.2 Q11.6 10 14.2 6 Q15.6 1.6 12.2 .9 Q8.8 1.2 8.1 4.6"] {
        let m = c.mask(line(d, 2.8));
        c.haze(line(d, 3.6), 3.0, "8a 56 34", 0.75);
        c.put(&m, hex("df b5 82"), 1.0);
        c.light(&m, 1.0, 0.3);
        c.haze(line(d, 0.8), 4.0, "fb dc b8", 0.55);
    }
    let solid = c.soften(&there, 0.5).iter().map(|a| ((a - 0.5) * s as f32 + 0.5).clamp(0.0, 1.0)).collect();
    c.done_as(solid, SKIN, 26.0)
}

/// Picture `n` of a nation's 118, drawn anew `s` times as fine. `has_sign_on_white`: this nation's medics wear their sign on the white of the cap.
pub fn uniform(n: usize, o: &Picture, s: usize, has_sign_on_white: bool) -> Option<Drawn> {
    if Canvas::has_only_one_colour(o) {
        return Some(Canvas::plain(o, n, s));
    }
    let on = |base: At, mat: Mat| Canvas::new(o, n, s, base, mat);
    let skin = |base: At| Canvas::skin(o, n, s, base, n as u64, true);
    let drawn = |mut c: Canvas, draw: &dyn Fn(&mut Canvas), finish: Finish| {
        draw(&mut c);
        Some(c.done(finish))
    };
    let cloth = |base: At, draw: &dyn Fn(&mut Canvas)| drawn(on(base, Cloth), draw, FINISH);
    let leather = |base: At, draw: &dyn Fn(&mut Canvas), finish: Finish| drawn(on(base, Leather), draw, finish);
    match n {
        26 => cloth((2, 2), &front_of_legionnaire),
        43 | 101 => cloth((2, 2), &front_with_leather),
        53 => cloth((2, 2), &front_of_leader),
        65 => cloth((1, 2), &front_of_medic),
        81 => cloth((1, 2), &front_of_engineer),
        85 => cloth((20, 16), &front_of_engineer),
        27 => cloth((2, 10), &back_of_legionnaire),
        44 | 102 => cloth((2, 2), &back_with_leather),
        54 => cloth((2, 2), &back_of_leader),
        66 => cloth((2, 2), &back_of_medic),
        82 | 86 => cloth((20, 8), &back_of_engineer),
        37 => cloth((0, 5), &|c| sack(c, 0.0, &Sack { main: (12, 5), low: (12, 18), dark: (0, 5), line: (12, 11), lit: (12, 5), mat: Cloth, gold: (4, 12) }, 0.0, 23.8)),
        25 => cloth((2, 10), &|c| {
            folds_behind(c);
            neck(c, (20, 0));
            belt(c, 26.6, 4.8, (2, 28), (2, 26), Weby);
            brace(c, 18.0, 4.0, [20.0, 29.8], (20, 25), (17, 25), Web, true);
            sack(c, 8.0, &Sack { main: (20, 5), low: (20, 19), dark: (17, 25), line: (20, 12), lit: (20, 5), mat: Cloth, gold: (12, 12) }, 1.0, 24.2);
        }),
        109 => leather((0, 10), &leather_sack, FINISH),
        106 => leather((11, 23), &|c| {
            sack(c, 0.0, &Sack { main: (11, 9), low: (11, 17), dark: (0, 3), line: (11, 12), lit: (11, 3), mat: Cloth, gold: (4, 12) }, 0.0, 24.0);
            tools(c, 0.0);
        }, FINISH),
        114 => cloth((2, 10), &|c| {
            folds_behind(c);
            belt(c, 26.6, 4.8, (2, 28), (2, 31), Leather);
            c.on(rect(7.3, -1.0, 25.4, 33.0, 0.6), (20, 23), Lay { mat: Leather, edge: ink((7, 10)), up: 2.0, ..LAY });
            sack(c, 8.0, &Sack { main: (19, 9), low: (19, 17), dark: (7, 10), line: (19, 12), lit: (19, 3), mat: Cloth, gold: (12, 12) }, 0.9, 24.2);
            tools(c, 8.0);
        }),
        50 => leather((0, 5), &pouches, FINISH),
        108 => leather((2, 25), &side_of_tools, FINISH),
        1 => cloth((5, 55), &coat_of_leader),
        2 => cloth((2, 20), &coat_of_leader_behind),
        3 => cloth((2, 2), &holster),
        90 => cloth((2, 20), &coat_of_spy),
        110 => cloth((2, 2), &coat_of_spy_behind),
        29 | 46 | 56 | 68 | 74 | 92 | 4 => cloth((0, 1), &|c| shoulder(c, true)),
        30 | 47 | 57 | 69 | 75 | 93 | 5 => cloth((15, 1), &|c| shoulder(c, false)),
        28 => cloth((1, 1), &|c| side(c, 8.6, 7.6, (1, 11), (1, 7), Weby)),
        45 | 73 => cloth((1, 1), &|c| side(c, 8.6, 7.8, (1, 12), (1, 8), Leather)),
        55 => cloth((1, 1), &|c| side(c, 8.8, 6.4, (1, 11), (1, 8), Leather)),
        67 => cloth((1, 1), &|c| side(c, 9.8, 6.4, (1, 12), (1, 9), Weby)),
        83 => cloth((1, 1), &|c| side(c, 3.6, 7.8, (1, 6), (1, 2), Weby)),
        87 => cloth((1, 1), &|c| side(c, 1.8, 4.4, (1, 3), (1, 1), Weby)),
        91 => cloth((1, 1), &|c| side(c, 12.8, 5.4, (1, 15), (1, 12), Cloth)),
        76 => cloth((1, 5), &|c| {
            c.on(rect(-1.0, -1.0, 6.0, 4.0, 0.2), at_least(c.at(1, 1), 14.0), Lay { mat: Leather, up: 3.0, ..LAY });
            c.on(rect(-1.0, 9.0, 6.0, 4.0, 0.2), by(c.at(1, 9), 0.8), Lay { mat: Leather, up: 3.0, ..LAY });
            c.seam_in("M0 2.3 H4", [80.0, 80.0, 78.0]);
        }),
        31 | 13 => drawn(skin((30, 1)), &cuff, HALF),
        103 => leather((30, 1), &cuff, HALF),
        32 | 14 => drawn(skin((1, 0)), &cuff_strip, HALF),
        41 | 11 => drawn(skin((2, 0)), &hem, HALF),
        22 | 89 | 113 => drawn(skin((1, 1)), &nape, Finish { strength: 0.6, ..HALF }),
        107 => drawn(skin((1, 1)), &masked_cheek, SKIN),
        97 => drawn(skin((10, 1)), &corner_of_mouth, SKIN),
        98 => drawn(skin((2, 1)), &corner_of_mouth, SKIN),
        99 => drawn(skin((0, 0)), &snout, SKIN),
        100 => drawn(skin((0, 0)), &ear, SKIN),
        96 | 105 => leather((1, 18), &front_of_boot, Finish { level: Some(20.3), ..RAW }),
        38 | 104 => leather((1, 1), &side_of_boot, RAW),
        39 => leather((1, 1), &|c| sole(c, 10.6, (1, c.h as i32 - 1), 0.24), RAW),
        15 => leather((1, 1), &|c| sole(c, 10.1, (1, c.h as i32 - 1), 0.24), FINISH),
        9 => leather((10, 3), &plain_leather, RAW),
        7 | 8 => leather((1, 14), &riding_boot, FINISH),
        23 | 24 | 60 | 115 => leather((0, 13), &far_boot, FINISH),
        42 | 0 | 72 | 84 => cloth((3, 1), &|c| cap(c, has_sign_on_white)),
        17 => cloth((1, 1), &badge),
        18 => leather((9, 2), &peak, FINISH),
        62 => cloth((3, 3), &hat_band),
        19 | 20 => cloth((1, 0), &cord),
        6 | 10 | 16 | 48 | 58 | 61 | 70 | 71 | 77 | 80 | 95 | 116 => cloth((0, 0), &strips),
        59 | 112 => Some(spectacles(on((4, 0), Plain))),
        111 => Some(sunglasses(on((3, 3), Plain))),
        117 => Some(tail(skin((11, 1)))),
        _ => None,
    }
}
