//! Shapes as the tailor draws them: outlines with straight and bent sides, filled or as a line with round ends, and how much of every fine point
//! they cover.

type At = [f64; 2];

#[derive(Debug, Clone)]
struct Outline {
    points: Vec<At>,
    is_closed: bool,
}

/// All lengths in points of the original.
#[derive(Debug, Clone)]
pub struct Shape {
    outlines: Vec<Outline>,
    is_filled: bool,
    line: Option<f64>,
    /// Stitches: how long each is, and how far it is to the next.
    dashes: Option<(f64, f64)>,
    /// It takes away what was drawn before.
    is_hole: bool,
}

pub type Body = Vec<Shape>;

impl From<Shape> for Body {
    fn from(shape: Shape) -> Body {
        vec![shape]
    }
}

/// Curves are cut for eight fine points to one of the original.
const FINE: f64 = 8.0;

fn outlines(d: &str) -> Vec<Outline> {
    let mut out: Vec<Outline> = Vec::new();
    let mut rest = d;
    let mut way = 'M';
    let mut now = [0.0; 2];
    fn number(rest: &mut &str) -> Option<f64> {
        *rest = rest.trim_start_matches([' ', ',']);
        let mut has_dot = false;
        let end = rest.char_indices().find(|&(i, c)| !(c.is_ascii_digit() || c == '-' && i == 0 || c == '.' && !std::mem::replace(&mut has_dot, true))).map_or(rest.len(), |(i, _)| i);
        let (head, tail) = rest.split_at(end);
        *rest = tail;
        head.parse().ok()
    }
    loop {
        rest = rest.trim_start_matches([' ', ',']);
        let Some(first) = rest.chars().next() else { break };
        if first.is_ascii_alphabetic() {
            way = first;
            rest = &rest[1..];
            if way == 'Z' {
                if let Some(last) = out.last_mut() {
                    last.is_closed = true;
                    now = last.points[0];
                }
                continue;
            }
        }
        let mut next = || number(&mut rest).unwrap_or_else(|| panic!("no number in {d}"));
        let to = match way {
            'H' => [next(), now[1]],
            'V' => [now[0], next()],
            'h' => [now[0] + next(), now[1]],
            'l' => [now[0] + next(), now[1] + next()],
            'M' | 'L' => [next(), next()],
            'Q' => {
                let (bend, to) = ([next(), next()], [next(), next()]);
                let off = (now[0] - 2.0 * bend[0] + to[0]).hypot(now[1] - 2.0 * bend[1] + to[1]);
                let cuts = (off * FINE / 0.2).sqrt().ceil().clamp(1.0, 64.0) as usize;
                let line = &mut out.last_mut().expect("a path begins with M").points;
                line.extend((1..cuts).map(|i| {
                    let t = i as f64 / cuts as f64;
                    [0, 1].map(|k| (1.0 - t) * (1.0 - t) * now[k] + 2.0 * t * (1.0 - t) * bend[k] + t * t * to[k])
                }));
                to
            }
            _ => panic!("{way} in {d}"),
        };
        if way == 'M' {
            out.push(Outline { points: vec![to], is_closed: false });
            // What follows without a letter are lines.
            way = 'L';
        } else {
            let last = out.last_mut().expect("a path begins with M");
            if last.is_closed {
                out.push(Outline { points: vec![now, to], is_closed: false });
            } else {
                last.points.push(to);
            }
        }
        now = to;
    }
    out
}

fn filled(outlines: Vec<Outline>) -> Shape {
    Shape { outlines, is_filled: true, line: None, dashes: None, is_hole: false }
}

pub fn path(d: &str) -> Shape {
    filled(outlines(d))
}

pub fn line(d: &str, width: f64) -> Shape {
    Shape { is_filled: false, line: Some(width), ..path(d) }
}

pub fn stitched(d: &str, width: f64, long: f64, apart: f64) -> Shape {
    Shape { dashes: Some((long, apart)), ..line(d, width) }
}

fn arc(out: &mut Vec<At>, middle: At, [rx, ry]: [f64; 2], from: f64, by: f64) {
    let cuts = ((rx.max(ry) * FINE / 0.1).sqrt() * by.abs() / 2.0).ceil().clamp(2.0, 64.0) as usize;
    out.extend((0..=cuts).map(|i| {
        let angle = from + by * i as f64 / cuts as f64;
        [middle[0] + rx * angle.cos(), middle[1] + ry * angle.sin()]
    }));
}

/// With round corners.
pub fn rect(x: f64, y: f64, w: f64, h: f64, round: f64) -> Shape {
    if w <= 0.0 || h <= 0.0 {
        return filled(Vec::new());
    }
    let (rx, ry) = (round.min(w / 2.0), round.min(h / 2.0));
    let points = if round > 0.0 {
        use std::f64::consts::FRAC_PI_2 as QUARTER;
        let mut points = Vec::new();
        let corners = [[x + w - rx, y + ry], [x + w - rx, y + h - ry], [x + rx, y + h - ry], [x + rx, y + ry]];
        corners.into_iter().zip([-QUARTER, 0.0, QUARTER, 2.0 * QUARTER]).for_each(|(middle, from)| arc(&mut points, middle, [rx, ry], from, QUARTER));
        points
    } else {
        vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
    };
    filled(vec![Outline { points, is_closed: true }])
}

pub fn oval(x: f64, y: f64, rx: f64, ry: f64) -> Shape {
    let mut points = Vec::new();
    arc(&mut points, [x, y], [rx, ry], 0.0, std::f64::consts::TAU);
    filled(vec![Outline { points, is_closed: true }])
}

pub fn dot(x: f64, y: f64, r: f64) -> Shape {
    oval(x, y, r, r)
}

pub fn ring(x: f64, y: f64, rx: f64, ry: f64, width: f64) -> Shape {
    Shape { is_filled: false, line: Some(width), ..oval(x, y, rx, ry) }
}

/// An oval about its own middle, turned by so many degrees and then put at a place.
pub fn leaf(x: f64, y: f64, rx: f64, ry: f64, degrees: f64) -> Shape {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let mut shape = oval(0.0, 0.0, rx, ry);
    shape.outlines[0].points.iter_mut().for_each(|p| *p = [x + p[0] * cos - p[1] * sin, y + p[0] * sin + p[1] * cos]);
    shape
}

impl Shape {
    pub fn hole(self) -> Shape {
        Shape { is_hole: true, ..self }
    }

    /// The same with a line around it. What is a line already keeps its width.
    pub fn outlined(&self, width: f64) -> Shape {
        Shape { line: self.line.or(Some(width)), ..self.clone() }
    }

    /// Only its outline.
    pub fn around(&self, width: f64) -> Shape {
        Shape { is_filled: false, line: Some(width), ..self.clone() }
    }

    pub fn dashed(self, long: f64, apart: f64) -> Shape {
        Shape { dashes: Some((long, apart)), ..self }
    }
}

/// The pieces of a line between its gaps.
fn cut(outline: &Outline, (long, apart): (f64, f64)) -> Vec<Outline> {
    let mut points = outline.points.clone();
    if outline.is_closed {
        points.push(points[0]);
    }
    let (mut out, mut piece) = (Vec::new(), vec![points[0]]);
    let (mut is_on, mut left) = (true, long);
    for pair in points.windows(2) {
        let [mut a, b] = [pair[0], pair[1]];
        loop {
            let far = (b[0] - a[0]).hypot(b[1] - a[1]);
            if far < left {
                left -= far;
                if is_on {
                    piece.push(b);
                }
                break;
            }
            a = [0, 1].map(|k| a[k] + (b[k] - a[k]) * left / far.max(1e-12));
            if is_on {
                piece.push(a);
                out.push(Outline { points: std::mem::take(&mut piece), is_closed: false });
            } else {
                piece = vec![a];
            }
            is_on = !is_on;
            left = if is_on { long } else { apart };
        }
    }
    if is_on && !piece.is_empty() {
        out.push(Outline { points: piece, is_closed: false });
    }
    out
}

/// A line as shapes that all go round the same way: a board for every stretch, a disc at every corner and end.
fn boards(outline: &Outline, width: f64, out: &mut Vec<Vec<At>>) {
    let r = width / 2.0;
    let count = outline.points.len();
    for &at in &outline.points {
        let mut disc = Vec::new();
        arc(&mut disc, at, [r, r], 0.0, std::f64::consts::TAU);
        out.push(disc);
    }
    let last = if outline.is_closed { count } else { count - 1 };
    for i in 0..last {
        let (a, b) = (outline.points[i], outline.points[(i + 1) % count]);
        let far = (b[0] - a[0]).hypot(b[1] - a[1]);
        if far > 1e-9 {
            let [x, y] = [(b[1] - a[1]) * r / far, -(b[0] - a[0]) * r / far];
            out.push(vec![[a[0] + x, a[1] + y], [b[0] + x, b[1] + y], [b[0] - x, b[1] - y], [a[0] - x, a[1] - y]]);
        }
    }
}

/// So many lines across each fine point are looked at.
const LINES: usize = 8;

fn cover(loops: &[Vec<At>], [w, h]: [usize; 2], s: f64, mut out: impl FnMut(usize, f32)) {
    let mut crossings: Vec<Vec<(f64, i32)>> = vec![Vec::new(); h * LINES];
    let scale = s * LINES as f64;
    for points in loops {
        for i in 0..points.len() {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            let (top, low, way) = if a[1] < b[1] { (a, b, 1) } else { (b, a, -1) };
            let line = |y: f64| (y * scale - 0.5).ceil().clamp(0.0, (h * LINES) as f64) as usize;
            let steep = (low[0] - top[0]) / (low[1] - top[1]);
            for (k, crossings) in crossings[line(top[1])..line(low[1])].iter_mut().enumerate() {
                let y = ((line(top[1]) + k) as f64 + 0.5) / scale;
                crossings.push(((top[0] + (y - top[1]) * steep) * s, way));
            }
        }
    }
    let mut row = vec![0.0f32; w];
    for y in 0..h {
        row.fill(0.0);
        let mut is_any = false;
        for crossings in &mut crossings[y * LINES..][..LINES] {
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut wound, mut from) = (0, 0.0);
            for &(x, way) in crossings.iter() {
                if wound == 0 {
                    from = x;
                }
                wound += way;
                if wound == 0 {
                    let (a, b) = (from.clamp(0.0, w as f64), x.clamp(0.0, w as f64));
                    if b > a {
                        is_any = true;
                        let (first, last) = (a as usize, (b as usize).min(w - 1));
                        if first == last {
                            row[first] += (b - a) as f32;
                        } else {
                            row[first] += (first as f64 + 1.0 - a) as f32;
                            row[first + 1..last].iter_mut().for_each(|v| *v += 1.0);
                            row[last] += (b - last as f64) as f32;
                        }
                    }
                }
            }
        }
        if is_any {
            row.iter().enumerate().filter(|(_, v)| **v > 0.0).for_each(|(x, v)| out(y * w + x, (v / LINES as f32).min(1.0)));
        }
    }
}

/// How much of every fine point is covered, 0 to 1.
pub fn mask(body: &[Shape], [w, h]: [usize; 2], s: usize) -> Vec<f32> {
    let size = [w * s, h * s];
    let mut out = vec![0.0f32; size[0] * size[1]];
    for shape in body {
        let mut lay = |loops: &[Vec<At>]| cover(loops, size, s as f64, |i, part| if shape.is_hole { out[i] *= 1.0 - part } else { out[i] += (1.0 - out[i]) * part });
        if shape.is_filled {
            lay(&shape.outlines.iter().map(|outline| outline.points.clone()).collect::<Vec<_>>());
        }
        if let Some(width) = shape.line {
            let mut loops = Vec::new();
            for outline in &shape.outlines {
                match shape.dashes {
                    Some(dashes) => cut(outline, dashes).iter().for_each(|piece| boards(piece, width, &mut loops)),
                    None => boards(outline, width, &mut loops),
                }
            }
            lay(&loops);
        }
    }
    out
}
