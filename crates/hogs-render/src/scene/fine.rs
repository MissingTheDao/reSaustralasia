//! The pictures of the ground four times as fine as the game has them, made from the player's own files while a battle is loaded.
//!
//! The method is that of the ground in FrontschweinCore by RatchCore (MIT licence, see `LICENCE-FRONTSCHWEINCORE.txt`), and so are its measures: the
//! pattern of dots that 16 colours need is calmed down, the picture is enlarged along smooth curves, and gets what it is too small for: blades of
//! grass, small stones, grain of snow, glints on water.
//!
//! There every picture is enlarged by itself. Here each is made once for every way it lies on this map. So its rim knows what lies beside it, the
//! new structure goes on from tile to tile, and its light comes from the same side everywhere, however a picture is turned.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hogs_paint::{Around, Painter, Style, M, PD};

use super::textures::{Points, Spot};

/// Points along a side of a picture as the game has it, and how many of ours are one of them.
pub const SMALL: usize = 32;
const FINER: usize = 4;
pub const SIDE: usize = SMALL * FINER;
/// So much of what lies beside a picture is looked at, in points of the game, and so much of it stays around the picture on its sheet, in ours.
const AROUND: usize = 6;
const PADDED: usize = SMALL + 2 * AROUND;
/// The painted ones need more of it, or what lies beside them gets into the smaller pictures.
const RIM: usize = 8;
const PAINTED_RIM: usize = 16;
const CELLS_WIDE: usize = 16;
/// Painted tiles of the same way can have different middles, so that they do not look like one stamp. With so many cells there are no more of them.
const MOST_PAINTED: usize = 700;
/// The picture itself and smaller ones for what is far away. In the smallest the rim is a single point wide.
pub const LEVELS: usize = 4;

/// Points that differ by no more are the same surface, in all three parts of the colour together.
const ALIKE: f32 = 72.0;

/// A picture of the ground before it is made finer.
#[derive(Clone)]
pub struct Source {
    pub points: Points,
    /// Its colours before a mission has dyed them: by these one knows grass from earth.
    pub plain: Vec<[u8; 3]>,
    /// Nothing of it is drawn.
    pub is_hole: bool,
}

/// A battle goes on.
static IS_BATTLE: AtomicBool = AtomicBool::new(false);

/// So many threads paint at once, never more than 8. Before a battle one place of the processor stays free for the page that is shown; a battle gets half.
pub(super) fn hands() -> usize {
    let all = std::thread::available_parallelism().map_or(1, |count| count.get());
    (if IS_BATTLE.load(Ordering::Relaxed) { all / 2 } else { all - 1 }).clamp(1, 8)
}

pub(super) fn set_battle(goes_on: bool) {
    IS_BATTLE.store(goes_on, Ordering::Relaxed);
}

/// How much finer the ground is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fineness {
    /// The game's own pictures, larger and with more in them.
    Finer,
    /// Painted anew after them.
    Painted,
}

/// How a picture lies on the map: its number, and how it is turned.
pub type Way = (usize, u8);

/// What is to be made.
pub struct Wanted<'a> {
    pub sources: &'a [Source],
    /// What every tile shows, row by row, and how many are in a row.
    pub tiles: &'a [Way],
    pub wide: usize,
    /// Tiles on which nothing grows and no stones lie, such as walls and planks.
    pub is_bare: &'a [bool],
    /// These pictures lie beside themselves, as those of the sea. They come first.
    pub seas: usize,
    pub fineness: Fineness,
    /// The name of the map's files: some have a style of their own.
    pub map: &'a str,
    /// For a way that a picture lies: which point of it is where. See [`super::ground::turned`].
    pub turned: fn(u8) -> [usize; 4],
}

/// The finer pictures on one sheet.
pub struct Fine {
    pub size: [usize; 2],
    /// Red, green, blue and how solid, row by row; each half as wide as the one before.
    pub levels: Vec<Vec<u8>>,
    pub spots: Vec<Spot>,
    ways: BTreeMap<Way, usize>,
    /// The picture of each cell.
    pictures: Vec<usize>,
    /// For every tile as it was at the beginning what it shows, and by which cell.
    places: Vec<(Way, usize)>,
}

#[derive(Clone, Copy, Default)]
struct Point {
    colour: [f32; 3],
    plain: [f32; 3],
    solid: f32,
}

/// What a point of the ground can be made of.
#[derive(Clone, Copy)]
enum Kind {
    Grass,
    Earth,
    Snow,
    Water,
}

const KINDS: usize = 4;

/// What takes part when a picture is enlarged: three parts of the colour, how solid it is, and how much of each kind.
const PARTS: usize = 4 + KINDS;
const COLOURS: usize = 3;
const SOLID: usize = 3;

type Padded<T> = Vec<T>;

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum()
}

fn mean(points: impl Iterator<Item = [f32; 3]>) -> Option<[f32; 3]> {
    let (sum, count) = points.fold(([0.0; 3], 0), |(sum, count), point| ([0, 1, 2].map(|i| sum[i] + point[i]), count + 1));
    (count > 0).then(|| sum.map(|part| part / count as f32))
}

/// The points of a picture as it lies on the map: the smallest `x` left, the largest `z` above.
fn as_it_lies(source: &Source, turned: [usize; 4]) -> Vec<Point> {
    const LAST: i32 = SMALL as i32 - 1;
    const ENDS: [[i32; 2]; 4] = [[0, 0], [LAST, 0], [LAST, LAST], [0, LAST]];
    let [begin, across, _, down] = turned.map(|i| ENDS[i]);
    let step = |end: [i32; 2], i: usize| (end[i] - begin[i]) / LAST;
    (0..SMALL * SMALL).map(|at| {
        let (u, v) = ((at % SMALL) as i32, (at / SMALL) as i32);
        let [x, y] = [0, 1].map(|i| (begin[i] + u * step(across, i) + v * step(down, i)) as usize);
        let from = y * SMALL + x;
        let [red, green, blue, solid] = source.points.points[from];
        Point {
            colour: [red, green, blue].map(f32::from),
            plain: source.plain[from].map(f32::from),
            solid: if source.is_hole { 0.0 } else { f32::from(solid) / 255.0 },
        }
    }).collect()
}

/// A picture with what usually lies beside it on this map. Where that is another surface, the picture's own edge goes on, unless it is the same picture
/// everywhere (`is_one`). `reach`: so many points around it.
fn with_neighbours(own: &[Point], beside: &[[Option<&[Point]>; 9]], is_one: bool, reach: usize) -> Padded<Point> {
    let padded = SMALL + 2 * reach;
    let inside = |at: usize| (at.max(reach) - reach).min(SMALL - 1);
    (0..padded * padded).map(|at| {
        let (x, y) = (at % padded, at / padded);
        let edge = own[inside(y) * SMALL + inside(x)];
        // Left, here, right; and where that is in the other picture, and the point of it that touches ours.
        let side = |at: usize| if at < reach { 0 } else if at < reach + SMALL { 1 } else { 2 };
        let there = |at: usize| (at + SMALL - reach) % SMALL;
        let touching = |at: usize| match side(at) { 0 => SMALL - 1, 1 => there(at), _ => 0 };
        let number = side(y) * 3 + side(x);
        if number == 4 {
            return edge;
        }
        let others = || beside.iter().filter_map(|around| around[number]);
        let fits = |other: &&[Point]| {
            let near = other[touching(y) * SMALL + touching(x)];
            near.solid > 0.0 && edge.solid > 0.0 && (is_one || distance(near.plain, edge.plain) <= ALIKE)
        };
        let fitting = || others().filter(fits).map(|other| other[there(y) * SMALL + there(x)]).filter(|point| point.solid > 0.0);
        let count = others().count();
        Point {
            colour: mean(fitting().map(|point| point.colour)).unwrap_or(edge.colour),
            plain: mean(fitting().map(|point| point.plain)).unwrap_or(edge.plain),
            solid: if count == 0 { edge.solid } else { others().map(|other| other[there(y) * SMALL + there(x)].solid).sum::<f32>() / count as f32 },
        }
    }).collect()
}

fn around(at: usize) -> impl Iterator<Item = usize> {
    let (x, y) = ((at % PADDED) as i32, (at / PADDED) as i32);
    let inside = |v: i32| v.clamp(0, PADDED as i32 - 1) as usize;
    (0..9).map(move |i| inside(y + i / 3 - 1) * PADDED + inside(x + i % 3 - 1))
}

/// 16 colours are mixed by dots. Each point goes half the way to the mean of those around it, in which each counts the less the less it is like it. An
/// edge stays one, and a fine line, such as the joint between two stones, nearly so.
fn calm(points: &[Point]) -> Padded<Point> {
    let mut calmed: Vec<Point> = points.iter().enumerate().map(|(at, point)| {
        let counts = |other: &Point| if other.solid > 0.0 { (1.0 - distance(other.plain, point.plain) / ALIKE).max(0.0) } else { 0.0 };
        let half = |own: [f32; 3], of: fn(&Point) -> [f32; 3]| {
            let (mut sum, mut all) = ([0.0; 3], 0.0);
            for other in around(at).map(|i| &points[i]) {
                let count = counts(other);
                sum = [0, 1, 2].map(|i| sum[i] + of(other)[i] * count);
                all += count;
            }
            if all > 0.0 { [0, 1, 2].map(|i| (own[i] + sum[i] / all) / 2.0) } else { own }
        };
        Point { colour: half(point.colour, |p| p.colour), plain: half(point.plain, |p| p.plain), ..*point }
    }).collect();
    // That makes what is drawn a little paler, too. A drawing is what is left without the dots, so the means around each point show how much.
    for _ in 0..2 {
        let (meant, is) = (blurred(points), blurred(&calmed));
        for ((point, meant), is) in calmed.iter_mut().zip(meant).zip(is) {
            point.colour = [0, 1, 2].map(|i| point.colour[i] + meant[i] - is[i]);
        }
    }
    calmed
}

/// The mean colour of each point and those around it.
fn blurred(points: &[Point]) -> Padded<[f32; 3]> {
    points.iter().enumerate().map(|(at, point)| mean(around(at).map(|i| &points[i]).filter(|other| other.solid > 0.0).map(|other| other.colour)).unwrap_or(point.colour)).collect()
}

/// How many stones and spots may come onto earth, from a third to all of them: few where the game's picture is smooth. That is what makes a path one.
fn unevenness(points: &[Point]) -> Padded<f32> {
    /// Steps of brightness by which a point differs from those around it: on a path, and on usual earth.
    const SMOOTH: f32 = 1.5;
    const USUAL: f32 = 4.0;
    const LEAST: f32 = 0.33;
    let light = |colour: [f32; 3]| colour.iter().sum::<f32>() / 3.0;
    let means: Vec<f32> = (0..points.len()).map(|at| around(at).map(|i| light(points[i].plain)).sum::<f32>() / 9.0).collect();
    let steps: Vec<f32> = points.iter().zip(&means).map(|(point, mean)| (light(point.plain) - mean).abs()).collect();
    let wider = |of: &[f32]| -> Vec<f32> { (0..of.len()).map(|at| around(at).map(|i| of[i]).sum::<f32>() / 9.0).collect() };
    wider(&wider(&steps)).into_iter().map(|steps| LEAST + (1.0 - LEAST) * ((steps - SMOOTH) / (USUAL - SMOOTH)).clamp(0.0, 1.0)).collect()
}

/// A point one can see through has no colour of its own. It gets that of those beside it, or a dark rim would show.
fn spread(points: &mut [Point]) {
    /// Farther than the curves reach.
    const ROUNDS: usize = 3;
    let mut has_colour: Vec<bool> = points.iter().map(|point| point.solid > 0.0).collect();
    for _ in 0..ROUNDS {
        let found: Vec<_> = (0..points.len()).filter(|&at| !has_colour[at]).filter_map(|at| {
            let known = || around(at).filter(|&i| has_colour[i]);
            Some((at, mean(known().map(|i| points[i].colour))?, mean(known().map(|i| points[i].plain))?))
        }).collect();
        for (at, colour, plain) in found {
            (points[at].colour, points[at].plain, has_colour[at]) = (colour, plain, true);
        }
    }
}

/// How much of each kind a colour is, all together 1. Paint, which is green without any red, is none of them.
fn kinds_of([red, green, blue]: [f32; 3]) -> [f32; KINDS] {
    let light = (red + green + blue) / 3.0;
    let part = |v: f32| (v / 256.0).clamp(0.0, 1.0);
    let snow = part((light - 150.0) * 6.0);
    let water = part((blue - red - 10.0) * 8.0) * (1.0 - snow);
    let grass = part((green - red + 4.0) * 12.0) * (1.0 - snow - water);
    let mut kinds = [0.0; KINDS];
    kinds[Kind::Snow as usize] = snow;
    kinds[Kind::Water as usize] = water;
    kinds[Kind::Grass as usize] = grass;
    kinds[Kind::Earth as usize] = 1.0 - snow - water - grass;
    let natural = 1.0 - part((green - 4.0 * red.max(blue) - 10.0) * 8.0);
    kinds.map(|kind| kind * natural)
}

/// What the points of the game around one of ours count: along a curve for colours (Catmull and Rom), straight for everything else.
fn weights(fine: usize) -> (i32, [f32; 4], [f32; 4]) {
    let at = (fine as f32 + 0.5) / FINER as f32 - 0.5;
    let (first, t) = (at.floor() as i32 - 1, at - at.floor());
    let curve = [
        ((-t + 2.0) * t - 1.0) * t / 2.0,
        ((3.0 * t - 5.0) * t * t + 2.0) / 2.0,
        ((-3.0 * t + 4.0) * t + 1.0) * t / 2.0,
        (t - 1.0) * t * t / 2.0,
    ];
    (first, curve, [0.0, 1.0 - t, t, 0.0])
}

/// The picture with its rim, in our points.
fn enlarge(points: &[[f32; PARTS]], rim: usize) -> Vec<[f32; PARTS]> {
    let cell = SIDE + 2 * rim;
    let along: Vec<_> = (0..cell).map(|at| {
        // The rim begins before the picture.
        let at = at + AROUND * FINER - rim;
        let (first, curve, straight) = weights(at % FINER);
        ((at / FINER) as i32 + first, curve, straight)
    }).collect();
    let mix = |(first, curve, straight): &(i32, [f32; 4], [f32; 4]), point: &dyn Fn(usize) -> [f32; PARTS]| {
        let mut sum = [0.0; PARTS];
        for i in 0..4 {
            let from = point((first + i as i32) as usize);
            for (part, sum) in sum.iter_mut().enumerate() {
                *sum += from[part] * if part < COLOURS { curve[i] } else { straight[i] };
            }
        }
        sum
    };
    let wide: Vec<[f32; PARTS]> = (0..PADDED * cell).map(|at| mix(&along[at % cell], &|x| points[at / cell * PADDED + x])).collect();
    (0..cell * cell).map(|at| mix(&along[at / cell], &|y| wide[y * cell + at % cell])).collect()
}

/// Structure for each kind of ground, to be added to its brightness. It begins anew after the width of a tile, so it goes on from one to the next, and
/// takes nothing from and gives nothing to the brightness of a whole tile.
struct Patterns {
    kinds: [Vec<f32>; KINDS],
    /// Over everything.
    grain: Vec<f32>,
}

/// Always the same numbers.
struct Lot(u32);

impl Lot {
    fn below(&mut self, end: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % end
    }
}

/// From -128 to 127, always the same at the same place.
fn noise(x: usize, y: usize, seed: u32) -> f32 {
    let mixed = (x as u32).wrapping_mul(374_761_393).wrapping_add((y as u32).wrapping_mul(668_265_263)).wrapping_add(seed.wrapping_mul(974_634_777));
    let mixed = (mixed ^ mixed >> 13).wrapping_mul(1_274_126_177);
    ((mixed ^ mixed >> 16) & 255) as f32 - 128.0
}

/// Spots of this width.
fn cloudy(x: usize, y: usize, width: usize, seed: u32) -> f32 {
    let count = SIDE / width;
    let (column, row) = (x / width, y / width);
    let [across, down] = [x, y].map(|at| (at % width) as f32 / width as f32);
    let corner = |i: usize, k: usize| noise((column + i) % count, (row + k) % count, seed);
    let between = |a: f32, b: f32, part: f32| a + (b - a) * part;
    between(between(corner(0, 0), corner(1, 0), across), between(corner(0, 1), corner(1, 1), across), down)
}

impl Patterns {
    fn new() -> Patterns {
        let ground = |brightness: &dyn Fn(usize, usize) -> f32| -> Vec<f32> { (0..SIDE * SIDE).map(|at| brightness(at % SIDE, at / SIDE)).collect() };
        let mut grass = ground(&|x, y| cloudy(x, y, 8, 11) / 12.0);
        // Large spots would cover a faint path.
        let mut earth = ground(&|x, y| cloudy(x, y, 16, 23) / 32.0 + cloudy(x, y, 4, 41) / 14.0);
        let snow = ground(&|x, y| cloudy(x, y, 16, 57) / 16.0 + noise(x, y, 5) / 24.0);
        let mut water = ground(&|x, y| cloudy(x, y, 32, 71) / 14.0 + cloudy(x, y, 16, 89) / 18.0);
        let put = |pattern: &mut Vec<f32>, x: i32, y: i32, value: f32, part: f32| {
            let [x, y] = [x, y].map(|at| at.rem_euclid(SIDE as i32) as usize);
            let point = &mut pattern[y * SIDE + x];
            *point += (value - *point) * part.clamp(0.0, 1.0);
        };
        // A line with soft edges. Its brightness goes from one end to the other.
        let stroke = |pattern: &mut Vec<f32>, from: [f32; 2], way: [f32; 2], bright: [f32; 2]| {
            const HALF_WIDTH: f32 = 0.45;
            let length = way[0].hypot(way[1]);
            let reach = length.ceil() as i32 + 1;
            let first = from.map(|at| at.floor() as i32);
            for (y, x) in (first[1] - reach..=first[1] + reach).flat_map(|y| (first[0] - reach..=first[0] + reach).map(move |x| (y, x))) {
                let to = [x as f32 - from[0], y as f32 - from[1]];
                let along = ((to[0] * way[0] + to[1] * way[1]) / (length * length)).clamp(0.0, 1.0);
                let aside = (to[0] - way[0] * along).hypot(to[1] - way[1] * along);
                put(pattern, x, y, bright[0] + (bright[1] - bright[0]) * along, HALF_WIDTH + 0.5 - aside);
            }
        };
        let mut lot = Lot(7);
        let place = |lot: &mut Lot| [0; 2].map(|_| lot.below(SIDE as u32 * 8) as f32 / 8.0);
        // Blades, darker at the foot, each with its shadow. One looks at them from all sides, so they lie every way: in rows they would look like scales.
        for _ in 0..900 {
            let [x, y] = place(&mut lot);
            let (length, bright) = (4.0 + lot.below(6) as f32, 6.0 + lot.below(18) as f32);
            let (down, across) = (lot.below(64) as f32 / 64.0 * std::f32::consts::TAU).sin_cos();
            let way = [across * length, down * length];
            stroke(&mut grass, [x + 1.0, y + 1.0], way, [-14.0; 2]);
            stroke(&mut grass, [x, y], way, [bright * 0.3, bright]);
        }
        // Small stones and clods, lit from above.
        for _ in 0..160 {
            let [x, y] = place(&mut lot);
            let (radius, bright) = (0.8 + lot.below(20) as f32 / 10.0, 6.0 + lot.below(16) as f32);
            let first = [x, y].map(|at| at.floor() as i32);
            for (down, across) in (-4..=4).flat_map(|down| (-4..=4).map(move |across| (down, across))) {
                let to = [(first[0] + across) as f32 - x, (first[1] + down) as f32 - y];
                put(&mut earth, first[0] + across, first[1] + down, -bright * to[1] / radius, radius + 0.5 - to[0].hypot(to[1]));
            }
        }
        // Short glints that lie on the water, thin at both ends.
        for _ in 0..26 {
            let [x, y] = place(&mut lot).map(|at| at as i32);
            let (length, bright) = (8 + lot.below(14) as i32, 10.0 + lot.below(16) as f32);
            for i in 0..length {
                let arch = 4.0 * (i * (length - i)) as f32 / (length * length) as f32;
                let y = y - (arch * 2.0) as i32;
                put(&mut water, x + i, y, bright * arch, 1.0);
                put(&mut water, x + i, y + 1, bright * arch / 2.0, 1.0);
            }
        }
        let even = |pattern: Vec<f32>| {
            let mean = pattern.iter().sum::<f32>() / pattern.len() as f32;
            pattern.into_iter().map(|value| value - mean).collect::<Vec<_>>()
        };
        let mut kinds = [const { Vec::new() }; KINDS];
        for (kind, pattern) in [(Kind::Grass, grass), (Kind::Earth, earth), (Kind::Snow, snow), (Kind::Water, water)] {
            kinds[kind as usize] = even(pattern);
        }
        Patterns { kinds, grain: even(ground(&|x, y| noise(x, y, 0) / 40.0)) }
    }
}

/// How much may grow on a tile, from 0 to 1, and on those around it, row by row. In the middle of an edge it is half of each.
fn grows(at: usize, around: &[f32; 9]) -> f32 {
    let parts = |at: usize| {
        /// So far from an edge only the own tile counts.
        const FAR: f32 = AROUND as f32;
        let part = |inside: f32| (0.5 - inside / (2.0 * FAR)).clamp(0.0, 1.0);
        let at = at as f32 + 0.5 - AROUND as f32;
        let (before, behind) = (part(at), part(SMALL as f32 - at));
        [before, 1.0 - before - behind, behind]
    };
    let (across, down) = (parts(at % PADDED), parts(at / PADDED));
    around.iter().enumerate().map(|(i, grows)| grows * across[i % 3] * down[i / 3]).sum()
}

/// One cell of the sheet. `growth`: see [`grows`]; nothing for the sea.
fn paint(points: &[Point], patterns: &Patterns, growth: Option<&[f32; 9]>, has_gaps: bool, rim: usize) -> Vec<[u8; 4]> {
    let cell = SIDE + 2 * rim;
    let uneven = unevenness(points);
    let mut points = calm(points);
    spread(&mut points);
    let parts: Vec<[f32; PARTS]> = points.iter().enumerate().map(|(at, point)| {
        let mut kinds = [0.0; KINDS];
        match growth {
            Some(around) => {
                kinds = kinds_of(point.plain).map(|kind| kind * grows(at, around));
                kinds[Kind::Earth as usize] *= uneven[at];
            }
            None => kinds[Kind::Water as usize] = 1.0,
        }
        let mut parts = [0.0; PARTS];
        parts[..COLOURS].copy_from_slice(&point.colour);
        parts[SOLID] = point.solid;
        parts[SOLID + 1..].copy_from_slice(&kinds);
        parts
    }).collect();
    enlarge(&parts, rim).iter().enumerate().map(|(at, parts)| {
        let on_tile = |at: usize| (at + SIDE - rim) % SIDE;
        let place = on_tile(at / cell) * SIDE + on_tile(at % cell);
        let colour = [0, 1, 2].map(|i| parts[i].clamp(0.0, 255.0));
        let structure: f32 = patterns.kinds.iter().zip(&parts[SOLID + 1..]).map(|(pattern, share)| pattern[place] * share).sum();
        // Less of it on dark ground.
        let light = colour.iter().sum::<f32>() / 3.0;
        let more = structure * (96.0 + light) / 224.0 + patterns.grain[place];
        let [red, green, blue] = [(colour[0], 1.0), (colour[1], 1.0), (colour[2], 0.75)].map(|(part, share)| (part + more * share).round().clamp(0.0, 255.0) as u8);
        [red, green, blue, if has_gaps && parts[SOLID] < 0.5 { 0 } else { 255 }]
    }).collect()
}

/// A tile painted anew, with what usually lies beside it on this map.
fn painted(painter: &Painter, style: Style, lying: &[Vec<Point>], number: usize, around: &[[Option<usize>; 9]], middle: usize, is_bare: bool) -> Vec<[u8; 4]> {
    let beside: Vec<_> = around.iter().map(|others| others.map(|other| other.map(|other| &lying[other][..]))).collect();
    let points = with_neighbours(&lying[number], &beside, false, PD);
    debug_assert_eq!(points.len(), M * M);
    let bytes = |colour: fn(&Point) -> [f32; 3]| -> Vec<[u8; 3]> { points.iter().map(|point| colour(point).map(|part| part.round() as u8)).collect() };
    let (dyed, plain) = (bytes(|point| point.colour), bytes(|point| point.plain));
    let there: Vec<bool> = points.iter().map(|point| point.solid >= 0.5).collect();
    painter.paint(&Around { dyed: &dyed, plain: &plain, there: &there, is_bare }, middle, style)
}

/// Makes the borders between a picture's two colours, a dark and a light one, narrow.
fn sharpen(cell: &mut [[u8; 4]]) {
    /// So many times as narrow.
    const NARROW: f32 = 5.0;
    let light = |point: &[u8; 4]| point[..3].iter().map(|&part| f32::from(part)).sum::<f32>();
    let middle = cell.iter().map(light).sum::<f32>() / cell.len() as f32;
    // Each colour as it is away from the borders.
    let mean = |is_light: bool| {
        let own: Vec<&[u8; 4]> = cell.iter().filter(|point| (light(point) > middle) == is_light).collect();
        let half = own.iter().map(|point| light(point)).sum::<f32>() / own.len().max(1) as f32;
        let pure: Vec<&&[u8; 4]> = own.iter().filter(|point| (light(point) >= half) == is_light || light(point) == half).collect();
        [0, 1, 2].map(|i| pure.iter().map(|point| f32::from(point[i])).sum::<f32>() / pure.len().max(1) as f32)
    };
    let (dark, bright) = (mean(false), mean(true));
    let way: [f32; 3] = std::array::from_fn(|i| bright[i] - dark[i]);
    let long = way.iter().map(|part| part * part).sum::<f32>();
    if long < 1.0 {
        return;
    }
    for point in cell {
        let at = (0..3).map(|i| (f32::from(point[i]) - dark[i]) * way[i]).sum::<f32>() / long;
        let more = ((at - 0.5) * NARROW + 0.5).clamp(0.0, 1.0) - at.clamp(0.0, 1.0);
        for i in 0..3 {
            point[i] = (f32::from(point[i]) + way[i] * more) as u8;
        }
    }
}

/// Which cells there are, each a way and one of its middles, and which one every tile shows. Ways that lie often get more middles, and beside each other the
/// same picture never shows the same one twice.
fn middles(order: &[Way], ways: &BTreeMap<Way, usize>, tiles: &[Way], wide: usize, seas: usize) -> (Vec<(usize, usize)>, Vec<usize>) {
    /// The painter knows so many.
    const MOST: usize = 7;
    /// A way has to lie so often for each of its middles.
    const OFTEN: usize = 7;
    let mut often = vec![0; order.len()];
    tiles.iter().filter_map(|way| ways.get(way)).for_each(|&number| often[number] += 1);
    let mut counts = vec![1; order.len()];
    let mut by_number: Vec<usize> = (seas..order.len() - 1).collect();
    by_number.sort_by_key(|&number| std::cmp::Reverse(often[number]));
    let mut left = MOST_PAINTED.saturating_sub(order.len());
    for &number in by_number.iter().cycle().take(by_number.len() * (MOST - 1)) {
        if left > 0 && counts[number] < MOST && often[number] >= OFTEN * counts[number] {
            counts[number] += 1;
            left -= 1;
        }
    }
    let cells: Vec<(usize, usize)> = counts.iter().enumerate().flat_map(|(number, &count)| (0..count).map(move |middle| (number, middle))).collect();
    let first: Vec<usize> = counts.iter().scan(0, |sum, &count| { let first = *sum; *sum += count; Some(first) }).collect();
    let mut chosen: Vec<usize> = Vec::with_capacity(tiles.len());
    for (at, way) in tiles.iter().enumerate() {
        let Some(&number) = ways.get(way) else { chosen.push(0); continue };
        let (x, y) = (at % wide, at / wide);
        let count = counts[number];
        let mut middle = (x * 7919 + y * 104_729 + x * y * 31) % count;
        let is_beside = |middle: usize, other: usize| tiles[other].0 == way.0 && chosen[other] == middle;
        // Two beside it can not take more than two middles.
        for _ in 0..if count > 2 { 2 } else { 0 } {
            if x > 0 && is_beside(middle, at - 1) || y > 0 && is_beside(middle, at - wide) {
                middle = (middle + 1) % count;
            }
        }
        chosen.push(middle);
    }
    let places = tiles.iter().zip(chosen).map(|(way, middle)| ways.get(way).map_or(first[seas], |&number| first[number] + middle)).collect();
    (cells, places)
}

/// The next smaller picture of the whole sheet.
pub(super) fn halved(level: &[u8], [width, height]: [usize; 2]) -> Vec<u8> {
    let mut out = Vec::with_capacity(level.len() / 4);
    for (y, x) in (0..height / 2).flat_map(|y| (0..width / 2).map(move |x| (y, x))) {
        let first = (y * 2 * width + x * 2) * 4;
        for part in first..first + 4 {
            let sum: u16 = [part, part + 4, part + width * 4, part + width * 4 + 4].iter().map(|&at| u16::from(level[at])).sum();
            out.push(((sum + 2) / 4) as u8);
        }
    }
    out
}

/// Everything that is known about the finer pictures of a map before any of them is made.
struct Plan {
    sources: Vec<Source>,
    tiles: Vec<Way>,
    is_bare: Vec<bool>,
    seas: usize,
    fineness: Fineness,
    rim: usize,
    /// The ways that pictures lie on this map: the seas first, the sign for a mine last.
    order: Vec<Way>,
    lying: Vec<Vec<Point>>,
    /// For each way what lies around it, wherever it is on the map.
    around: Vec<Vec<[Option<usize>; 9]>>,
    /// For each picture on how many more of its tiles nothing grows than something.
    bare: Vec<i32>,
    patterns: Patterns,
    painting: Option<(Painter, Style)>,
    /// A cell: which way, and which of its middles.
    cells: Vec<(usize, usize)>,
    /// The cell of each tile.
    places: Vec<usize>,
}

impl Plan {
    fn of(wanted: &Wanted) -> Plan {
        let Wanted { sources, tiles, wide, seas, .. } = *wanted;
        let sign = (sources.len() - 1, 0);
        let mut order: Vec<Way> = (0..seas).map(|sea| (sea, 0)).collect();
        let mut used: Vec<Way> = tiles.iter().copied().filter(|&(picture, _)| (seas..sign.0).contains(&picture)).collect();
        used.sort_unstable();
        used.dedup();
        // Where the original falls back to for a number it does not have.
        if used.first().is_none_or(|way| *way != (seas, 0)) {
            used.insert(0, (seas, 0));
        }
        order.extend(used);
        order.push(sign);
        let ways: BTreeMap<Way, usize> = order.iter().enumerate().map(|(i, &way)| (way, i)).collect();
        let lie = |&(picture, turn): &Way| {
            let points = as_it_lies(&sources[picture], (wanted.turned)(turn));
            if picture < seas { points.into_iter().map(|point| Point { solid: 1.0, ..point }).collect() } else { points }
        };
        let lying = order.iter().map(lie).collect();
        let mut around: Vec<Vec<[Option<usize>; 9]>> = vec![Vec::new(); order.len()];
        let mut bare = vec![0_i32; sources.len()];
        for (sea, around) in around.iter_mut().enumerate().take(seas) {
            around.push([Some(sea); 9]);
        }
        for (at, way) in tiles.iter().enumerate() {
            let Some(&number) = ways.get(way) else { continue };
            let (column, row) = ((at % wide) as i32, (at / wide) as i32);
            around[number].push(std::array::from_fn(|i| {
                let (column, row) = (column + i as i32 % 3 - 1, row + i as i32 / 3 - 1);
                let is_on_map = (0..wide as i32).contains(&column) && row >= 0;
                let other = if is_on_map { tiles.get(row as usize * wide + column as usize)? } else { return None };
                ways.get(other).copied()
            }));
            bare[way.0] += if wanted.is_bare[at] { 1 } else { -1 };
        }
        let painting = (wanted.fineness == Fineness::Painted).then(|| (Painter::new(FINER), Style::of(wanted.map)));
        let (cells, places) = match &painting {
            Some(_) => middles(&order, &ways, tiles, wide, seas),
            None => ((0..order.len()).map(|number| (number, 0)).collect(), tiles.iter().map(|way| ways.get(way).copied().unwrap_or(seas)).collect()),
        };
        Plan {
            sources: sources.to_vec(),
            tiles: tiles.to_vec(),
            is_bare: wanted.is_bare.to_vec(),
            seas,
            fineness: wanted.fineness,
            rim: if painting.is_some() { PAINTED_RIM } else { RIM },
            order,
            lying,
            around,
            bare,
            patterns: Patterns::new(),
            painting,
            cells,
            places,
        }
    }

    /// A way with all its middles alike, made from the game's own picture. That is quick.
    fn quick(&self, number: usize) -> Cell {
        let (order, around) = (&self.order, &self.around[number]);
        // The sign for a mine is paint.
        let may_grow = |picture: usize| if self.bare[picture] > 0 || picture == self.sources.len() - 1 { 0.0 } else { 1.0 };
        let growth = (number >= self.seas).then(|| {
            let own = may_grow(order[number].0);
            let count = around.len().max(1) as f32;
            std::array::from_fn(|i| if i == 4 { own } else { around.iter().map(|others| others[i].map_or(own, |other| may_grow(order[other].0))).sum::<f32>() / count })
        });
        let beside: Vec<_> = around.iter().map(|others| others.map(|other| other.map(|other| &self.lying[other][..]))).collect();
        let padded = with_neighbours(&self.lying[number], &beside, number < self.seas, AROUND);
        paint(&padded, &self.patterns, growth.as_ref(), self.sources[order[number].0].points.has_gaps, self.rim)
    }

    /// A cell as it is to be in the end.
    fn cell(&self, at: usize) -> Cell {
        let (number, middle) = self.cells[at];
        let way = self.order[number];
        let is_sign = number == self.order.len() - 1;
        match &self.painting {
            _ if number >= self.seas && !is_sign && self.sources[way.0].is_hole => vec![[0; 4]; self.side() * self.side()],
            Some((painter, style)) if number >= self.seas && !is_sign => {
                let is_bare = self.tiles.iter().zip(&self.is_bare).filter(|(its, _)| **its == way).map(|(_, &is_bare)| if is_bare { 1 } else { -1 }).sum::<i32>() > 0;
                painted(painter, *style, &self.lying, number, &self.around[number], middle, is_bare)
            }
            // On ground with more in it the sign for a mine has to be clearer, too.
            Some(_) if is_sign => {
                let mut sign = self.quick(number);
                sharpen(&mut sign);
                sign
            }
            _ => self.quick(number),
        }
    }

    /// Of a cell, with its rim.
    fn side(&self) -> usize {
        SIDE + 2 * self.rim
    }

    fn size(&self) -> [usize; 2] {
        [CELLS_WIDE * self.side(), self.cells.len().div_ceil(CELLS_WIDE) * self.side()]
    }

    /// Where a cell with its rim begins on the sheet.
    fn corner(&self, at: usize) -> [usize; 2] {
        [at % CELLS_WIDE * self.side(), at / CELLS_WIDE * self.side()]
    }

    /// The sheet of these cells, and where everything is on it.
    fn sheet_of<'a>(&self, levels_of: impl Fn(usize) -> &'a Levels) -> Fine {
        let size = self.size();
        let mut levels: Vec<Vec<u8>> = (0..LEVELS).map(|level| vec![0; (size[0] >> level) * (size[1] >> level) * 4]).collect();
        for at in 0..self.cells.len() {
            for (level, (sheet, cell)) in levels.iter_mut().zip(levels_of(at)).enumerate() {
                let (side, wide) = ((self.side() >> level) * 4, (size[0] >> level) * 4);
                let [left, top] = self.corner(at).map(|place| place >> level);
                for (y, row) in cell.chunks(side).enumerate() {
                    let to = (top + y) * wide + left * 4;
                    sheet[to..to + side].copy_from_slice(row);
                }
            }
        }
        let pictures: Vec<usize> = self.cells.iter().map(|&(number, _)| self.order[number].0).collect();
        let spot = |(at, &picture): (usize, &usize)| Spot { at: self.corner(at).map(|place| place + self.rim), size: [SIDE; 2], has_gaps: self.sources[picture].points.has_gaps };
        // The first cell of each way.
        let ways = self.order.iter().enumerate().map(|(number, &way)| (way, self.cells.iter().position(|&(its, _)| its == number).unwrap_or(0))).collect();
        let places = self.tiles.iter().copied().zip(self.places.iter().copied()).collect();
        Fine { size, levels, spots: pictures.iter().enumerate().map(spot).collect(), ways, pictures, places }
    }

    fn levels(&self, cell: Cell) -> Levels {
        let side = self.side();
        let mut levels = vec![cell.into_flattened()];
        for level in 1..LEVELS {
            levels.push(halved(&levels[level - 1], [side >> (level - 1); 2]));
        }
        levels
    }
}

/// A cell with its rim, row by row, and the same with the smaller ones for what is far away.
type Cell = Vec<[u8; 4]>;
pub type Levels = Vec<Vec<u8>>;

/// The finer ground of a map while it is being painted. What is not done yet is shown by a quick version from the game's own picture, which has the same
/// colours. Threads of its own paint, what is near first, until all is done or it is dropped.
pub struct Ongoing {
    shared: Arc<Shared>,
}

struct Shared {
    plan: Plan,
    /// For each way the quick version.
    quick: Vec<Levels>,
    /// For each cell: painted, and not shown yet.
    done: Vec<Mutex<Option<Levels>>>,
    /// Not begun yet, and how far away each is. The nearest comes next.
    left: Mutex<Vec<(usize, f32)>>,
    unfinished: AtomicUsize,
}

impl Ongoing {
    /// The quick versions are made at once.
    pub fn begin(wanted: &Wanted) -> Ongoing {
        let plan = Plan::of(wanted);
        let numbers: Vec<usize> = (0..plan.order.len()).collect();
        let quick = at_once(&numbers, |&number| plan.levels(plan.quick(number)));
        let count = if plan.fineness == Fineness::Painted { plan.cells.len() } else { 0 };
        let shared = Arc::new(Shared {
            done: (0..count).map(|_| Mutex::new(None)).collect(),
            left: Mutex::new((0..count).map(|at| (at, 0.0)).collect()),
            unfinished: AtomicUsize::new(count),
            plan,
            quick,
        });
        for number in 0..hands().min(count) {
            let shared = shared.clone();
            // With none of them the quick versions stay.
            let _ = std::thread::Builder::new().name("paints the ground".into()).spawn(move || shared.work(number));
        }
        Ongoing { shared }
    }

    /// The sheet as far as it is done. Gives back as well which cells are painted on it.
    pub fn sheet(&self) -> (Fine, Vec<bool>) {
        let Shared { plan, quick, done, .. } = &*self.shared;
        let painted: Vec<Option<Levels>> = (0..plan.cells.len()).map(|at| done.get(at).and_then(|cell| lock(cell).take())).collect();
        let fine = plan.sheet_of(|at| painted[at].as_ref().unwrap_or(&quick[plan.cells[at].0]));
        let is_painted = painted.iter().map(|cell| cell.is_some() || done.is_empty()).collect();
        (fine, is_painted)
    }

    /// A cell that was painted since, once.
    pub fn take(&self, at: usize) -> Option<Levels> {
        lock(self.shared.done.get(at)?).take()
    }

    pub fn quick(&self, at: usize) -> &Levels {
        &self.shared.quick[self.shared.plan.cells[at].0]
    }

    /// Where a cell lies on the sheet, and how large it is there.
    pub fn place(&self, at: usize) -> ([usize; 2], usize) {
        (self.shared.plan.corner(at), self.shared.plan.side())
    }

    /// How far away each cell is now.
    pub fn look_from(&self, far: &[f32]) {
        for (at, its) in lock(&self.shared.left).iter_mut() {
            *its = far.get(*at).copied().unwrap_or(f32::MAX);
        }
    }

    pub fn is_painted(&self) -> bool {
        self.shared.unfinished.load(Ordering::Acquire) == 0
    }
}

impl Drop for Ongoing {
    fn drop(&mut self) {
        lock(&self.shared.left).clear();
    }
}

impl Shared {
    fn work(&self, number: usize) {
        // With less of them the last ones end.
        while number < hands() {
            let next = {
                let mut left = lock(&self.left);
                let Some(nearest) = (0..left.len()).min_by(|&a, &b| left[a].1.total_cmp(&left[b].1)) else { return };
                left.swap_remove(nearest).0
            };
            *lock(&self.done[next]) = Some(self.plan.levels(self.plan.cell(next)));
            self.unfinished.fetch_sub(1, Ordering::Release);
        }
    }
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Everything at once, in the order it has.
pub(super) fn at_once<T: Sync, Out: Send>(all: &[T], make: impl Fn(&T) -> Out + Sync) -> Vec<Out> {
    let hands = hands().min(all.len().max(1));
    // Some take much longer than others, so each hand takes the next that is left.
    let next = AtomicUsize::new(0);
    let mut made: Vec<(usize, Out)> = std::thread::scope(|scope| {
        let take = || {
            let mut own = Vec::new();
            while let Some((at, one)) = { let at = next.fetch_add(1, Ordering::Relaxed); all.get(at).map(|one| (at, one)) } {
                own.push((at, make(one)));
            }
            own
        };
        let parts: Vec<_> = (0..hands).map(|_| scope.spawn(take)).collect();
        parts.into_iter().flat_map(|part| part.join().expect("no picture fails")).collect()
    });
    made.sort_unstable_by_key(|(at, _)| *at);
    made.into_iter().map(|(_, one)| one).collect()
}

impl Fine {
    /// Everything as it is to be in the end, made at once.
    pub fn new(wanted: &Wanted) -> Fine {
        let plan = Plan::of(wanted);
        let all: Vec<usize> = (0..plan.cells.len()).collect();
        let cells = at_once(&all, |&at| plan.levels(plan.cell(at)));
        plan.sheet_of(|at| &cells[at])
    }

    /// The cell of a tile, by its number on the map. If it shows something else than at the beginning, any of that.
    pub fn number_at(&self, at: usize, way: Way) -> Option<usize> {
        self.places.get(at).filter(|(its, _)| *its == way).map(|&(_, number)| number).filter(|_| self.ways.contains_key(&way)).or_else(|| self.number(way))
    }

    /// Where a picture that lies like this stands among [`Fine::spots`]. Nothing is known of ways that no tile had when the battle began.
    pub fn number(&self, way: Way) -> Option<usize> {
        self.ways.get(&way).copied()
    }

    /// The number of the plain picture for each of ours.
    pub fn plain(&self) -> Vec<usize> {
        self.pictures.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::super::ground::turned;
    use super::*;

    fn source(colour: impl Fn(usize, usize) -> [u8; 4]) -> Source {
        let points: Vec<[u8; 4]> = (0..SMALL * SMALL).map(|at| colour(at % SMALL, at / SMALL)).collect();
        let has_gaps = points.iter().any(|point| point[3] == 0);
        let plain = points.iter().map(|&[red, green, blue, _]| [red, green, blue]).collect();
        Source { points: Points { size: [SMALL; 2], points, has_gaps }, plain, is_hole: false }
    }

    fn grey(light: usize) -> [u8; 4] {
        [light as u8, light as u8, light as u8, 255]
    }

    /// With a sea before and a sign behind them.
    fn fine(own: Vec<Source>, tiles: &[Way], wide: usize, is_bare: bool) -> Fine {
        made(Fineness::Finer, own, tiles, wide, is_bare)
    }

    fn made(fineness: Fineness, own: Vec<Source>, tiles: &[Way], wide: usize, is_bare: bool) -> Fine {
        let mut sources = vec![source(|_, _| grey(90))];
        sources.extend(own);
        sources.push(source(|_, _| grey(200)));
        Fine::new(&Wanted { sources: &sources, tiles, wide, is_bare: &vec![is_bare; tiles.len()], seas: 1, fineness, map: "", turned })
    }

    /// A point of a picture, also of its rim.
    fn point(fine: &Fine, way: Way, x: i32, y: i32) -> [u8; 4] {
        let spot = fine.spots[fine.number(way).unwrap()];
        let at = ((spot.at[1] as i32 + y) as usize * fine.size[0] + (spot.at[0] as i32 + x) as usize) * 4;
        fine.levels[0][at..at + 4].try_into().unwrap()
    }

    /// The mean of what was one point of the game.
    fn mean_of(fine: &Fine, way: Way, x: usize, y: usize) -> f32 {
        let all = (0..FINER * FINER).map(|i| f32::from(point(fine, way, (x * FINER + i % FINER) as i32, (y * FINER + i / FINER) as i32)[0]));
        all.sum::<f32>() / (FINER * FINER) as f32
    }

    #[test]
    fn nothing_is_lost_between_points() {
        for fine in 0..FINER {
            let (_, curve, straight) = weights(fine);
            assert!((curve.iter().sum::<f32>() - 1.0).abs() < 1e-6 && (straight.iter().sum::<f32>() - 1.0).abs() < 1e-6);
            // A slope stays one.
            let place: f32 = curve.iter().enumerate().map(|(i, part)| part * (weights(fine).0 + i as i32) as f32).sum();
            assert!((place - ((fine as f32 + 0.5) / FINER as f32 - 0.5)).abs() < 1e-6, "{fine}: {place}");
        }
    }

    #[test]
    fn a_pattern_goes_on_after_a_tile_and_keeps_the_brightness() {
        let Patterns { kinds, grain } = Patterns::new();
        for (number, pattern) in kinds.iter().chain([&grain]).enumerate() {
            let at = |x: usize, y: usize| pattern[y % SIDE * SIDE + x % SIDE];
            // How much two points beside each other differ, from this column to the next, and from this row to the next.
            let steps = |from: usize| {
                let sum: f32 = (0..SIDE).map(|i| (at(from, i) - at(from + 1, i)).abs() + (at(i, from) - at(i, from + 1)).abs()).sum();
                sum / (2 * SIDE) as f32
            };
            let inside = (0..SIDE - 1).map(steps).fold(0.0, f32::max);
            assert!(steps(SIDE - 1) <= inside && inside > 0.0, "pattern {number}: {} over the edge, {inside} at most inside", steps(SIDE - 1));
            assert!(pattern.iter().sum::<f32>().abs() < 1.0, "pattern {number} makes its ground lighter or darker");
        }
    }

    #[test]
    fn colours_tell_what_grows() {
        let most = |colour: [f32; 3]| { let kinds = kinds_of(colour); (0..KINDS).max_by(|&a, &b| kinds[a].total_cmp(&kinds[b])).unwrap() };
        assert_eq!(most([60.0, 100.0, 40.0]), Kind::Grass as usize);
        assert_eq!(most([120.0, 80.0, 50.0]), Kind::Earth as usize);
        assert_eq!(most([220.0, 225.0, 235.0]), Kind::Snow as usize);
        assert_eq!(most([40.0, 70.0, 130.0]), Kind::Water as usize);
        assert_eq!(kinds_of([0.0, 128.0, 0.0]), [0.0; KINDS], "paint");
    }

    /// Every way a picture can lie is made as the plain ground shows it: each corner of the tile has the corner of the picture that [`turned`] says.
    #[test]
    fn a_turned_picture_lies_as_before() {
        let corner = |x: usize, y: usize| grey(match (x < SMALL / 2, y < SMALL / 2) { (true, true) => 40, (false, true) => 90, (false, false) => 140, (true, false) => 190 });
        let tiles: Vec<Way> = (0..8).map(|turn| (1, turn)).collect();
        let fine = fine(vec![source(corner)], &tiles, 1, true);
        for turn in 0..8 {
            let seen = [[4, 4], [27, 4], [27, 27], [4, 27]].map(|[x, y]| mean_of(&fine, (1, turn), x, y));
            let meant = turned(turn).map(|i| [40.0, 90.0, 140.0, 190.0][i]);
            assert!(seen.iter().zip(meant).all(|(seen, meant)| (seen - meant).abs() < 3.0), "turn {turn}: {seen:?} {meant:?}");
        }
    }

    /// Two pictures whose slopes of brightness meet: over the edge it goes on as inside. Without the neighbours there is a step.
    #[test]
    fn no_edge_between_neighbours() {
        let slopes = || vec![source(|x, _| grey(60 + 2 * x)), source(|x, _| grey(124 + 2 * x))];
        let step = |tiles: &[Way]| {
            let fine = fine(slopes(), tiles, tiles.len(), true);
            let column = |picture: usize, x: i32| (0..SIDE as i32).map(|y| f32::from(point(&fine, (picture, 0), x, y)[0])).sum::<f32>() / SIDE as f32;
            let inside = (column(1, 70) - column(1, 62)) / 8.0;
            (column(2, 0) - column(1, SIDE as i32 - 1), inside)
        };
        let (over, inside) = step(&[(1, 0), (2, 0)]);
        assert!((over - inside).abs() < 0.6, "{over} over the edge, {inside} inside");
        // Both are there, but not side by side.
        let (apart, _) = step(&[(1, 0), (0, 0), (2, 0)]);
        assert!((apart - inside).abs() > 0.6, "this test would not notice an edge: {apart}, {inside}");
    }

    #[test]
    fn a_shore_keeps_its_edge_and_gets_no_dark_rim() {
        let shore = || source(|x, _| if x < SMALL / 2 { [180, 160, 120, 255] } else { [0; 4] });
        let fine = fine(vec![shore(), source(|_, _| grey(100))], &[(1, 0), (2, 0)], 2, true);
        for (x, y) in (0..SIDE as i32).flat_map(|x| (0..SIDE as i32).map(move |y| (x, y))) {
            let [red, .., solid] = point(&fine, (1, 0), x, y);
            assert_eq!(solid, if x < SIDE as i32 / 2 { 255 } else { 0 }, "{x} {y}");
            assert!(x >= SIDE as i32 / 2 + 2 || red > 160, "{x} {y}: {red}");
            assert_eq!(point(&fine, (2, 0), x, y)[3], 255, "what has no gaps gets none from beside it");
        }
    }

    #[test]
    fn a_sharp_sign_keeps_its_colours() {
        let light = |at: usize| (at as i32 % 64 - 32).abs();
        let mut sign: Vec<[u8; 4]> = (0..64 * 64).map(|at| { let part = ((light(at) - 16) as f32 / 8.0 + 0.5).clamp(0.0, 1.0); [(240.0 * part) as u8 + 10, (180.0 * part) as u8 + 10, 10, 255] }).collect();
        let between = |sign: &[[u8; 4]]| sign.iter().filter(|point| point[0] > 20 && point[0] < 240).count();
        let before = between(&sign);
        sharpen(&mut sign);
        assert!(between(&sign) * 3 < before, "{} of {before}", between(&sign));
        assert!(sign[0][0].abs_diff(250) < 3 && sign[32][0].abs_diff(10) < 3 && sign[0][1].abs_diff(190) < 3);
        let mut even = vec![[7, 8, 9, 255]; 16];
        sharpen(&mut even);
        assert_eq!(even, vec![[7, 8, 9, 255]; 16]);
    }

    #[test]
    fn a_painted_shore_gets_no_dark_rim_either() {
        let shore = source(|x, _| if x < SMALL / 2 { [180, 160, 120, 255] } else { [0; 4] });
        let fine = made(Fineness::Painted, vec![shore, source(|_, _| grey(100))], &[(1, 0), (2, 0)], 2, true);
        let red = |x: i32| (0..SIDE as i32).map(|y| f32::from(point(&fine, (1, 0), x, y)[0])).sum::<f32>() / SIDE as f32;
        for x in 0..SIDE as i32 / 2 - 2 {
            assert!((165.0..195.0).contains(&red(x)), "{x}: {}", red(x));
        }
    }

    #[test]
    fn the_sheet_has_the_sea_first_and_the_sign_last() {
        let fine = fine(vec![source(|_, _| grey(50)), source(|_, _| grey(70))], &[(2, 3), (2, 3), (1, 0), (9, 0)], 4, false);
        assert_eq!((fine.number((0, 0)), fine.number((1, 0)), fine.number((2, 3)), fine.number((3, 0))), (Some(0), Some(1), Some(2), Some(3)));
        assert_eq!((fine.spots.len(), fine.number((9, 0)), fine.number((2, 0))), (4, None, None));
        assert_eq!(fine.plain(), [0, 1, 2, 3]);
        let sizes: Vec<usize> = fine.levels.iter().map(Vec::len).collect();
        assert_eq!(sizes, [0, 2, 4, 6].map(|shift| fine.size[0] * fine.size[1] * 4 >> shift));
    }
}
