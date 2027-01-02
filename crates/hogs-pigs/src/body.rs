//! The finer pig, computed from the player's own model: rounded by subdivision that goes through every old corner; seams of skin, cloth and leather
//! stay edges, joints bend softly. What stands out or lies deep comes as a height for every picture; where it changes the net gets finer.
//! The reference in Python is `tools/finepig.py`; names and order are the same.

use crate::net::*;
use std::collections::{HashMap, HashSet};

pub type Point = [f64; 2];

/// A face of the original: three or four corners that go round, their points in the picture, and its number.
pub struct Face {
    pub corners: Vec<usize>,
    pub points: Vec<[u8; 2]>,
    pub picture: usize,
}

pub struct Model {
    /// The place beside its bone, and the bone.
    pub corners: Vec<([i16; 3], usize)>,
    pub faces: Vec<Face>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stuff {
    Skin,
    Cloth,
    Leather,
}

/// What the net has to know of a picture: its size in points and what it shows.
#[derive(Debug, Clone, Copy)]
pub struct Plate {
    pub size: [usize; 2],
    pub stuff: Stuff,
}

impl Plate {
    /// By the mean colour of what is there.
    pub fn of(size: [usize; 2], points: &[[u8; 4]]) -> Plate {
        let there: Vec<_> = points.iter().filter(|point| point[3] > 0).collect();
        let [r, g] = [0, 1].map(|i| there.iter().map(|point| f64::from(point[i])).sum::<f64>() / there.len().max(1) as f64);
        let stuff = if r > 190.0 && r > g * 1.1 { Stuff::Skin } else if r > g * 1.7 { Stuff::Leather } else { Stuff::Cloth };
        Plate { size, stuff }
    }
}

/// How far a picture stands out, in units of the model, `fine` times as fine as its points.
pub struct Height {
    pub fine: usize,
    pub wide: usize,
    pub high: usize,
    pub out: Vec<f32>,
}

impl Height {
    /// Cut off towards 0, as in the reference.
    fn at(&self, [x, y]: Point) -> f64 {
        let held = |v: f64, most: usize| ((v + 0.5) * self.fine as f64).clamp(0.0, (most - 1) as f64) as usize;
        f64::from(self.out[held(y, self.high) * self.wide + held(x, self.wide)])
    }
}

pub type Heights = HashMap<usize, Height>;

/// One corner of a triangle as the graphics card wants it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub place: [f32; 3],
    pub way: [f32; 3],
    /// In points of the picture, always a hair inside it.
    pub point: [f32; 2],
    pub picture: u32,
    pub bones: [u8; 4],
    /// Together 255.
    pub parts: [u8; 4],
}

/// Triangles, three corners each: first the body, then eyes, then mouth.
pub struct Finer {
    pub corners: Vec<Corner>,
    pub parts: [usize; 3],
}

const EYES: usize = 118;
const MOUTH: usize = 119;
const GROUND: f64 = 267.0;
const BAND: f64 = 250.0;
/// Glasses and tail: cards, seen from both sides.
const OPEN: [usize; 5] = [35, 59, 111, 112, 117];
/// Pictures that are bands: they stay straight.
const STRIPS: [usize; 13] = [6, 10, 16, 39, 48, 58, 61, 70, 71, 77, 80, 95, 116];
/// No place lies farther than this from the faces of the original.
const MARGIN: f64 = 6.0;

fn is_near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1.6
}

#[derive(Clone, Default)]
struct Net {
    v: Vec<Spot>,
    w: Vec<Weights>,
    f: Vec<[usize; 3]>,
    uv: Vec<[Point; 3]>,
    tx: Vec<usize>,
    crease: Creases,
    stiff: HashSet<usize>,
    loose: Vec<usize>,
}

struct Loose {
    corners: Vec<usize>,
    points: Vec<Point>,
    picture: usize,
}

/// A coat's tail is one sheet seen from both sides: both lie on the same corners. Each side gets its own, or they would push through each other.
fn two_sides(model: &Model, rest: &[Spot; BONES]) -> (Vec<Spot>, Vec<usize>, Vec<Loose>) {
    let mut v: Vec<Spot> = model.corners.iter().map(|&(place, bone)| add(place.map(f64::from), rest[bone])).collect();
    let mut bones: Vec<usize> = model.corners.iter().map(|corner| corner.1).collect();
    let p: Vec<[i64; 3]> = v.iter().map(|&v| whole(v)).collect();
    let mut out: Vec<Loose> = model.faces.iter().map(|face| Loose { corners: face.corners.clone(), points: face.points.iter().map(|p| p.map(f64::from)).collect(), picture: face.picture }).collect();
    let mut seen: HashMap<Vec<[i64; 3]>, usize> = HashMap::new();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for x in 0..out.len() {
        let corners = model.faces[x].corners.clone();
        let mut key: Vec<[i64; 3]> = corners.iter().map(|&i| p[i]).collect();
        key.sort_unstable();
        match seen.get(&key) {
            Some(&y) if !pairs.iter().any(|pair| pair.1 == y) => {
                pairs.push((x, y));
                let across = |corners: &[usize]| HashSet::from([p[corners[0]], p[corners[2]]]);
                // The same cut across as the other side has.
                if corners.len() == 4 && across(&corners) != across(&model.faces[y].corners) {
                    out[x].corners.rotate_left(1);
                    out[x].points.rotate_left(1);
                }
            }
            Some(_) => {}
            None => {
                seen.insert(key, x);
            }
        }
    }
    let way = |x: usize| -> HashSet<([i64; 3], [i64; 3])> {
        let corners = &out[x].corners;
        (0..corners.len()).map(|i| (p[corners[i]], p[corners[(i + 1) % corners.len()]])).collect()
    };
    // From sheet to sheet, so that all outer sides hang together and all inner ones.
    let mut inner = Vec::new();
    while !pairs.is_empty() {
        let (x, _) = pairs.remove(0);
        inner.push(x);
        let mut line = vec![x];
        while let Some(x) = line.pop() {
            let z = way(x);
            for q in pairs.clone() {
                for a in [q.0, q.1] {
                    let own = way(a);
                    if own.iter().any(|&(from, to)| z.contains(&(to, from))) && !own.iter().any(|edge| z.contains(edge)) {
                        pairs.retain(|&other| other != q);
                        inner.push(a);
                        line.push(a);
                        break;
                    }
                }
            }
        }
    }
    let mut own: HashMap<[i64; 3], (usize, usize)> = HashMap::new();
    for x in inner {
        for i in &mut out[x].corners {
            if own.get(&p[*i]).is_none_or(|own| own.1 != bones[*i]) {
                own.insert(p[*i], (v.len(), bones[*i]));
                v.push(v[*i]);
                bones.push(bones[*i]);
            }
            *i = own[&p[*i]].0;
        }
    }
    (v, bones, out)
}

fn area([a, b, c]: [Point; 3]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// The lowest ring of every foot is one strip of sole and welt, all the way round, in place of pieces that end at different heights; and where the
/// original has stretched one row of points over the side of a shoe, leather is laid on evenly.
fn shoes(n: &mut Net) {
    let is_black = n.tx.contains(&104);
    let (own, top) = if is_black { (104, 13.0) } else { (39, 8.0) };
    let v: Vec<[Spot; 3]> = n.f.iter().map(|face| face.map(|i| n.v[i])).collect();
    let all = |f: usize, is: fn(f64) -> bool| v[f].iter().all(|corner| is(corner[1]));
    let band: Vec<bool> = (0..v.len()).map(|f| all(f, |y| is_near(y, BAND) || is_near(y, GROUND)) && !all(f, |y| y > GROUND - 1.6) && !all(f, |y| y < BAND + 1.6)).collect();
    let under: Vec<bool> = (0..v.len()).map(|f| all(f, |y| y > GROUND - 1.6)).collect();
    for side in [-1.0, 1.0] {
        let faces: Vec<usize> = (0..v.len()).filter(|&f| { let z = v[f].iter().map(|c| c[2]).sum::<f64>() / 3.0; band[f] && z * side > 0.0 }).collect();
        let angle = |c: Spot| (c[2] - 54.0 * side).atan2((c[0] - 28.0) * 0.45);
        let mut ring: Vec<i64> = faces.iter().flat_map(|&f| v[f]).map(|c| (angle(c) * 10.0).round_ties_even() as i64).collect();
        ring.sort_unstable();
        ring.dedup();
        for f in faces {
            n.uv[f] = v[f].map(|c| {
                // The two rims have the same number of corners; every other column takes the far side of the strip.
                let off = |&k: &usize| (ring[k] as f64 / 10.0 - angle(c)).abs();
                let k = (0..ring.len()).reduce(|best, k| if off(&k) < off(&best) { k } else { best }).unwrap_or(0);
                [if k % 2 == 0 { 0.3 } else { 2.7 }, if is_near(c[1], GROUND) { top + 3.0 } else { top }]
            });
        }
    }
    for f in 0..v.len() {
        if band[f] {
            n.tx[f] = own;
        }
        if !is_black && under[f] {
            n.tx[f] = 40;
            n.uv[f] = v[f].map(|c| [((c[0] + 44.0) / 145.0 * 3.0).clamp(0.0, 3.0), ((c[2].abs() - 20.0) / 70.0 * 3.0).clamp(0.0, 3.0)]);
        }
    }
    // The back of the boot, one single point in the original: plain leather.
    let back: Vec<bool> = (0..v.len()).map(|f| (matches!(n.tx[f], 39 | 40) || n.tx[f] == 96 && area(n.uv[f]).abs() < 1e-6) && !band[f] && !under[f]).collect();
    for f in (0..v.len()).filter(|&f| back[f]) {
        n.tx[f] = 9;
        n.uv[f] = v[f].map(|c| [10.8 + ((c[2].abs() - 22.0) / 64.0).clamp(0.0, 1.0) * 4.2, ((c[1] - 185.0) / 65.0).clamp(0.0, 1.0) * 5.4]);
    }
    for f in 0..v.len() {
        let [a, b, c] = v[f];
        let wide = length(cross(less(b, a), less(c, a))) / 2.0;
        if n.tx[f] == 9 && area(n.uv[f]).abs() / 2.0 < wide / 32.0 * 0.35 && !band[f] && !under[f] && !back[f] {
            n.uv[f] = v[f].map(|c| [10.8 + ((c[0] + 44.0) / 145.0).clamp(0.0, 1.0) * 4.2, ((c[1] - 212.0) / 38.0).clamp(0.0, 1.0) * 8.0]);
        }
    }
}

/// How thick a heap of places is where it is thinnest: the root of the least eigenvalue of how they spread.
fn thinnest(x: &[Spot]) -> f64 {
    let mut m = [[0.0; 3]; 3];
    for x in x {
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += x[i] * x[j] / x.len() as f64;
            }
        }
    }
    for _ in 0..30 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if m[p][q].abs() < 1e-12 {
                continue;
            }
            let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for k in 0..3 {
                (m[k][p], m[k][q]) = (c * m[k][p] - s * m[k][q], s * m[k][p] + c * m[k][q]);
            }
            for k in 0..3 {
                (m[p][k], m[q][k]) = (c * m[p][k] - s * m[q][k], s * m[p][k] + c * m[q][k]);
            }
        }
    }
    (0..3).map(|i| m[i][i]).fold(f64::MAX, f64::min).max(0.0).sqrt()
}

/// Corners of parts that are one flat piece all by themselves, as the arms of the glasses.
fn cards(n: &Net) -> HashSet<usize> {
    let mut first: Vec<usize> = (0..n.v.len()).collect();
    loop {
        let mut next = first.clone();
        for face in &n.f {
            let least = face.map(|i| first[i]).into_iter().min().unwrap_or(0);
            face.iter().for_each(|&i| next[i] = next[i].min(least));
        }
        if next == first {
            break;
        }
        first = next;
    }
    let roots: HashSet<usize> = n.f.iter().map(|face| first[face[0]]).collect();
    let mut parts: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, root) in first.iter().enumerate().filter(|(_, root)| roots.contains(root)) {
        parts.entry(*root).or_default().push(i);
    }
    parts.into_values().filter(|part| {
        let middle = times(part.iter().fold([0.0; 3], |sum, &i| add(sum, n.v[i])), 1.0 / part.len() as f64);
        part.len() < 200 && thinnest(&part.iter().map(|&i| less(n.v[i], middle)).collect::<Vec<_>>()) < 0.6
    }).flatten().collect()
}

type Line = [[i64; 3]; 2];

impl Net {
    fn line(&self, (i, j): Edge) -> Line {
        let mut line = [whole(self.v[i]), whole(self.v[j])];
        line.sort_unstable();
        line
    }

    fn start(model: &Model, rest: &[Spot; BONES], plates: &[Plate], is_fine: bool) -> Net {
        let (v, bones, faces) = two_sides(model, rest);
        let mut n = Net { w: bones.iter().map(|&bone| std::array::from_fn(|i| f64::from(u8::from(i == bone)))).collect(), v, ..Net::default() };
        for face in &faces {
            let cuts: &[[usize; 3]] = if face.corners.len() == 4 { &[[0, 1, 2], [2, 3, 0]] } else { &[[0, 1, 2]] };
            for cut in cuts {
                let [a, b, c] = cut.map(|i| face.corners[i]);
                if a != b && b != c && a != c {
                    n.f.push([a, b, c]);
                    n.uv.push(cut.map(|i| face.points[i]));
                    n.tx.push(face.picture);
                }
            }
        }
        // The pictures were asked for before the strips were laid, also for faces that are only a line.
        if is_fine && faces.iter().any(|face| matches!(face.picture, 9 | 39 | 104)) {
            shoes(&mut n);
        }
        let ways: Vec<Spot> = n.f.iter().map(|face| {
            let [a, b, c] = face.map(|i| n.v[i]);
            let way = cross(less(b, a), less(c, a));
            times(way, 1.0 / length(way).max(1e-9))
        }).collect();
        let edges = Edges::of(&n.f);
        for (key, sides) in edges.iter() {
            let &[(f, _), (g, _)] = sides else {
                n.crease.insert(key, 9);
                continue;
            };
            let angle = dot(ways[f], ways[g]).clamp(-1.0, 1.0).acos().to_degrees();
            if plates[n.tx[f]].stuff != plates[n.tx[g]].stuff {
                n.crease.insert(key, if angle > 25.0 { 2 } else { 0 });
            } else if angle > 100.0 {
                n.crease.insert(key, 2);
            }
        }
        // A rim that lies on another part's edge: both stay on the same straight line, so the seam cannot open.
        let mut lines: HashMap<Line, Vec<(Edge, usize)>> = HashMap::new();
        for (key, sides) in edges.iter() {
            lines.entry(n.line(key)).or_default().push((key, sides.len()));
        }
        const CAPS: [usize; 10] = [0, 42, 72, 84, 17, 18, 62, 19, 20, 3];
        // An open rim lies against another part: it keeps its line; a cap's rim is free.
        for (key, sides) in edges.iter() {
            let picture = n.tx[sides[0].0];
            if sides.len() == 1 && lines[&n.line(key)].len() == 1 && !CAPS.contains(&picture) && !OPEN.contains(&picture) {
                n.stiff.extend([key.0, key.1]);
            }
        }
        let low: Vec<bool> = n.f.iter().map(|face| face.iter().all(|&i| n.v[i][1] > GROUND - 1.5)).collect();
        if is_fine && low.contains(&true) {
            n.loose = (0..n.v.len()).filter(|&i| is_near(n.v[i][1], BAND) || is_near(n.v[i][1], GROUND)).collect();
        }
        // A sole is flat and has a hard edge; the upper rim of the strip stays level.
        for (key, sides) in edges.iter() {
            if sides.len() == 2 && low[sides[0].0] != low[sides[1].0] || is_fine && is_near(n.v[key.0][1], BAND) && is_near(n.v[key.1][1], BAND) {
                n.crease.insert(key, 9);
            }
        }
        let flat = cards(&n);
        let keep = |keys: &mut dyn Iterator<Item = Edge>, n: &mut Net| for key in keys {
            n.crease.insert(key, 9);
            n.stiff.extend([key.0, key.1]);
        };
        // Glasses and tail stay flat and keep their outline.
        for (key, sides) in edges.iter() {
            if flat.contains(&key.0) || sides.iter().any(|&(f, _)| OPEN.contains(&n.tx[f])) {
                keep(&mut std::iter::once(key), &mut n);
            }
        }
        let spots: Vec<[[i64; 3]; 3]> = n.f.iter().map(|face| { let mut spots = face.map(|i| whole(n.v[i])); spots.sort_unstable(); spots }).collect();
        let mut often: HashMap<[[i64; 3]; 3], usize> = HashMap::new();
        spots.iter().for_each(|&spots| *often.entry(spots).or_default() += 1);
        let body: HashSet<[i64; 3]> = spots.iter().filter(|spots| often[*spots] < 2).flatten().copied().collect();
        for (line, parts) in lines.iter().filter(|(_, parts)| parts.len() > 1) {
            let open = parts.iter().filter(|part| part.1 == 1).count();
            // A sheet's rim that is sewn to the body, as a coat's tail under the pack; or a rim on another part's edge.
            if open == parts.len() && line.iter().all(|spot| body.contains(spot)) || open > 0 && open < parts.len() {
                keep(&mut parts.iter().map(|part| part.0), &mut n);
            }
        }
        n
    }

    /// The places, and the pictures along with them: where a picture goes on over an edge it is rounded with the skin, so a mouth stays a mouth.
    fn rounded(self, level: usize, has_strips: bool) -> Net {
        // A corner has one place, but may lie at several places of several pictures. Each of those is a wedge of its own.
        let mut numbers: HashMap<(usize, usize, [i64; 2]), usize> = HashMap::new();
        let mut u: Vec<Point> = Vec::new();
        let mut wf: Vec<[usize; 3]> = self.f.iter().zip(&self.uv).zip(&self.tx).map(|((face, points), &picture)| std::array::from_fn(|j| {
            *numbers.entry((face[j], picture, points[j].map(|v| (v * 1000.0).round_ties_even() as i64))).or_insert_with(|| {
                u.push(points[j]);
                u.len() - 1
            })
        })).collect();
        let mut uc = Creases::new();
        for (key, sides) in Edges::of(&self.f).iter() {
            if let Some(&crease @ 1..) = self.crease.get(&key) {
                sides.iter().for_each(|&(f, k)| { uc.insert(edge(wf[f][k], wf[f][(k + 1) % 3]), crease); });
            }
        }
        let edges = Edges::of(&wf);
        // A picture laid on mirrored is folded at that edge.
        for (key, sides) in edges.iter() {
            if sides.len() == 2 && area(self.uv[sides[0].0]) * area(self.uv[sides[1].0]) <= 0.0 {
                uc.insert(key, 3);
            }
        }
        if has_strips {
            let strip: HashSet<usize> = wf.iter().zip(&self.tx).filter(|(_, picture)| STRIPS.contains(picture)).flat_map(|(face, _)| *face).collect();
            edges.keys.iter().filter(|(a, b)| strip.contains(a) && strip.contains(b)).for_each(|&key| { uc.insert(key, 9); });
        }
        let mut stiff = self.stiff;
        let mut v = fit(&self.v, &self.f, &self.crease, &stiff);
        // A sole bows round its corners and does not reach for them.
        for &i in self.loose.iter().filter(|i| !stiff.contains(i)) {
            v[i] = add(times(self.v[i], 0.5), times(v[i], 0.5));
        }
        u = fit(&u, &wf, &uc, &HashSet::new());
        let (mut f, mut w, mut crease, mut flat) = (self.f, self.w, self.crease, self.v);
        for _ in 0..level {
            let edges = Edges::of(&f);
            halves(&mut flat, &edges);
            halves(&mut w, &edges);
            let new: Vec<usize> = edges.keys.iter().enumerate().filter(|(_, key)| crease.get(key) == Some(&9) && stiff.contains(&key.0) && stiff.contains(&key.1)).map(|(i, _)| v.len() + i).collect();
            stiff.extend(new);
            (v, f, crease) = step(&v, &f, &crease, &stiff);
            (u, wf, uc) = step(&u, &wf, &uc, &HashSet::new());
        }
        for (v, &flat) in v.iter_mut().zip(&flat) {
            let out = less(*v, flat);
            let far = length(out);
            *v = add(flat, times(out, MARGIN * (far / MARGIN).tanh() / far.max(1e-9)));
        }
        let many = 1 << (2 * level);
        Net { v, w, f, uv: wf.iter().map(|face| face.map(|i| u[i])).collect(), tx: self.tx.iter().flat_map(|&picture| std::iter::repeat_n(picture, many)).collect(), ..Net::default() }
    }

    /// Which corners lie on one spot, a tenth of a unit apart at most.
    fn groups(&self) -> (Vec<usize>, usize) {
        let mut numbers = HashMap::new();
        let groups = self.v.iter().map(|v| {
            let next = numbers.len();
            *numbers.entry(v.map(|v| (v * 10.0).round_ties_even() as i64)).or_insert(next)
        }).collect();
        (groups, numbers.len())
    }

    fn rim_groups(&self, groups: &[usize], count: usize) -> Vec<bool> {
        let mut rim = vec![false; count];
        for ((i, j), sides) in Edges::of(&self.f).iter() {
            if sides.len() != 2 {
                (rim[groups[i]], rim[groups[j]]) = (true, true);
            }
        }
        rim
    }

    /// Weights flow over the joints, so that an elbow is a bow and not a kink. An open edge goes straight from corner to corner, as the original's
    /// does in every pose.
    fn soften(&mut self, rounds: usize) {
        const AMOUNT: f64 = 0.5;
        let edges = Edges::of(&self.f);
        let (groups, count) = self.groups();
        let rim = self.rim_groups(&groups, count);
        let mut near = vec![0.0f64; self.v.len()];
        edges.keys.iter().for_each(|&(i, j)| { near[i] += 1.0; near[j] += 1.0; });
        let mut many = vec![0.0f64; count];
        groups.iter().for_each(|&group| many[group] += 1.0);
        let kept = self.w.clone();
        for _ in 0..rounds {
            let mut sum = vec![[0.0; BONES]; self.w.len()];
            for &(i, j) in &edges.keys {
                sum[i] = add(sum[i], self.w[j]);
                sum[j] = add(sum[j], self.w[i]);
            }
            let mut together = vec![[0.0; BONES]; count];
            for i in 0..self.w.len() {
                let flows = add(times(self.w[i], 1.0 - AMOUNT), times(sum[i], AMOUNT / near[i].max(1.0)));
                together[groups[i]] = add(together[groups[i]], flows);
            }
            for i in 0..self.w.len() {
                self.w[i] = if rim[groups[i]] { kept[i] } else { times(together[groups[i]], 1.0 / many[groups[i]]) };
            }
        }
        for w in &mut self.w {
            let mut four = [0.0; BONES];
            most_of(w).into_iter().for_each(|bone| four[bone] = w[bone]);
            let sum: f64 = four.iter().sum();
            *w = times(four, 1.0 / sum);
        }
    }

    /// How far each corner goes out: the mean of what the faces around it say; every picture has one voice, however many faces it has there.
    fn heights(&self, heights: &Heights) -> Vec<f64> {
        let mut by_picture: HashMap<usize, Vec<usize>> = HashMap::new();
        self.tx.iter().enumerate().for_each(|(f, &picture)| by_picture.entry(picture).or_default().push(f));
        let (mut sum, mut voices) = (vec![0.0; self.v.len()], vec![0.0f64; self.v.len()]);
        let mut pictures: Vec<_> = by_picture.into_iter().collect();
        pictures.sort_unstable_by_key(|&(picture, _)| picture);
        for (picture, faces) in pictures {
            let mut own: HashMap<usize, (f64, f64)> = HashMap::new();
            for f in faces {
                for k in 0..3 {
                    let own = own.entry(self.f[f][k]).or_default();
                    own.0 += heights.get(&picture).map_or(0.0, |height| height.at(self.uv[f][k]));
                    own.1 += 1.0;
                }
            }
            for (i, (out, many)) in own {
                sum[i] += out / many;
                voices[i] += 1.0;
            }
        }
        sum.iter().zip(voices).map(|(sum, voices)| sum / voices.max(1.0)).collect()
    }

    /// Edges over which the height changes are halved; a triangle is cut by how many of its edges are, so nothing gapes.
    fn refine(mut self, heights: &Heights) -> Net {
        const ROUNDS: usize = 3;
        /// Not 1.6: some pieces are just that high, and a rounding error would decide.
        const STEP: f64 = 1.55;
        const LEAST: f64 = 3.2;
        for _ in 0..ROUNDS {
            let h = self.heights(heights);
            let mut cut: HashMap<Edge, usize> = HashMap::new();
            let (mut nv, mut nw) = (Vec::new(), Vec::new());
            for ((i, j), sides) in Edges::of(&self.f).iter() {
                if length(less(self.v[i], self.v[j])) < LEAST * 2.0 {
                    continue;
                }
                let (f, k) = sides[0];
                let mut change = (h[i] - h[j]).abs();
                if let Some(height) = heights.get(&self.tx[f]) {
                    let (a, b) = (self.uv[f][k], self.uv[f][(k + 1) % 3]);
                    let on_it = [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| height.at(add(a, times(less(b, a), t))));
                    change = change.max(on_it.iter().copied().fold(f64::MIN, f64::max) - on_it.iter().copied().fold(f64::MAX, f64::min));
                }
                if change > STEP {
                    cut.insert((i, j), self.v.len() + nv.len());
                    nv.push(times(add(self.v[i], self.v[j]), 0.5));
                    nw.push(times(add(self.w[i], self.w[j]), 0.5));
                }
            }
            if cut.is_empty() {
                break;
            }
            let (mut faces, mut uv, mut tx) = (Vec::new(), Vec::new(), Vec::new());
            for (f, &face) in self.f.iter().enumerate() {
                let between: [Option<usize>; 3] = std::array::from_fn(|k| cut.get(&edge(face[k], face[(k + 1) % 3])).copied());
                let u = self.uv[f];
                let all: [usize; 6] = std::array::from_fn(|i| if i < 3 { face[i] } else { between[i - 3].unwrap_or(usize::MAX) });
                let points: [Point; 6] = std::array::from_fn(|i| if i < 3 { u[i] } else { times(add(u[i - 3], u[(i - 2) % 3]), 0.5) });
                let pieces: Vec<[usize; 3]> = match between.iter().flatten().count() {
                    0 => vec![[0, 1, 2]],
                    1 => {
                        let k = between.iter().position(Option::is_some).unwrap_or(0);
                        vec![[k, 3 + k, (k + 2) % 3], [3 + k, (k + 1) % 3, (k + 2) % 3]]
                    }
                    2 => {
                        let a = between.iter().position(Option::is_none).unwrap_or(0);
                        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                        vec![[c, 3 + c, 3 + b], [a, b, 3 + b], [a, 3 + b, 3 + c]]
                    }
                    _ => vec![[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]],
                };
                for piece in pieces {
                    faces.push(piece.map(|i| all[i]));
                    uv.push(piece.map(|i| points[i]));
                    tx.push(self.tx[f]);
                }
            }
            self.v.extend(nv);
            self.w.extend(nw);
            (self.f, self.uv, self.tx) = (faces, uv, tx);
        }
        self
    }

    /// Seams of two parts stay where they are; corners on one spot that look the same way move as one.
    fn relief(&mut self, heights: &Heights) {
        let ways = normals(&self.v, &self.f);
        let h = self.heights(heights);
        let (groups, count) = self.groups();
        let rim = self.rim_groups(&groups, count);
        let out: Vec<Spot> = (0..self.v.len()).map(|i| times(ways[i], if rim[groups[i]] { 0.0 } else { h[i] })).collect();
        let mut members = vec![Vec::new(); count];
        groups.iter().enumerate().for_each(|(i, &group)| members[group].push(i));
        for members in members {
            for &i in &members {
                let alike = members.iter().filter(|&&j| members.len() == 1 || dot(ways[i], ways[j]) > 0.2);
                let (sum, many) = alike.fold(([0.0; 3], 0.0f64), |(sum, many), &j| (add(sum, out[j]), many + 1.0));
                self.v[i] = add(self.v[i], times(sum, 1.0 / many.max(1.0)));
            }
        }
    }

    /// Where a part ends open, its rim goes on into the body, so that no slit shows when the parts are rounded each for itself.
    fn rims(&mut self, sheets: &HashSet<usize>) {
        const DEEP: f64 = 11.0;
        let edges = Edges::of(&self.f);
        let ways = normals(&self.v, &self.f);
        let mut often: HashMap<Line, usize> = HashMap::new();
        let mut ends: HashMap<usize, Vec<usize>> = HashMap::new();
        for (key, sides) in edges.iter().filter(|(_, sides)| sides.len() == 1) {
            *often.entry(self.line(key)).or_default() += 1;
            ends.entry(self.tx[sides[0].0]).or_default().extend([key.0, key.1]);
        }
        // Does another part lie against this rim?
        let is_beside = |v: &[Spot], (a, b): Edge, own: usize| {
            let middle = times(add(v[a], v[b]), 0.5);
            let reach = length(less(v[a], v[b])) / 2.0 + 7.0;
            ends.iter().any(|(&picture, ends)| picture != own && ends.iter().any(|&i| { let d = less(v[i], middle); dot(d, d) < reach * reach }))
        };
        let flat = cards(self);
        let mut deeper: HashMap<usize, usize> = HashMap::new();
        let first_new = self.v.len();
        for (key, sides) in edges.iter().filter(|(key, sides)| sides.len() == 1 && !flat.contains(&key.0)) {
            let (f, k) = sides[0];
            let picture = self.tx[f];
            let (a, b, c) = (self.f[f][k], self.f[f][(k + 1) % 3], self.f[f][(k + 2) % 3]);
            let (ua, ub) = (self.uv[f][k], self.uv[f][(k + 1) % 3]);
            let many = often[&self.line(key)];
            if OPEN.contains(&picture) {
                continue;
            }
            let [c, d] = if sheets.contains(&picture) && (many >= 3 || is_beside(&self.v[..first_new], key, picture)) {
                // A sheet sewn on, seen from both sides: it goes on a little under its neighbour, but only at the upper rim, where the body covers it.
                let along = less(self.v[b], self.v[a]);
                let long = dot(along, along);
                if long < 1e-6 {
                    continue;
                }
                let out = less(add(self.v[a], times(along, dot(less(self.v[c], self.v[a]), along) / long)), self.v[c]);
                let out = times(out, 1.0 / length(out).max(1e-6));
                if -out[1] < 0.6 {
                    continue;
                }
                let out = less(times(out, 9.0), times(add(ways[a], ways[b]), 0.9));
                [a, b].map(|i| {
                    self.v.push(add(self.v[i], out));
                    self.w.push(self.w[i]);
                    self.v.len() - 1
                })
            } else if many > 1 {
                continue;
            } else {
                [a, b].map(|i| *deeper.entry(i).or_insert_with(|| {
                    self.v.push(less(self.v[i], times(ways[i], DEEP)));
                    self.w.push(self.w[i]);
                    self.v.len() - 1
                }))
            };
            self.f.extend([[b, a, c], [b, c, d]]);
            self.uv.extend([[ub, ua, ua], [ub, ua, ub]]);
            self.tx.extend([picture; 2]);
        }
    }

    /// How far back the pig goes in its middle at this height: the last face that a line from behind meets.
    fn behind(&self, height: f64) -> f64 {
        let hits = self.f.iter().filter_map(|face| {
            let [a, b, c] = face.map(|i| self.v[i]);
            let (u, v, w) = (less(b, a), less(c, a), [height - a[1], 0.01 - a[2]]);
            let whole = u[1] * v[2] - u[2] * v[1];
            let (s, t) = ((w[0] * v[2] - w[1] * v[1]) / whole, (u[1] * w[1] - u[2] * w[0]) / whole);
            (whole.abs() > 1e-9 && s >= 0.0 && t >= 0.0 && s + t <= 1.0).then(|| a[0] + s * u[0] + t * v[0])
        });
        let last = hits.fold(f64::MAX, f64::min);
        if last == f64::MAX { -88.0 } else { last }
    }

    /// A real tail in place of the card with a painted one. It comes straight out of the middle of the behind, thick, bends up, and ends in one wide
    /// ring whose end passes beside its beginning. The ring looks back and up, to where the player's eye is, and a little aside.
    fn with_tail(&mut self, rings: usize, sides: usize) {
        const FOOT: f64 = 40.0;
        const INSIDE: f64 = 20.0;
        const STRAIGHT: f64 = 13.0;
        const BEND: f64 = 11.0;
        const RING: f64 = 18.5;
        const TURNS: f64 = 1.22;
        /// Where the ring looks, and how far it leans where it begins, in degrees.
        const LOOK: f64 = 24.0;
        const ASIDE: f64 = 8.0;
        const LEAN: f64 = 58.0;
        const PITCH: f64 = 0.14;
        const THICK: f64 = 7.4;
        const CARD: usize = 117;
        /// The picture of one colour that arms and head have, too.
        const SKIN: usize = 33;
        if !self.tx.contains(&CARD) {
            return;
        }
        let pictures = self.tx.clone();
        let mut kept = pictures.iter().map(|&picture| picture != CARD);
        self.f.retain(|_| kept.next().unwrap_or(true));
        let mut kept = pictures.iter().map(|&picture| picture != CARD);
        self.uv.retain(|_| kept.next().unwrap_or(true));
        self.tx.retain(|&picture| picture != CARD);
        let cloth = self.behind(FOOT);
        // Its neck reaches past what bulges out above it.
        let bulge = cloth - [0.0, 12.0, 24.0, 36.0].map(|up| self.behind(FOOT - up)).into_iter().fold(f64::MAX, f64::min);
        let neck = INSIDE + STRAIGHT + bulge;
        let [(look_sin, look_cos), (aside_sin, aside_cos), (lean_sin, lean_cos)] = [LOOK, ASIDE, LEAN].map(|angle| angle.to_radians().sin_cos());
        let unit = |a: Spot| times(a, 1.0 / length(a));
        let eye = [-look_cos * aside_cos, -look_sin, look_cos * aside_sin];
        let side = unit(cross(eye, [0.0, -1.0, 0.0]));
        let begins = add(times(cross(side, eye), lean_cos), times(side, lean_sin));
        let mut way = [-1.0, 0.0, 0.0];
        let bending = times(unit(cross(way, begins)), 1.0 / BEND);
        let ringing = unit(times(add(eye, times(begins, PITCH)), -1.0));
        let bend = dot(way, begins).acos() * BEND;
        let round = std::f64::consts::TAU * TURNS * RING * 0.86;
        let whole = neck + bend + round;
        let steps = rings * 8;
        let step = whole / (steps - 1) as f64;
        let mut line: Vec<Spot> = vec![[cloth + INSIDE, FOOT, 0.0]];
        for i in 0..steps - 1 {
            let x = (i as f64 + 0.5) * step;
            let turn = if x < neck {
                [0.0; 3]
            } else if x < neck + bend {
                bending
            } else {
                times(ringing, 1.0 / (RING * (1.0 - 0.28 * (x - neck - bend) / round)))
            };
            way = unit(add(way, times(cross(turn, way), step)));
            line.push(add(line[i], times(way, step)));
        }
        let middles: Vec<Spot> = (0..rings).map(|k| {
            let at = k as f64 / (rings - 1) as f64 * (steps - 1) as f64;
            let i = (at as usize).min(steps - 2);
            add(line[i], times(less(line[i + 1], line[i]), at - i as f64))
        }).collect();
        let first = self.v.len();
        let mut across = [0.0; 3];
        for (k, &middle) in middles.iter().enumerate() {
            let t = k as f64 / (rings - 1) as f64;
            let along = less(middles[(k + 1).min(rings - 1)], middles[k.saturating_sub(1)]);
            let along = times(along, 1.0 / length(along));
            if k == 0 {
                across = cross(along, [0.0, 1.0, 0.0]);
            }
            // Carried along, so the tube does not twist.
            across = less(across, times(along, dot(across, along)));
            across = times(across, 1.0 / length(across));
            let up = cross(along, across);
            let end = ((t - 0.965) / 0.035).clamp(0.0, 1.0);
            let root = (-((t - neck * 0.55 / whole) / 0.07).powi(2)).exp();
            let r = THICK * (1.0 + 0.22 * root) * (1.0 - 0.50 * t) * (1.0 - end * end).max(0.0).sqrt();
            for side in 0..sides {
                let (sin, cos) = (std::f64::consts::TAU * side as f64 / sides as f64).sin_cos();
                self.v.push(add(middle, add(times(across, cos * r), times(up, sin * r))));
                self.w.push(std::array::from_fn(|bone| if bone == 0 { 1.0 } else { 0.0 }));
            }
        }
        for ring in 0..rings - 1 {
            for side in 0..sides {
                let at = |ring: usize, side: usize| first + ring * sides + side % sides;
                let (a, b, c, d) = (at(ring, side), at(ring, side + 1), at(ring + 1, side), at(ring + 1, side + 1));
                self.f.extend([[a, c, b], [b, c, d]]);
                self.uv.extend([[[2.0; 2]; 3]; 2]);
                self.tx.extend([SKIN; 2]);
            }
        }
    }

    fn written(&self, plates: &[Plate]) -> Finer {
        let ways = normals(&self.v, &self.f);
        let part = |f: &usize| match self.tx[*f] { EYES => 1, MOUTH => 2, _ => 0 };
        let mut order: Vec<usize> = (0..self.f.len()).collect();
        order.sort_by_key(part);
        let mut parts = [0; 3];
        order.iter().for_each(|f| parts[part(f)] += 3);
        let corners = order.iter().flat_map(|&f| (0..3).map(move |k| (f, k))).map(|(f, k)| {
            let i = self.f[f][k];
            let bones = most_of(&self.w[i]);
            let mut weights = bones.map(|bone| (self.w[i][bone] * 255.0).round_ties_even() as i32);
            weights[0] += 255 - weights.iter().sum::<i32>();
            let [wide, high] = plates[self.tx[f]].size;
            // Beside a picture lies another one or nothing, and the game would show a hole there.
            let point = [self.uv[f][k][0].clamp(0.07, wide as f64 - 0.07) as f32, self.uv[f][k][1].clamp(0.07, high as f64 - 0.07) as f32];
            Corner { place: self.v[i].map(|v| v as f32), way: ways[i].map(|v| v as f32), point, picture: self.tx[f] as u32, bones: bones.map(|bone| bone as u8), parts: weights.map(|part| part as u8) }
        }).collect();
        Finer { corners, parts }
    }
}

/// The four bones that carry a corner most, the first first.
fn most_of(w: &Weights) -> [usize; 4] {
    let mut bones: [usize; BONES] = std::array::from_fn(|i| i);
    bones.sort_by(|&a, &b| w[b].total_cmp(&w[a]));
    std::array::from_fn(|i| bones[i])
}

/// A body. `rest`: where each bone is when the pig stands as its model was made. `plates`: the pictures of the nation's archive as they are in the
/// file, with a face's eyes at 118 and its mouth at 119. With `heights` every triangle becomes sixteen and more, without four.
pub fn body(model: &Model, rest: &[Spot; BONES], plates: &[Plate], heights: Option<&Heights>) -> Finer {
    let level = if heights.is_some() { 2 } else { 1 };
    let mut n = Net::start(model, rest, plates, true).rounded(level, true);
    // The welt lies level, whatever way the faces were cut.
    for f in 0..n.f.len() {
        let y = n.f[f].map(|i| n.v[i][1]);
        if matches!(n.tx[f], 39 | 104) && y.iter().all(|&y| y > BAND - 1.0) && !y.iter().all(|&y| y > GROUND - 1.0) {
            let top = if n.tx[f] == 104 { 13.0 } else { 8.0 };
            (0..3).for_each(|k| n.uv[f][k][1] = top + ((y[k] - BAND) / (GROUND - BAND)).clamp(0.0, 1.0) * 3.0);
        }
    }
    n.soften(3 * level);
    let plain = Net::start(model, rest, plates, false);
    let spots: Vec<[[i64; 3]; 3]> = plain.f.iter().map(|face| { let mut spots = face.map(|i| whole(plain.v[i])); spots.sort_unstable(); spots }).collect();
    let mut often: HashMap<[[i64; 3]; 3], usize> = HashMap::new();
    spots.iter().for_each(|&spots| *often.entry(spots).or_default() += 1);
    let sheets = spots.iter().zip(&plain.tx).filter(|(spots, _)| often[*spots] > 1).map(|(_, &picture)| picture).collect();
    if let Some(heights) = heights {
        n = n.refine(heights);
        n.relief(heights);
    }
    n.rims(&sheets);
    if level == 2 { n.with_tail(72, 12) } else { n.with_tail(30, 6) }
    n.written(plates)
}

/// A hat; it has no bones, its places are beside the head.
pub fn hat(model: &Model, name: &str, plates: &[Plate], heights: &Heights) -> Finer {
    let mut n = Net::start(model, &[[0.0; 3]; BONES], plates, false);
    n.peak(&name.to_lowercase());
    let mut n = n.rounded(2, false).refine(heights);
    n.relief(heights);
    let mut finer = n.written(plates);
    finer.parts = [finer.corners.len(), 0, 0];
    finer
}

impl Net {
    /// Corners by which one knows the hat stay corners: the front of the Japanese one, the top of the American one.
    fn peak(&mut self, name: &str) {
        let mut by_height: Vec<usize> = (0..self.v.len()).collect();
        by_height.sort_by(|&a, &b| self.v[a][1].total_cmp(&self.v[b][1]));
        if name == "am_h" || name == "am_hat" {
            self.stiff.insert(by_height[0]);
        }
        if name.starts_with("ja_ban") {
            let top: HashSet<usize> = by_height.into_iter().take(3).collect();
            for (i, j) in Edges::of(&self.f).keys {
                match (top.contains(&i), top.contains(&j)) {
                    (true, true) => { self.crease.insert((i, j), 9); }
                    (false, false) => {}
                    _ => { let crease = self.crease.entry((i, j)).or_insert(0); *crease = (*crease).max(1); }
                }
            }
            self.stiff.extend(top);
        }
    }
}
