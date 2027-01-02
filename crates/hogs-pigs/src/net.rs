//! A net of triangles and how it is rounded: subdivision that goes through the old corners.

use std::collections::{HashMap, HashSet};

pub type Spot = [f64; 3];
pub const BONES: usize = 15;
pub type Weights = [f64; BONES];
pub type Edge = (usize, usize);

pub fn edge(i: usize, j: usize) -> Edge {
    if i < j { (i, j) } else { (j, i) }
}

pub fn add<const D: usize>(a: [f64; D], b: [f64; D]) -> [f64; D] {
    std::array::from_fn(|i| a[i] + b[i])
}

pub fn less<const D: usize>(a: [f64; D], b: [f64; D]) -> [f64; D] {
    std::array::from_fn(|i| a[i] - b[i])
}

pub fn times<const D: usize>(a: [f64; D], by: f64) -> [f64; D] {
    a.map(|v| v * by)
}

pub fn dot<const D: usize>(a: [f64; D], b: [f64; D]) -> f64 {
    (0..D).map(|i| a[i] * b[i]).sum()
}

pub fn length<const D: usize>(a: [f64; D]) -> f64 {
    dot(a, a).sqrt()
}

pub fn cross(a: Spot, b: Spot) -> Spot {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn half<const D: usize>(a: [f64; D], b: [f64; D]) -> [f64; D] {
    times(add(a, b), 0.5)
}

/// A place in whole units, to find what lies on the same spot.
pub fn whole(a: Spot) -> [i64; 3] {
    a.map(|v| v.round_ties_even() as i64)
}

/// The edges in the order in which the faces name them, each with its faces and its number among their three.
pub struct Edges {
    pub keys: Vec<Edge>,
    pub sides: Vec<Vec<(usize, usize)>>,
    pub at: HashMap<Edge, usize>,
}

impl Edges {
    pub fn of(faces: &[[usize; 3]]) -> Edges {
        let mut edges = Edges { keys: Vec::new(), sides: Vec::new(), at: HashMap::new() };
        for (f, &[a, b, c]) in faces.iter().enumerate() {
            for (k, (i, j)) in [(a, b), (b, c), (c, a)].into_iter().enumerate() {
                let key = edge(i, j);
                let at = *edges.at.entry(key).or_insert_with(|| {
                    edges.keys.push(key);
                    edges.sides.push(Vec::new());
                    edges.keys.len() - 1
                });
                edges.sides[at].push((f, k));
            }
        }
        edges
    }

    pub fn iter(&self) -> impl Iterator<Item = (Edge, &[(usize, usize)])> {
        self.keys.iter().copied().zip(self.sides.iter().map(Vec::as_slice))
    }
}

/// How many more times an edge stays hard; 9: always.
pub type Creases = HashMap<Edge, u8>;

fn is_hard(edges: &Edges, creases: &Creases) -> Vec<bool> {
    edges.iter().map(|(key, sides)| creases.get(&key).is_some_and(|&crease| crease > 0) || sides.len() != 2).collect()
}

/// What each corner becomes: a sum of itself and those beside it. `to_the_end`: where it is after all steps, else after one.
struct Rules {
    parts: Vec<(usize, usize, f64)>,
    beside: Vec<Vec<usize>>,
}

impl Rules {
    fn new(count: usize, edges: &Edges, hard: &[bool], bound: &HashSet<usize>, to_the_end: bool) -> Rules {
        let (mut beside, mut along) = (vec![Vec::new(); count], vec![Vec::new(); count]);
        for (&(i, j), &hard) in edges.keys.iter().zip(hard) {
            beside[i].push(j);
            beside[j].push(i);
            if hard {
                along[i].push(j);
                along[j].push(i);
            }
        }
        let mut parts = Vec::new();
        for v in 0..count {
            let (k, is_bound) = (beside[v].len(), bound.contains(&v));
            if k == 0 {
                parts.push((v, v, 1.0));
            } else if along[v].len() == 2 && !is_bound {
                let part = if to_the_end { 1.0 / 6.0 } else { 1.0 / 8.0 };
                parts.extend([(v, v, 1.0 - 2.0 * part), (v, along[v][0], part), (v, along[v][1], part)]);
            } else if along[v].len() >= 2 || k < 3 || is_bound {
                parts.push((v, v, 1.0));
            } else {
                let many = k as f64;
                let mut part = if k > 3 { 3.0 / (8.0 * many) } else { 3.0 / 16.0 };
                if to_the_end {
                    part = 1.0 / (many + 3.0 / (8.0 * part));
                }
                parts.push((v, v, 1.0 - many * part));
                parts.extend(beside[v].iter().map(|&j| (v, j, part)));
            }
        }
        Rules { parts, beside }
    }

    fn go<const D: usize>(&self, x: &[[f64; D]]) -> Vec<[f64; D]> {
        let mut out = vec![[0.0; D]; x.len()];
        for &(to, from, part) in &self.parts {
            out[to] = add(out[to], times(x[from], part));
        }
        out
    }
}

/// Corners pushed out so that the smooth skin ends in the old ones: nothing shrinks.
pub fn fit<const D: usize>(v: &[[f64; D]], faces: &[[usize; 3]], creases: &Creases, stiff: &HashSet<usize>) -> Vec<[f64; D]> {
    const MOST: f64 = 0.24;
    const ROUNDS: usize = 24;
    let edges = Edges::of(faces);
    let rules = Rules::new(v.len(), &edges, &is_hard(&edges, creases), stiff, true);
    let mut x = v.to_vec();
    for _ in 0..ROUNDS {
        let end = rules.go(&x);
        for i in 0..v.len() {
            x[i] = add(x[i], times(less(v[i], end[i]), 0.8));
        }
    }
    (0..v.len()).map(|i| {
        let near = &rules.beside[i];
        let most = if near.is_empty() { 0.0 } else { MOST * near.iter().map(|&j| length(less(v[j], v[i]))).sum::<f64>() / near.len() as f64 };
        let out = less(x[i], v[i]);
        add(v[i], times(out, (most / length(out).max(1e-9)).min(1.0)))
    }).collect()
}

/// Every triangle becomes four.
pub fn step<const D: usize>(v: &[[f64; D]], faces: &[[usize; 3]], creases: &Creases, stiff: &HashSet<usize>) -> (Vec<[f64; D]>, Vec<[usize; 3]>, Creases) {
    let edges = Edges::of(faces);
    let hard = is_hard(&edges, creases);
    let count = v.len();
    let mut out = Rules::new(count, &edges, &hard, stiff, false).go(v);
    for (((i, j), sides), hard) in edges.iter().zip(hard) {
        out.push(if hard {
            half(v[i], v[j])
        } else {
            let [a, b] = [0, 1].map(|n| faces[sides[n].0][(sides[n].1 + 2) % 3]);
            add(times(add(v[i], v[j]), 0.375), times(add(v[a], v[b]), 0.125))
        });
    }
    let faces = faces.iter().flat_map(|&[a, b, c]| {
        let [ab, bc, ca] = [(a, b), (b, c), (c, a)].map(|(i, j)| count + edges.at[&edge(i, j)]);
        [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
    }).collect();
    let mut finer = Creases::new();
    for (&(i, j), &crease) in creases {
        if let (2.., Some(at)) = (crease, edges.at.get(&(i, j))) {
            let rest = if crease == 9 { 9 } else { crease - 1 };
            finer.insert((i, count + at), rest);
            finer.insert((j, count + at), rest);
        }
    }
    (out, faces, finer)
}

/// The places between the corners, for what is not rounded.
pub fn halves<const D: usize>(v: &mut Vec<[f64; D]>, edges: &Edges) {
    let new: Vec<_> = edges.keys.iter().map(|&(i, j)| half(v[i], v[j])).collect();
    v.extend(new);
}

pub fn normals(places: &[Spot], faces: &[[usize; 3]]) -> Vec<Spot> {
    let mut out = vec![[0.0; 3]; places.len()];
    for face in faces {
        let [a, b, c] = face.map(|i| places[i]);
        let way = times(cross(less(b, a), less(c, a)), -1.0);
        let way = times(way, 1.0 / length(way).max(1e-9));
        for (k, [p, q, r]) in [[a, b, c], [b, c, a], [c, a, b]].into_iter().enumerate() {
            let (u, v) = (less(q, p), less(r, p));
            let open = (dot(u, v) / (length(u) * length(v)).max(1e-9)).clamp(-1.0, 1.0).acos();
            out[face[k]] = add(out[face[k]], times(way, open));
        }
    }
    out.into_iter().map(|way| times(way, 1.0 / length(way).max(1e-9))).collect()
}
