//! The pictures of the hats; see `patterns.rs`. The reference in Python is `hats()` in `tools/tailor.py`.

use crate::canvas::{Canvas, Drawn, FINISH, LAY, Lay, Mat, Picture, all, by, more};
use crate::chance::Row;
use crate::patterns::{f, short};
use crate::shapes::{dot, leaf, line, oval, path, rect};
use crate::strokes::{self, Hair};
use Mat::{Cloth, Leather, Metal, Plain};
use std::f64::consts::{FRAC_PI_2, PI};

/// The net over the steel helmet.
fn net(c: &mut Canvas) {
    let steel = c.cloth(Metal, 4);
    c.im = c.old(2.2).iter().zip(steel.iter()).map(|(&colour, &v)| by(colour, v)).collect();
    let (w, h) = (c.w, c.h);
    for way in [1.0, -1.0] {
        let strings = all((-6..6).map(|i| line(f!("M{} {} l{} {}", i * 8, if way > 0.0 { -1.0 } else { h + 1.0 }, h + 4.0, (h + 4.0) * way), 0.62)));
        let m = c.mask(strings);
        c.shadow(&m, [0.25, 0.35, 0.35], 0.45);
        c.put(&m, by([44.0, 38.0, 0.0], 1.15), 1.0);
        c.light(&m, 0.35, 0.7);
        let round = c.soften_px(&m, 2.0);
        c.out.iter_mut().zip(round).for_each(|(out, m)| *out += 2.2 * m);
    }
    // Scraps of cloth.
    let mut r = Row::new(5);
    for _ in 0..46 {
        let (x, y) = (r.within(1.0, w - 1.0), r.within(1.0, h - 1.0));
        let scrap = path(f!("M{x} {y} l{} {} l{} {} Z", r.within(-1.6, 1.6), r.within(0.6, 2.0), r.within(0.4, 1.0), r.within(-0.6, 0.6)));
        let colour = more(c.at(x as i32, y as i32), r.one_of([0.7, 1.3]), 0.0);
        c.haze(scrap, 1.0, colour, 0.55);
    }
}

fn bonnet(c: &mut Canvas) {
    let q = "M-1 5.3 H11 Q12.4 5.4 13.3 7 Q14 8.4 15.4 8.4 H33";
    c.on(path(f!("{q} V19 H-1Z")), by(c.at(3, 8), 1.02), Lay { up: 4.0, shadow: 0.55, amount: 0.3, ..LAY });
    c.lay(line(q, 0.8), (5, 5), 0.92);
    c.seam("M-1 6.5 H10.6 Q11.6 6.6 12.3 8 Q13.2 9.6 15.2 9.6 H33");
    let m = c.mask(path("M.4 16.6 Q7 12 16 12 Q25 12 31.6 16.6Z"));
    c.haze(line("M.4 16.4 Q7 11.8 16 11.8 Q25 11.8 31.6 16.4", 1.1), 2.0, by(c.at(8, 13), 0.9), 0.8);
    c.put(&m, (16, 14), 1.0);
    for y in [10.5, 12.5] {
        c.on(rect(30.0, y - 0.45, 3.0, 0.95, 0.3), (31, 10), Lay { size: 0.3, amount: 0.5, up: 1.2, ..LAY });
    }
}

fn fur(c: &mut Canvas) {
    const HAIRS: usize = 1500;
    let low = c.old_low(1.2);
    c.im = c.old(1.2).iter().map(|&colour| by(colour, 0.7)).collect();
    let (w, h, s) = (c.w, c.h, c.s as f64);
    let mut r = Row::new(c.n as u64);
    let x = r.many(HAIRS, |r| r.within(0.0, w));
    let y = r.many(HAIRS, |r| r.within(0.0, h));
    let length = r.many(HAIRS, |r| r.within(1.2, 2.8) * s);
    let width = r.many(HAIRS, |r| r.within(0.22, 0.42) * s);
    let angle = r.many(HAIRS, |r| r.bell(0.35));
    let bend = r.many(HAIRS, |r| r.bell(0.2) * s);
    let light = r.many(HAIRS, |r| 1.0 + r.bell(0.14) as f32);
    let size = c.size();
    for i in 0..HAIRS {
        let (own, near) = (c.at(x[i] as i32, y[i] as i32), low[y[i] as usize * c.o.size[0] + x[i] as usize]);
        let colour = std::array::from_fn(|k| (own[k] * 0.6 + near[k] * 0.4) * light[i]);
        let hair = Hair { at: [(x[i] * s) as f32, (y[i] * s) as f32], length: length[i] as f32, width: width[i] as f32, angle: (1.3 + 0.5 * (x[i] * 0.7).sin() + angle[i]) as f32, bend: bend[i] as f32, colour, solid: 0.85, light: 0.4 };
        let k = s as f32 / 8.0;
        strokes::draw(&mut c.im, size, &Hair { at: [hair.at[0] + k, hair.at[1] + 1.5 * k], colour: by(colour, 0.45), solid: 0.4, ..hair });
        strokes::draw(&mut c.im, size, &hair);
    }
    if c.n == 21 {
        // A red star in enamel.
        c.on(dot(12.0, 9.1, 3.1), (12, 9), Lay { mat: Plain, edge: Some((10, 7).into()), rim: 0.9, size: 0.9, amount: 0.6, up: 3.0, ..LAY });
        let star: Vec<String> = (0..10).map(|i| {
            let (a, r) = (f64::from(i) * PI / 5.0, if i % 2 == 0 { 2.3 } else { 1.0 });
            format!("{}{:.2} {:.2}", if i == 0 { 'M' } else { 'L' }, 12.0 + a.sin() * r, 9.2 - a.cos() * r)
        }).collect();
        c.on(path(f!("{} Z", star.join(" "))), by(c.at(12, 9), 1.12), Lay { mat: Plain, edge: Some((10, 7).into()), rim: 0.35, size: 0.4, amount: 0.6, up: 1.0, ..LAY });
        c.lay(oval(11.0, 7.6, 0.6, 0.3), "ff 9a 80", 0.6);
    }
}

fn straw(c: &mut Canvas) {
    c.im = c.old(0.8);
    let (ribs, grain) = (c.noise(6.0, 0.25, 3, 2), c.noise(0.4, 0.4, 5, 1));
    c.shade(|i| 1.0 + 0.10 * ribs[i] + 0.03 * grain[i]);
}

fn front_piece(c: &mut Canvas) {
    let edge = (1, 10);
    if c.n == 15 {
        c.haze(line("M-1 10.5 H2.5 V7 L4.4 2.6 L6.6 7.4 L8 10.4 L9.6 7.4 L11.6 2.6 L13.5 7 V10.5 H17", 1.0), 1.2, edge, 0.9);
        c.on(rect(5.4, 11.2, 5.2, 2.3, 0.4), (8, 12), Lay { edge: Some(edge.into()), rim: 1.1, up: 1.5, ..LAY });
    } else {
        c.lay(line("M-1 10.5 H33", 0.9), edge, 0.9);
        c.groove(line("M-1 10.5 H33", 0.45), 0.4, 0.3);
        c.seam("M0 9.4 H32");
        c.seam("M0 11.6 H32");
        c.crease(&["M4 4 Q12 5.6 20 4.2", "M10 14 Q18 15 27 13.6"], 0.15, 0.7);
    }
}

/// A flame over its grenade.
fn grenade(c: &mut Canvas) {
    c.on(path("M8.9 5.4 Q9.4 2.9 12 2.8 Q14.6 2.9 15.1 5.4 Q13.6 6.9 12 6.9 Q10.4 6.9 8.9 5.4Z"), (12, 4), Lay { mat: Metal, size: 0.8, amount: 0.7, up: 2.0, ..LAY });
    for a in [-2.1f64, -1.0, 0.0, 1.0, 2.1] {
        c.groove(line(f!("M12 6.8 Q{} 5 {} {}", 12.0 + a * 0.5, 12.0 + a, 3.1 + a.abs() * 0.42), 0.2), 0.45, 0.12);
    }
    c.on(path("M11.3 7.2 H12.7 L13 10 H11Z"), by(c.at(12, 5), 0.95), Lay { mat: Metal, amount: 0.7, up: 1.5, ..LAY });
}

fn cross_in_wreath(c: &mut Canvas) {
    let (x, y) = (12.0, 6.5);
    for s in [-1.0, 1.0] {
        for i in 0..6 {
            let a = -1.0 + 2.3 * f64::from(i) / 5.0;
            let turn = (a.cos() * 4.0).atan2(-s * a.sin() * 4.6).to_degrees();
            c.on(leaf(short(x + s * 4.6 * a.cos(), 2), short(y + 4.0 * a.sin(), 2), 1.25, 0.55, short(turn, 0)), (7, 5), Lay { mat: Metal, size: 0.3, amount: 0.6, up: 1.0, ..LAY });
        }
    }
    let arms: String = [0.0, FRAC_PI_2, PI, -FRAC_PI_2].iter().map(|a| {
        let to = |a: f64| format!("{:.2} {:.2}", x + a.cos() * 3.4, y + a.sin() * 3.4);
        format!("M{x} {y} L{} L{} Z ", to(a - 0.34), to(a + 0.34))
    }).collect();
    c.on(path(&arms), (12, 6), Lay { mat: Metal, amount: 0.7, up: 1.6, ..LAY });
    c.metal(x, y, 1.1, (12, 6));
}

fn star_of_four(c: &mut Canvas) {
    let (x, y) = (12.0, 6.5);
    c.haze(oval(x, y, 5.4, 4.2), 10.0, (6, 6), 0.8);
    c.on(path(f!("M{x} {} L{} {} L{} {y} L{} {} L{x} {} L{} {} L{} {y} L{} {}Z", y - 3.7, x + 1.2, y - 1.2, x + 4.1, x + 1.2, y + 1.2, y + 3.7, x - 1.2, y + 1.2, x - 4.1, x - 1.2, y - 1.2)), (12, 5), Lay { mat: Metal, size: 0.9, amount: 0.7, up: 2.0, ..LAY });
    c.metal(x, y, 1.2, [255.0, 210.0, 80.0]);
}

fn chin_strap(c: &mut Canvas) {
    let last = c.h as i32 - 2;
    c.on(rect(-1.0, if c.n == 1 { 6.0 } else { 5.0 }, 20.0, 8.0, 0.0), (1, last), Lay { mat: Leather, up: 3.0, ..LAY });
    c.seam_in(f!("M0 {} H{}", c.h - 0.8, c.w), more(c.at(1, last), 1.5, 20.0));
    if c.n == 1 {
        c.buckle([5.0, 5.9, 6.0, 3.1], (5, 6), 0.9, true);
    }
}

/// Picture `n` of the hats.
pub fn hat(n: usize, o: &Picture, s: usize) -> Drawn {
    if Canvas::has_only_one_colour(o) {
        return Canvas::plain(o, n, s);
    }
    let (base, mat, draw): ((i32, i32), Mat, fn(&mut Canvas)) = match n {
        1 | 2 => ((1, 1), Cloth, chin_strap),
        3 => ((3, 1), Cloth, bonnet),
        5 => ((1, 1), Plain, net),
        9 => ((1, 1), Cloth, grenade),
        13 => ((4, 2), Plain, straw),
        14 => ((1, 1), Cloth, cross_in_wreath),
        15 | 16 => ((1, 1), Cloth, front_piece),
        20 | 21 => ((1, 1), Plain, fur),
        22 => ((1, 1), Cloth, star_of_four),
        _ => ((0, 0), Cloth, |_| {}),
    };
    let mut c = Canvas::new(o, n, s, base, mat);
    draw(&mut c);
    c.done(FINISH)
}
