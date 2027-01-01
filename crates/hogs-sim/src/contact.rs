//! Whether two bodies touch, where, and which way the hit pushes.
//!
//! The answers are the original's, with what is odd about them: a box's corner is not looked for, a bullet that stands still in
//! a box is pushed up. What a hit does depends on the last bit of these numbers, so sums are in its order.

use crate::body::{Body, Shape};
use crate::faults::Fault;
use crate::ground::{Ground, SIDE, TILE};
use crate::math::{coarse_inverse_root, coarse_root, meeting, short, whole, Matrix, Vector};
use crate::thing::{Kind, CELLS};
use crate::world::{ThingId, World};

/// A hit: which way it pushes the body that came, and where it is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Touch {
    pub normal: Vector,
    pub place: Vector,
}

/// Where a body was before it moved. Only thin shapes look at the way between.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Before {
    pub place: Vector,
    pub rotation: Matrix,
}

/// Whether `mover` touches `hit`.
pub fn touch(hit: &Body, mover: &Body, before: Option<&Before>) -> Option<Touch> {
    match (hit.shape, mover.shape) {
        (Shape::Box { .. }, Shape::Box { .. }) => box_and_box(hit, mover),
        (Shape::Box { half, .. }, Shape::Ball { radius }) => box_and_ball(hit, half, mover.place, radius),
        (Shape::Box { half, .. }, Shape::Line { .. }) => {
            let back = hit.rotation.turned_back();
            let was = before.map(|before| back * (before.place - hit.place));
            let found = box_and_point(half, &hit.rotation, back * (mover.place - hit.place), was)?;
            Some(Touch { place: hit.rotation * found.place + hit.place, ..found })
        }
        (Shape::Ball { radius }, Shape::Box { half, .. }) => {
            let found = box_and_ball(mover, half, hit.place, radius)?;
            Some(Touch { normal: -found.normal, ..found })
        }
        (Shape::Ball { radius }, Shape::Ball { radius: other }) => ball_and_ball(hit.place, radius, mover.place, other),
        (Shape::Ball { radius }, Shape::Line { .. }) => ball_and_way(hit.place, radius, mover.place, before),
        (Shape::Line { .. }, Shape::Box { half, .. }) => {
            let seen_from = |place: Vector, rotation: &Matrix| rotation.turned_back() * (hit.place - place);
            let was = before.map(|before| seen_from(before.place, &before.rotation));
            let found = box_and_point(half, &mover.rotation, seen_from(mover.place, &mover.rotation), was)?;
            Some(Touch { place: hit.place, ..found })
        }
        (Shape::Line { .. }, Shape::Ball { radius }) => point_and_ball(hit.place, mover.place, radius, before),
        (Shape::Line { .. }, Shape::Line { .. }) => None,
    }
}

/// Corners of a box, and the twelve pairs of them that are its edges, in the order they are looked at.
const CORNERS: [[f32; 3]; 8] = [
    [-1.0, -1.0, -1.0], [-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, -1.0, -1.0],
    [-1.0, 1.0, -1.0], [-1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, -1.0],
];
const EDGES: [[usize; 2]; 12] = [[0, 3], [1, 2], [5, 6], [4, 7], [0, 4], [1, 5], [2, 6], [3, 7], [0, 1], [3, 2], [7, 6], [4, 5]];

fn corners(half: Vector, place: Vector, rotation: &Matrix) -> [Vector; 8] {
    CORNERS.map(|[x, y, z]| *rotation * Vector::new(half.x * x, half.y * y, half.z * z) + place)
}

fn numbers(v: Vector) -> [f32; 3] {
    [v.x, v.y, v.z]
}

/// At which part of the way from `a` to `b` the face at `half`, or at minus `half`, is crossed.
fn crossing(a: f32, b: f32, half: f32, low: bool) -> Option<f32> {
    let face = if low { -half } else { half };
    let between = if a <= b { a <= face && face <= b } else { b <= face && face <= a };
    if a == b || !between {
        None
    } else if low {
        Some((half + a) / (a - b))
    } else {
        Some((half - a) / (b - a))
    }
}

/// Where the edges of a box, given by its corners, go through the faces of a box around the middle: their number and sum.
fn edges_through_faces(half: Vector, corners: &[Vector; 8]) -> (u16, Vector) {
    let halves = numbers(half);
    let (mut count, mut sum) = (0, Vector::ZERO);
    for (axis, low) in [(0, true), (1, true), (2, true), (0, false), (1, false), (2, false)] {
        for [a, b] in EDGES.map(|edge| edge.map(|i| corners[i])) {
            let Some(part) = crossing(numbers(a)[axis], numbers(b)[axis], halves[axis], low) else { continue };
            if !(part > 0.0 && part <= 1.0) {
                continue;
            }
            let place = (b - a) * part + a;
            let inside = |axis: usize| numbers(place)[axis].abs() <= halves[axis];
            if inside((axis + 1) % 3) && inside((axis + 2) % 3) {
                sum = sum + place;
                count += 1;
            }
        }
    }
    (count, sum)
}

/// The first face of a box that the way from `a` to `b` goes through: the place, seen from the box, and the way out.
fn way_through_face(half: Vector, rotation: &Matrix, a: Vector, b: Vector) -> Option<(Vector, Vector)> {
    let halves = numbers(half);
    for (axis, low) in [(0, true), (0, false), (1, true), (1, false), (2, true), (2, false)] {
        let Some(part) = crossing(numbers(a)[axis], numbers(b)[axis], halves[axis], low) else { continue };
        let mut place = numbers((b - a) * part + a);
        // Along `z` the original has the two sides exchanged, so the place lies on the far face.
        place[axis] = if low == (axis != 2) { -halves[axis] } else { halves[axis] };
        let inside = |axis: usize| place[axis] <= halves[axis] && -halves[axis] < place[axis];
        if inside((axis + 1) % 3) && inside((axis + 2) % 3) {
            let out = rotation.column(axis);
            let [x, y, z] = place;
            return Some((Vector::new(x, y, z), if low { -out } else { out }));
        }
    }
    None
}

/// The face of a box next to a place inside: the place moved onto it, and the way out.
fn nearest_face(half: Vector, rotation: &Matrix, place: Vector) -> (Vector, Vector) {
    let halves = numbers(half);
    let mut place = numbers(place);
    let depth = |axis: usize| if place[axis] < 0.0 { halves[axis] + place[axis] } else { halves[axis] - place[axis] };
    let mut axis = 0;
    for other in [1, 2] {
        if depth(other) < depth(axis) {
            axis = other;
        }
    }
    let side = if place[axis] < 0.0 { -1.0 } else { 1.0 };
    place[axis] = halves[axis] * side;
    let [x, y, z] = place;
    (Vector::new(x, y, z), rotation.column(axis) * side)
}

fn half_of(body: &Body) -> Vector {
    match body.shape {
        Shape::Box { half, .. } => half,
        _ => unreachable!("asked for boxes only"),
    }
}

fn box_and_box(hit: &Body, mover: &Body) -> Option<Touch> {
    let (half, other_half) = (half_of(hit), half_of(mover));
    let back = hit.rotation.turned_back();
    let way = mover.place - hit.place;
    // Each seen from the other.
    let there = back * way;
    // The two turns in the wrong order, as the original has it: right only where both bodies are turned about the same axis.
    let turn = mover.rotation * back;
    let (count, sum) = edges_through_faces(half, &corners(other_half, there, &turn));
    let turn_back = turn.turned_back();
    let here = mover.rotation.turned_back() * (way * -1.0);
    let (other_count, other_sum) = edges_through_faces(other_half, &corners(half, here, &turn_back));

    if count + other_count == 0 {
        // No edge meets a face: one box may be all inside the other.
        let inside = |half: Vector, place: Vector| {
            numbers(half).into_iter().zip(numbers(place)).all(|(half, at)| at < half && -half <= at)
        };
        return if mover.shape.radius() <= hit.shape.radius() {
            inside(half, there).then(|| {
                let (place, normal) = nearest_face(half, &hit.rotation, there);
                Touch { normal, place: hit.rotation * place + hit.place }
            })
        } else {
            inside(other_half, here).then(|| {
                // The place in the one that came, the way out by the turn of the other.
                let (place, normal) = nearest_face(other_half, &hit.rotation, here);
                Touch { normal: -normal, place: mover.rotation * place + mover.place }
            })
        };
    }
    if count == 0 {
        // Only edges of the box that is hit go into the one that came. The original takes the measures and the turn of the
        // wrong box when it looks for the face.
        let middle = other_sum / f32::from(other_count);
        let (place, normal) = way_through_face(half, &hit.rotation, here, middle)
            .unwrap_or_else(|| nearest_face(other_half, &mover.rotation, middle));
        return Some(Touch { normal: -normal, place: mover.rotation * place + mover.place });
    }
    let mut sum = sum;
    if other_count != 0 {
        let seen_from_hit = turn * other_sum + back * (way * f32::from(other_count));
        sum = sum + seen_from_hit;
    }
    let middle = sum / f32::from(count + other_count);
    let (place, normal) = way_through_face(half, &hit.rotation, there, middle)
        .unwrap_or_else(|| nearest_face(half, &hit.rotation, middle));
    Some(Touch { normal, place: hit.rotation * place + hit.place })
}

/// How much of a face the square around a circle covers, and the middle of the circle moved into the face.
fn covered(radius: f32, middle: [f32; 2], half: [f32; 2]) -> Option<(f32, [f32; 2])> {
    if (0..2).any(|i| middle[i] + radius < -half[i] || middle[i] - radius > half[i]) {
        return None;
    }
    let high = |i: usize| if middle[i] + radius < half[i] { middle[i] + radius } else { half[i] };
    let low = middle[1] - radius;
    let low = if low < -half[1] { -half[1] } else { low };
    // In the first direction the lower end is the face's own: the original compares with the wrong side.
    let first_low = if middle[0] - radius < half[0] { -half[0] } else { middle[0] - radius };
    let area = (high(0) - first_low) * (high(1) - low);
    Some((area, [0, 1].map(|i| middle[i].min(half[i]).max(-half[i]))))
}

fn box_and_ball(cuboid: &Body, half: Vector, ball: Vector, radius: f32) -> Option<Touch> {
    let halves = numbers(half);
    let middle = numbers(cuboid.rotation.turned_back() * (ball - cuboid.place));
    let mut best = 0.0;
    let mut found = None;
    for (axis, low) in [(0, false), (1, false), (2, false), (0, true), (1, true), (2, true)] {
        let away = if low { middle[axis] + halves[axis] } else { middle[axis] - halves[axis] };
        let (first, second) = match axis { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) };
        if away * away >= radius * radius {
            continue;
        }
        let circle = coarse_root(radius * radius - away * away);
        let Some((area, at)) = covered(circle, [middle[first], middle[second]], [halves[first], halves[second]]) else { continue };
        if area > best {
            best = area;
            let mut place = [0.0; 3];
            place[axis] = if low { -halves[axis] } else { halves[axis] };
            (place[first], place[second]) = (at[0], at[1]);
            let out = cuboid.rotation.column(axis);
            found = Some((Vector::new(place[0], place[1], place[2]), if low { -out } else { out }));
        }
    }
    let (place, normal) = found?;
    let place = cuboid.rotation * place + cuboid.place;
    let normal = if ball == place { normal } else { (ball - place).coarse_direction() };
    Some(Touch { normal, place })
}

/// The edge of the faces across `axis` on the way of a point, seen from the box: into it from below or from above.
fn into_face(half: [f32; 3], axis: usize, low: bool, now: Vector, was: Vector) -> Option<Vector> {
    let (now, was) = (numbers(now), numbers(was));
    let face = if low { -half[axis] } else { half[axis] };
    let through = if low { face < now[axis] && was[axis] < face } else { now[axis] < face && face <= was[axis] };
    if !through {
        return None;
    }
    let part = (face - was[axis]) / (now[axis] - was[axis]);
    let place = [0, 1, 2].map(|i| (now[i] - was[i]) * part + was[i]);
    let inside = |i: usize| -half[i] <= place[i] && place[i] < half[i];
    (inside((axis + 1) % 3) && inside((axis + 2) % 3)).then(|| Vector::new(place[0], place[1], place[2]))
}

/// A point against a box, both seen from the box: on its way into it, or inside.
fn box_and_point(half: Vector, rotation: &Matrix, now: Vector, was: Option<Vector>) -> Option<Touch> {
    let halves = numbers(half);
    if let Some(was) = was {
        for (axis, low) in [(0, true), (0, false), (1, true), (1, false), (2, true), (2, false)] {
            if let Some(place) = into_face(halves, axis, low, now, was) {
                let out = rotation.column(axis);
                return Some(Touch { normal: if low { out * -1.0 } else { out }, place });
            }
        }
    }
    let inside = numbers(now).into_iter().zip(halves).all(|(at, half)| -half <= at && at <= half);
    inside.then_some(Touch { normal: Vector::UP, place: now })
}

fn ball_and_ball(hit: Vector, radius: f32, mover: Vector, other: f32) -> Option<Touch> {
    let way = mover - hit;
    let length = way.coarse_length();
    if radius + other < length {
        return None;
    }
    let normal = if length <= 0.0 { Vector::new(1.0, 0.0, 0.0) } else { way / length };
    // On the far side of the ball that is hit; nobody noticed.
    Some(Touch { normal, place: hit - normal * radius })
}

/// The way of a point into a ball.
fn ball_and_way(ball: Vector, radius: f32, now: Vector, before: Option<&Before>) -> Option<Touch> {
    let still = |way: Vector| (way.coarse_length() < radius).then_some(Touch { normal: Vector::UP, place: now });
    let Some(before) = before else { return still(now - ball) };
    let start = before.place;
    let (way, middle) = (now - start, ball - start);
    if way == Vector::ZERO {
        return still(middle);
    }
    let direction = way * coarse_inverse_root(way.square());
    let (length, along) = (way.dot(direction), middle.dot(direction));
    let aside = middle - direction * along;
    if aside == Vector::ZERO {
        // Right through the middle: the hit is put there, however far away it is.
        return Some(Touch { normal: Vector::UP, place: start + direction * along });
    }
    let from_way = middle.dot(aside * coarse_inverse_root(aside.square()));
    let left = radius * radius - from_way * from_way;
    if left < 0.0 {
        return None;
    }
    let chord = coarse_root(left);
    let (first, second) = (along - chord, chord + along);
    if first > 0.0 && first < length {
        let place = start + direction * first;
        let out = place - ball;
        let normal = out * coarse_inverse_root(out.z * out.z + out.y * out.y + out.x * out.x);
        return Some(Touch { normal, place });
    }
    if second >= 0.0 && second < length {
        let place = start + direction * second;
        return Some(Touch { normal: (place - ball).coarse_direction(), place });
    }
    None
}

/// A ball on its way over a point that stands still.
fn point_and_ball(point: Vector, now: Vector, radius: f32, before: Option<&Before>) -> Option<Touch> {
    let away = point - now;
    let Some(before) = before else {
        return (away.coarse_length() < radius).then_some(Touch { normal: Vector::UP, place: point });
    };
    let was_away = point - before.place;
    let way = away - was_away;
    let (along, square) = (way.dot(away), way.dot(way));
    let away_square = away.square();
    let under = along * along - (away_square - radius * radius) * square;
    if under < 0.0 {
        return None;
    }
    let root = under.sqrt();
    let on_way = |part: f32| part >= 0.0 && part < square;
    (on_way(-along - root) || on_way(root - along))
        .then(|| Touch { normal: -(point - now).coarse_direction(), place: point })
}

/// How the ground is met.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Landing {
    pub touch: Touch,
    /// Grip and bounce of the tile, where it is asked for.
    pub surface: Option<[f32; 2]>,
}

/// Whether a body touches the ground. `lifts`: in the steps of the physics a body that is in the ground comes out of it.
/// `on_foot`: it is a pig, for which some places are too steep.
pub fn touch_ground(ground: &Ground, body: &mut Body, before: Option<&Before>, lifts: bool, on_foot: bool) -> Option<Landing> {
    let surface = |place: Vector, on_foot: bool| Some(ground.surface(short(place.x), short(place.z), on_foot));
    match body.shape {
        Shape::Ball { radius } => {
            let touch = ball_and_ground(ground, body, radius, lifts)?;
            Some(Landing { touch, surface: if on_foot { None } else { surface(touch.place, false) } })
        }
        Shape::Line { .. } => {
            let touch = way_and_ground(ground, before.map(|before| before.place), body.place, true)?;
            Some(Landing { touch, surface: surface(touch.place, false) })
        }
        Shape::Box { half, .. } => {
            let touch = box_and_ground(ground, body, half, lifts)?;
            Some(Landing { touch, surface: surface(touch.place, on_foot) })
        }
    }
}

const MAP: std::ops::Range<f32> = -16384.0..16384.0;

fn box_and_ground(ground: &Ground, body: &mut Body, half: Vector, lifts: bool) -> Option<Touch> {
    let mut may_lift = lifts;
    loop {
        let (mut count, mut deepest) = (0i16, 0i16);
        let (mut sum, start) = (Vector::ZERO, body.place);
        for corner in corners(half, body.place, &body.rotation) {
            if !MAP.contains(&corner.x) || !MAP.contains(&corner.z) {
                // The original stays at this corner for the rest of its loop.
                break;
            }
            let height = ground.height(short(corner.x), short(corner.z)) as i16;
            if short(corner.y) <= height {
                sum = sum + corner;
                count += 1;
                deepest = deepest.max(short(f32::from(height) - corner.y));
            }
        }
        if count == 0 {
            return None;
        }
        if !may_lift || deepest < 2 {
            let place = sum / f32::from(count);
            return Some(Touch { normal: slope(ground, short(place.x), short(place.z)), place });
        }
        may_lift = false;
        body.place.y = f32::from(deepest - 1) + start.y;
    }
}

/// Corners of a tile, numbered along `x`, then along `z`.
struct Tile {
    low_low: Vector,
    low_high: Vector,
    high_low: Vector,
    high_high: Vector,
}

impl Tile {
    /// By its number along `x` and `z`.
    fn of(ground: &Ground, along_x: i32, along_z: i32) -> Tile {
        let edge = |i: i32| ((i - SIDE as i32 / 2) * TILE) as f32;
        let row = SIDE as i32 - 1 - along_z;
        // Beyond the last column comes the next row, as in the original. Beyond the rows the original reads what lies around the
        // map; here the ground goes on as it is.
        let height = |row: i32, column: i32| {
            let last = SIDE as i32 - 1;
            let corner = row.clamp(0, last) * SIDE as i32 + column;
            f32::from(ground.heights[corner.clamp(0, (SIDE * SIDE - 1) as i32) as usize] << 1)
        };
        let (x, z) = (edge(along_x), edge(along_z));
        let (far_x, far_z) = (x + TILE as f32, z + TILE as f32);
        Tile {
            low_low: Vector::new(x, height(row + 1, along_x), z),
            low_high: Vector::new(x, height(row, along_x), far_z),
            high_low: Vector::new(far_x, height(row + 1, along_x + 1), z),
            high_high: Vector::new(far_x, height(row, along_x + 1), far_z),
        }
    }
}

fn tile_number(at: i16) -> i32 {
    (i32::from(at) + 0x4000) >> 9
}

/// The way out of the ground at a place. Not quite of length 1.
pub(crate) fn slope(ground: &Ground, x: i16, z: i16) -> Vector {
    let tile = Tile::of(ground, tile_number(x), tile_number(z));
    if z & 0x1ff < x & 0x1ff {
        (tile.low_low - tile.high_low).direction().cross((tile.high_high - tile.high_low).direction())
    } else {
        (tile.high_high - tile.low_high).direction().cross((tile.low_low - tile.low_high).direction())
    }
}

/// Length 1 and the length before, summed from `z` on.
fn unit(v: Vector) -> (Vector, f32) {
    let length = (v.z * v.z + v.y * v.y + v.x * v.x).sqrt();
    (v / length, length)
}

fn ball_and_ground(ground: &Ground, body: &mut Body, radius: f32, lifts: bool) -> Option<Touch> {
    let inside = |at: i16| (-0x4000..0x4000).contains(&at);
    let (x, y, z) = (short(body.place.x), short(body.place.y), short(body.place.z));
    if !inside(x) || !inside(z) {
        return None;
    }
    let reach = short(radius);
    if lifts {
        let height = ground.height(x, z) as i16;
        if i32::from(y) - i32::from(reach) < i32::from(height) {
            body.place.y = (i32::from(height) - 1 + i32::from(reach)) as f32;
        }
    }
    let last = SIDE as i32 - 1;
    let tiles = |at: i16| tile_number(at.wrapping_sub(reach)).max(0)..=tile_number(at.wrapping_add(reach)).min(last);
    let (mut best, mut found) = (radius, Touch::default());
    for along_x in tiles(x) {
        for along_z in tiles(z) {
            let (away, touch) = ball_and_tile(&Tile::of(ground, along_x, along_z), body.place, radius);
            if away < best {
                (best, found) = (away, touch);
            }
        }
    }
    (best != radius).then_some(found)
}

/// Which end of an edge a place is beyond.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Before,
    On,
    Beyond,
}

fn end(along: f32, length: f32) -> End {
    if along < 0.0 {
        End::Before
    } else if length < along {
        End::Beyond
    } else {
        End::On
    }
}

/// The nearest place of a tile's two triangles to the middle of a ball, if it is nearer than the radius.
fn ball_and_tile(tile: &Tile, ball: Vector, radius: f32) -> (f32, Touch) {
    use End::*;
    let mut best = radius * radius;
    let mut found = Touch::default();
    // The last one looked at. Where the second triangle leaves a place to the first, the original takes this one again, as if it
    // were 181 away: that counts for very large balls only.
    let mut last = Touch::default();
    const LEFT_TO_THE_OTHER: f32 = 32767.0;
    let at = |place: Vector| (Touch { normal: (ball - place).direction_or_up(), place }, (ball - place).dot(ball - place));

    // The triangle at the corner with the largest `x` and the smallest `z`.
    let corner = tile.high_low;
    let ((a, a_length), (b, b_length)) = (from_x(tile.low_low - corner), from_x(tile.high_high - corner));
    let (c, c_length) = from_x(tile.high_high - tile.low_low);
    let normal = a.cross(b).direction();
    let away = ball - corner;
    let height = away.dot(normal);
    if height < radius && -radius < height {
        let (along_a, along_b) = (away.dot(a), away.dot(b));
        let away_c = ball - tile.low_low;
        let along_c = away_c.dot(c);
        let (end_a, end_b, end_c) = (end(along_a, a_length), end(along_b, b_length), end(along_c, c_length));
        let (touch, square) = if end_a == Before && end_b == Before {
            at(corner)
        } else if end_c == Before && end_a == Beyond {
            at(tile.low_low)
        } else if end_b == Beyond && end_c == Beyond {
            at(tile.high_high)
        } else if end_b == On && away.dot(b.cross(normal)) < 0.0 {
            at(corner + b * along_b)
        } else if end_a == On && away.dot(normal.cross(a)) < 0.0 {
            at(corner + a * along_a)
        } else if end_c == On && away_c.dot(normal.cross(c)) < 0.0 {
            at(tile.low_low + c * along_c)
        } else {
            (Touch { normal, place: ball - normal * height }, height * height)
        };
        last = touch;
        if square < best {
            (best, found) = (square, touch);
        }
    }

    // The other one.
    let corner = tile.low_high;
    let ((a, a_length), (b, b_length)) = (unit(tile.high_high - corner), unit(tile.low_low - corner));
    let (c, c_length) = unit(tile.low_low - tile.high_high);
    let normal = a.cross(b).direction();
    let away = ball - corner;
    let height = away.dot(normal);
    if height * height < best {
        let (along_a, along_b) = (away.dot(a), away.dot(b));
        let away_c = ball - tile.high_high;
        let along_c = away_c.dot(c);
        let (end_a, end_b, end_c) = (end(along_a, a_length), end(along_b, b_length), end(along_c, c_length));
        let (touch, square) = if end_a == Before && end_b == Before {
            at(corner)
        } else if end_c == Before && end_a == Beyond || end_b == Beyond && end_c == Beyond {
            (last, LEFT_TO_THE_OTHER)
        } else if end_b == On && away.dot(b.cross(normal)) < 0.0 {
            at(corner + b * along_b)
        } else if end_a == On && away.dot(normal.cross(a)) < 0.0 {
            at(corner + a * along_a)
        } else if end_c == On && away_c.dot(normal.cross(c)) < 0.0 {
            (last, LEFT_TO_THE_OTHER)
        } else {
            (Touch { normal, place: ball - normal * height }, height * height)
        };
        if square < best {
            (best, found) = (square, touch);
        }
    }
    (best.sqrt(), found)
}

/// Length 1 and the length before, summed from `x` on.
fn from_x(v: Vector) -> (Vector, f32) {
    let length = v.square().sqrt();
    (v / length, length)
}

/// Where a way goes into the ground. `exact`: at the slope of the tile, else at the border of a tile in front of it, without a
/// way out.
pub fn way_and_ground(ground: &Ground, start: Option<Vector>, end: Vector, exact: bool) -> Option<Touch> {
    let to = numbers(end).map(|v| whole(v) as i32);
    let height = |x: i32, z: i32| i32::from(ground.height(x as i16, z as i16) as i16);
    let Some(start) = start else {
        let floor = height(to[0], to[2]);
        return (to[1] < floor).then(|| Touch {
            normal: slope(ground, to[0] as i16, to[2] as i16),
            place: Vector::new(to[0] as f32, floor as f32, to[2] as f32),
        });
    };
    let from = numbers(start).map(|v| whole(v) as i32);
    let way = [0, 1, 2].map(|i| to[i].wrapping_sub(from[i]));
    let step = [way[0], way[2]].map(|way| if way < 0 { -1 } else { 1 });
    let mut tile = [from[0], from[2]].map(|at| tile_number(at as i16));
    let (first, last) = (tile, [to[0], to[2]].map(|at| tile_number(at as i16)));
    // Of the way, in 4096ths, up to the next border along `x` and `z`.
    let part = |tile: i32, axis: usize| match way[axis] {
        0 => i32::MAX,
        way => (tile << 9).wrapping_sub(0x4000).wrapping_sub(from[axis]).wrapping_mul(0x1000).wrapping_div(way),
    };
    let on_way = |part: i32, axis: usize| (part.wrapping_mul(way[axis]) >> 12).wrapping_add(from[axis]);
    let mut parts = [part(tile[0], 0), part(tile[1], 2)];
    let mut above = height(from[0], from[2]) < from[1];
    let mut crossed = false;
    loop {
        if tile == [step[0] + last[0], step[1] + last[1]] || parts[0] > 0xfff && parts[1] > 0x1000 {
            if crossed && (!above || height(to[0], to[2]) < to[1]) {
                return None;
            }
            return way_and_tile(ground, start, end, if crossed { last } else { first });
        }
        let side = usize::from(parts[1] <= parts[0]);
        let now = parts[side];
        if now >= 0 {
            crossed = true;
            let border = (tile[side] << 9) - 0x4000;
            let y = on_way(now, 1);
            let [x, z] = if side == 0 { [border, on_way(now, 2)] } else { [on_way(now, 0), border] };
            let floor = height(x, z);
            if !above {
                above = floor < y;
            } else if y <= floor {
                if !exact {
                    return Some(Touch { normal: Vector::ZERO, place: Vector::new(x as f32, y as f32, z as f32) });
                }
                let mut before = [x, z].map(|at| tile_number(at as i16));
                before[side] = if step[side] == 1 { tile[side] - 1 } else { tile[side] };
                if let Some(touch) = way_and_tile(ground, start, end, before) {
                    return Some(touch);
                }
            }
        }
        tile[side] += step[side];
        parts[side] = part(tile[side], [0, 2][side]);
    }
}

/// Where a way goes through one of a tile's two triangles: the place next to its end.
fn way_and_tile(ground: &Ground, start: Vector, end: Vector, tile: [i32; 2]) -> Option<Touch> {
    if tile.iter().any(|at| !(0..SIDE as i32).contains(at)) {
        return None;
    }
    let tile = Tile::of(ground, tile[0], tile[1]);
    let (low, high) = (tile.low_low, tile.high_high);
    let normal = |a: Vector, b: Vector| unit(a).0.cross(unit(b).0);
    // From the end back to the start.
    let meets = |corner: Vector, normal: Vector| {
        let (part, place) = meeting(end, start, normal, corner.dot(normal))?;
        let inside = place.x >= low.x && place.x < high.x && place.z >= low.z && place.z < high.z;
        inside.then_some((part, Touch { normal, place }))
    };
    let first = meets(tile.high_low, normal(tile.low_low - tile.high_low, tile.high_high - tile.high_low))
        .filter(|(_, touch)| touch.place.x - low.x >= touch.place.z - low.z);
    let second = meets(tile.low_high, normal(tile.high_high - tile.low_high, tile.low_low - tile.low_high))
        .filter(|(_, touch)| touch.place.x - low.x <= touch.place.z - low.z);
    match (first, second) {
        (Some(first), Some(second)) => Some(if second.0 <= first.0 { second.1 } else { first.1 }),
        (first, second) => first.or(second).map(|(_, touch)| touch),
    }
}

/// Looks for all that a body touches.
pub struct Search<'a> {
    pub world: &'a World,
    /// The thing the body belongs to, and the square of the net it is in.
    pub me: ThingId,
    /// The ball of a burst: it reaches what others look through, and it does not take turns with other moving bodies.
    pub is_burst: bool,
    pub before: Option<Before>,
    /// See [`touch_ground`].
    pub lifts: bool,
}

/// One thing a body touches, or the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Meeting {
    pub touch: Touch,
    pub with: Option<ThingId>,
}

/// What a body touches, the ground last, and the surface the ground has there from now on.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    pub meetings: Vec<Meeting>,
    pub surface: Option<[f32; 2]>,
    /// So many things are near that the shipped game's list of them does not hold them.
    pub is_too_much: bool,
}

impl World {
    /// After every search: what the ground is like there is remembered, and whether the shipped game would have got through it.
    pub(crate) fn remember(&mut self, found: &Found) {
        if let Some(surface) = found.surface {
            self.underfoot = surface;
        }
        if found.is_too_much {
            self.stops_here(Fault::TooMuchAround);
        }
    }
}

/// A line reaches this much further than its length when others are looked for around it.
const REACH_OF_LINES: f32 = 1200.0;

/// Where a body and its way are: the middle and how far they reach.
struct Around {
    middle: Vector,
    reach: f32,
}

impl Search<'_> {
    fn length(way: Vector) -> f32 {
        coarse_root(way.square())
    }

    fn is_line(shape: Shape) -> bool {
        matches!(shape, Shape::Line { .. })
    }

    /// `length`: of the way of the body. The original sums it in one order to choose the others and in another to test them.
    fn around(&self, body: &Body, length: fn(Vector) -> f32) -> Around {
        let reach = body.shape.radius();
        match &self.before {
            None => Around { middle: body.place, reach: if Self::is_line(body.shape) { reach + REACH_OF_LINES } else { reach } },
            Some(before) => Around {
                middle: (body.place + before.place) / 2.0,
                reach: length(body.place - before.place) * 0.5 + reach,
            },
        }
    }

    /// Two balls around both of them touch. Lines never meet each other.
    fn in_reach(around: &Around, shape: Shape, other: &Body) -> bool {
        let mut reach = other.shape.radius() + around.reach;
        if Self::is_line(other.shape) {
            if Self::is_line(shape) {
                return false;
            }
            reach += REACH_OF_LINES;
        }
        (other.place - around.middle).square() <= reach * reach
    }

    /// The things near a body, from the squares of the net around its own.
    pub fn near(&self, body: &Body) -> Vec<ThingId> {
        const ALONG: u16 = 16;
        let cell = self.world.thing(self.me).cell;
        let around = self.around(body, Vector::coarse_length);
        let span = |at: u16| at.saturating_sub(1)..=(at + 1).min(ALONG - 1);
        let cells = span(cell / ALONG).flat_map(|row| span(cell % ALONG).map(move |column| row * ALONG + column));
        let things = cells.flat_map(|cell| &self.world.cells[usize::from(cell)]).copied();
        things
            .filter(|&other| {
                let theirs = &self.world.thing(other).body;
                other != self.me && !theirs.hollow && theirs.has_shape() && !(theirs.clear && self.is_burst) && Self::in_reach(&around, body.shape, theirs)
            })
            .collect()
    }

    /// Of two moving bodies only the later one looks for the other.
    fn is_my_turn(&self, other: ThingId) -> bool {
        !self.world.thing(other).body.moving || self.is_burst || other <= self.me
    }

    /// All that the body touches. A fast one is put back to the first hit on its way, so that it does not fly through.
    pub fn all(&self, body: &mut Body) -> Found {
        if body.hollow || usize::from(self.world.thing(self.me).cell) == CELLS {
            return Found::default();
        }
        /// The shipped game has room for fifty behind each other, the mark for the end included. What comes then is written over the place it has to go back to.
        const ROOM: usize = 50;
        let near = self.near(body);
        Found { is_too_much: near.len() >= ROOM, ..self.among(body, &near) }
    }

    /// The same among given things.
    pub fn among(&self, body: &mut Body, near: &[ThingId]) -> Found {
        if body.hollow || usize::from(self.world.thing(self.me).cell) == CELLS {
            return Found::default();
        }
        let goal = body.place;
        let around = self.around(body, Self::length);
        let on_way = self.first_on_way(body, near);
        let mut found = Found::default();
        let mut meet = |body: &Body, other: ThingId| {
            let touch = touch(&self.world.thing(other).body, body, self.before.as_ref());
            found.meetings.extend(touch.map(|touch| Meeting { touch, with: Some(other) }));
            touch.is_some()
        };
        let mut hits = false;
        for &other in near {
            if other != self.me && self.is_my_turn(other) && Self::in_reach(&around, body.shape, &self.world.thing(other).body) {
                hits |= meet(body, other);
            }
        }
        if let (Some((other, hit)), false) = (on_way, hits) {
            // It has to be there. Half way back to the hit, and then right at it.
            body.place = (hit + body.place) / 2.0;
            if !meet(body, other) {
                body.place = hit;
                if !meet(body, other) {
                    body.place = goal;
                }
            }
        }
        let on_foot = matches!(self.world.thing(self.me).kind, Kind::Pig(_)) && !self.is_burst;
        if let Some(landing) = touch_ground(&self.world.ground, body, self.before.as_ref(), self.lifts || self.world.is_lifting, on_foot) {
            found.meetings.push(Meeting { touch: landing.touch, with: None });
            found.surface = landing.surface;
        }
        found
    }

    /// The first thing on the way of a body that has moved further than its own size, and where its middle hits that. Puts
    /// the body just before it.
    fn first_on_way(&self, body: &mut Body, near: &[ThingId]) -> Option<(ThingId, Vector)> {
        let before = self.before.as_ref()?;
        let size = match body.shape {
            Shape::Box { half, .. } => half.x.min(half.y).min(half.z),
            other => other.radius(),
        };
        if Self::is_line(body.shape) || size >= Self::length(body.place - before.place) {
            return None;
        }
        let mut middle = Body::stiff(0.0, Shape::Line { length: 0.0 });
        middle.place = body.place;
        let mut first = None;
        for &other in near {
            let theirs = &self.world.thing(other).body;
            if other == self.me || !self.is_my_turn(other) || Self::is_line(theirs.shape) {
                continue;
            }
            if let Some(hit) = touch(theirs, &middle, Some(before)) {
                middle.place = hit.place;
                first = Some((other, hit.place));
            }
        }
        let (_, hit) = first?;
        let way = hit - before.place;
        body.place = if way.length() <= size {
            before.place
        } else {
            hit - way * coarse_inverse_root(way.square()) * size
        };
        first
    }
}

/// The first thing on a way, however hollow it is: where the way meets it. The squares of the net along the way are gone through
/// with all their neighbours, until the way is two squares past the one where something was found.
pub fn first_on_line(world: &World, from: Vector, to: Vector) -> Option<Vector> {
    const ALONG: i32 = 16;
    let [start, end] = [from, to].map(|v| [v.x, v.z].map(|v| whole(v) as i32));
    let square = |v: i32| (v + 0x4000) >> 11;
    let way = [0, 1].map(|i| end[i] - start[i]);
    let step = way.map(|way| if way < 0 { -1 } else { 1 });
    // Of the way, in 4096ths, up to the border of a square.
    let part = |at: [i32; 2], i: usize| match way[i] {
        0 => i32::MAX,
        way => (at[i] << 23).wrapping_sub(0x400_0000).wrapping_sub(start[i] << 12) / way,
    };
    let mut line = Body::stiff(0.0, Shape::Line { length: 0.0 });
    line.place = to;
    let before = Before { place: from, rotation: Matrix::ONE };
    let meet = |id: &ThingId| {
        let thing = world.thing(*id);
        if matches!(thing.kind, Kind::Effect(_)) || matches!(thing.body.shape, Shape::Line { .. }) {
            return None;
        }
        let place = touch(&thing.body, &line, Some(&before))?.place;
        Some((coarse_root((place - from).square()), place))
    };
    let nearer = |best: Option<(f32, Vector)>, other: (f32, Vector)| if best.is_some_and(|best| best.0 <= other.0) { best } else { Some(other) };
    let mut seen = [false; (ALONG * ALONG) as usize];
    let mut at = start.map(square);
    let last = end.map(square);
    let mut parts = [part(at, 0), part(at, 1)];
    let mut best: Option<(f32, Vector)> = None;
    let mut found_at = at;
    loop {
        if best.is_some() && [0, 1].into_iter().any(|i| (at[i] - found_at[i]).abs() > 1) {
            break;
        }
        for x in at[0] - 1..=at[0] + 1 {
            for z in at[1] - 1..=at[1] + 1 {
                if !(0..ALONG).contains(&x) || !(0..ALONG).contains(&z) || std::mem::replace(&mut seen[(z * ALONG + x) as usize], true) {
                    continue;
                }
                let here = world.cells[(z * ALONG + x) as usize].iter().filter_map(meet).fold(None, nearer);
                if let Some(here) = here.filter(|here| best.is_none_or(|best| here.0 < best.0)) {
                    (best, found_at) = (Some(here), at);
                }
            }
        }
        if way == [0; 2] {
            break;
        }
        let i = usize::from(parts[0] >= parts[1]);
        at[i] += step[i];
        parts[i] = part(at, i);
        if (0..2).any(|i| at[i] == step[i] + last[i]) {
            break;
        }
    }
    best.map(|(_, place)| place)
}
