//! The painted pictures of the menus, drawn anew three times as large: smooth along their edges and sharp across them.
//! They are cartoons with dark outlines, so nearly everything in them is an edge. It happens on the player's PC, from the player's own files.
//!
//! First a picture is made twice as large two times. Every new point goes along the edge it lies on, not across. Then the points beside an
//! edge take the colour that lies further away from it, which draws a soft edge together. What is not drawn is cut out at last.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::art::Image;

/// The redrawn picture has so many points for each one of the shipped one: as many as a screen of 1440 lines shows.
pub const TIMES: usize = 3;

/// Made as large as this first, and then brought down to [`TIMES`].
const LARGE: usize = 4;

/// A picture is drawn anew in blocks of this side, with so much more around each of them as has a part in it.
const BLOCK: usize = 64;
const AROUND: usize = 8;

/// Points of a picture. The last number of each says how light it is; edges are looked for in that.
struct Field<const N: usize> {
    size: [usize; 2],
    points: Vec<[f32; N]>,
}

impl<const N: usize> Field<N> {
    fn light(&self, at: usize) -> f32 {
        self.points[at][N - 1]
    }

    /// Between the second and the third of four points in a row.
    fn mean(&self, places: [usize; 4]) -> [f32; N] {
        let [far, near, next, beyond] = places.map(|at| &self.points[at]);
        std::array::from_fn(|i| (9.0 * (near[i] + next[i]) - far[i] - beyond[i]) / 16.0)
    }

    /// Twice as large. First come the points in the middle of four, then those between two. At the edge nothing is right: nobody looks there.
    fn doubled(&self) -> Field<N> {
        const REACH: usize = 3;
        let [width, height] = self.size;
        let mut large = Field { size: self.size.map(|side| 2 * side), points: vec![[0.0; N]; 4 * self.points.len()] };
        let row = large.size[0];
        for (at, point) in self.points.iter().enumerate() {
            let at = at / width * 2 * row + at % width * 2;
            for i in [at, at + 1, at + row, at + row + 1] {
                large.points[i] = *point;
            }
        }
        for y in 1..height - 2 {
            for x in 1..width - 2 {
                let at = y * width + x;
                let (mut up, mut down) = (0.0, 0.0);
                for from in [at - width - 1, at - 1, at + width - 1] {
                    let [a, b, c, d] = [0, 1, 2, 3].map(|i| self.light(from + i));
                    let [e, f, g, h] = [0, 1, 2, 3].map(|i| self.light(from + width + i));
                    up += (b - e).abs() + (c - f).abs() + (d - g).abs();
                    down += (a - f).abs() + (b - g).abs() + (c - h).abs();
                }
                let along_up = || self.mean([at + 2 - width, at + 1, at + width, at + 2 * width - 1]);
                let along_down = || self.mean([at - width - 1, at, at + width + 1, at + 2 * width + 2]);
                large.points[2 * y * row + 2 * x + row + 1] = the_better([up, down], along_up, along_down);
            }
        }
        // Of the points around a new one those beside it and above and below it are known now.
        for y in REACH..2 * height - REACH {
            for x in (REACH + (y + REACH + 1) % 2..2 * width - REACH).step_by(2) {
                let at = y * row + x;
                let (mut level, mut upright) = (0.0, 0.0);
                for from in [at, at - row + 1, at - row - 1, at + row + 1, at + row - 1, at + 2, at - 2] {
                    level += (large.light(from - 1) - large.light(from + 1)).abs();
                }
                for from in [at, at - row + 1, at - row - 1, at + row + 1, at + row - 1, at + 2 * row, at - 2 * row] {
                    upright += (large.light(from - row) - large.light(from + row)).abs();
                }
                let along = || large.mean([at - 3, at - 1, at + 1, at + 3]);
                let upwards = || large.mean([at - 3 * row, at - row, at + row, at + 3 * row]);
                large.points[at] = the_better([level, upright], along, upwards);
            }
        }
        for point in &mut large.points {
            *point = point.map(|part| part.clamp(0.0, 1.0));
        }
        large
    }
}

/// Of two ways the one along which less changes, or a mixture where both are much alike.
fn the_better<const N: usize>([one, other]: [f32; 2], first: impl Fn() -> [f32; N], second: impl Fn() -> [f32; N]) -> [f32; N] {
    const CLEARLY: f32 = 1.15;
    const COUNTS: f32 = 4.0;
    let [height, width] = [1.0 + COUNTS * one, 1.0 + COUNTS * other];
    if height > CLEARLY * width {
        return second();
    }
    if width > CLEARLY * height {
        return first();
    }
    let weight = |change: f32| 1.0 / (1.0 + (2.0 * COUNTS * change).powi(5));
    let part = weight(one) / (weight(one) + weight(other));
    let (first, second) = (first(), second());
    std::array::from_fn(|i| first[i] * part + second[i] * (1.0 - part))
}

/// Numbers of a picture, each the mean of those around it.
fn blurred(numbers: &[f32], [width, height]: [usize; 2], wide: f32) -> Vec<f32> {
    let reach = (3.0 * wide + 1.0) as isize;
    let near: Vec<f32> = (-reach..=reach).map(|i| (-((i * i) as f32) / (2.0 * wide * wide)).exp()).collect();
    let all: f32 = near.iter().sum();
    let near: Vec<f32> = near.iter().map(|part| part / all).collect();
    let mut rows = vec![0.0; numbers.len()];
    let reach = reach as usize;
    let mut longer = vec![0.0; width + near.len()];
    for (from, to) in numbers.chunks_exact(width).zip(rows.chunks_exact_mut(width)) {
        longer[..reach].fill(from[0]);
        longer[reach..reach + width].copy_from_slice(from);
        longer[reach + width..].fill(from[width - 1]);
        for (i, part) in near.iter().enumerate() {
            for (to, number) in to.iter_mut().zip(&longer[i..]) {
                *to += number * part;
            }
        }
    }
    let mut out = vec![0.0; numbers.len()];
    for (y, to) in out.chunks_exact_mut(width).enumerate() {
        for (i, part) in near.iter().enumerate() {
            let from = (y + i).saturating_sub(reach).min(height - 1) * width;
            for (to, number) in to.iter_mut().zip(&rows[from..from + width]) {
                *to += number * part;
            }
        }
    }
    out
}

/// How much the numbers rise to the right and down at a point.
fn slope(numbers: &[f32], [width, height]: [usize; 2], x: usize, y: usize) -> [f32; 2] {
    let at = |x: usize, y: usize| numbers[y * width + x];
    let across = at((x + 1).min(width - 1), y) - at(x.saturating_sub(1), y);
    let down = at(x, (y + 1).min(height - 1)) - at(x, y.saturating_sub(1));
    [across / 2.0, down / 2.0]
}

/// Draws all edges together.
fn sharpened(field: &Field<4>) -> Field<4> {
    const FINE: f32 = 0.8;
    const WIDE: f32 = 1.6;
    /// So steep an edge counts in full.
    const STEEP: f32 = 1.0 / 12.0;
    const FAR: f32 = 11.0;
    let size = field.size;
    let light: Vec<f32> = field.points.iter().map(|point| point[3]).collect();
    let light = blurred(&light, size, FINE);
    let everywhere = || (0..size[1]).flat_map(|y| (0..size[0]).map(move |x| (x, y)));
    let edge: Vec<f32> = everywhere().map(|(x, y)| { let [across, down] = slope(&light, size, x, y); (across.hypot(down) / STEEP).min(1.0) }).collect();
    let edge = blurred(&edge, size, WIDE);
    let point = |(x, y): (usize, usize)| {
        let [across, down] = slope(&edge, size, x, y);
        if across == 0.0 && down == 0.0 {
            return field.points[y * size[0] + x];
        }
        let from = |at: usize, by: f32, side: usize| (at as f32 - FAR * by).clamp(0.0, side as f32 - 1.0);
        let (x, y) = (from(x, across, size[0]), from(y, down, size[1]));
        let (left, top) = ((x as usize).min(size[0] - 2), (y as usize).min(size[1] - 2));
        let (right, low) = (x - left as f32, y - top as f32);
        let at = top * size[0] + left;
        let [a, b, c, d] = [at, at + 1, at + size[0], at + size[0] + 1].map(|at| &field.points[at]);
        std::array::from_fn(|i| (a[i] * (1.0 - right) + b[i] * right) * (1.0 - low) + (c[i] * (1.0 - right) + d[i] * right) * low)
    };
    Field { size, points: everywhere().map(point).collect() }
}

/// The colours, and behind the edges of what is drawn those of the points beside it. So an outline does not get thin where it is cut out.
fn colours(image: &Image) -> Field<4> {
    const ROUNDS: usize = 4;
    let [width, height] = image.size;
    let mut known: Vec<Option<[f32; 3]>> = image.pixels.iter().map(|&[red, green, blue, solid]| (solid > 127).then(|| [red, green, blue].map(|part| f32::from(part) / 255.0))).collect();
    for _ in 0..ROUNDS {
        let before = known.clone();
        for (i, point) in known.iter_mut().enumerate().filter(|(_, point)| point.is_none()) {
            let (x, y) = (i % width, i / width);
            let around = (y.saturating_sub(1)..(y + 2).min(height)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(width)).map(move |x| y * width + x));
            let (sum, count) = around.filter_map(|i| before[i]).fold(([0.0; 3], 0.0), |(sum, count), colour| (std::array::from_fn(|i| sum[i] + colour[i]), count + 1.0));
            if count > 0.0 {
                *point = Some(sum.map(|part| part / count));
            }
        }
    }
    let points = known.into_iter().map(|point| {
        let [red, green, blue] = point.unwrap_or_default();
        [red, green, blue, 0.3 * red + 0.55 * green + 0.15 * blue]
    });
    Field { size: image.size, points: points.collect() }
}

/// How solid each point is, with a clean edge. Nothing if all of it is.
fn shape(image: &Image) -> Option<Vec<f32>> {
    const WIDE: f32 = 1.6;
    const HARD: f32 = 4.0;
    if image.pixels.iter().all(|pixel| pixel[3] == 255) {
        return None;
    }
    let field = Field { size: image.size, points: image.pixels.iter().map(|pixel| [f32::from(pixel[3]) / 255.0]).collect() };
    let large = field.doubled().doubled();
    let solid: Vec<f32> = large.points.iter().map(|point| point[0]).collect();
    Some(blurred(&solid, large.size, WIDE).into_iter().map(|solid| ((solid - 0.5) * HARD + 0.5).clamp(0.0, 1.0)).collect())
}

/// The part of a picture that begins at `from`, [`TIMES`] as large. Around it lies [`AROUND`] of the picture, or what goes on as its edge.
fn block(image: &Image, from: [usize; 2], size: [usize; 2]) -> Image {
    let inside = |at: usize, axis: usize| (from[axis] + at).saturating_sub(AROUND).min(image.size[axis] - 1);
    let wide = size.map(|side| side + 2 * AROUND);
    let pixels = (0..wide[1]).flat_map(|y| (0..wide[0]).map(move |x| (x, y))).map(|(x, y)| image.pixels[inside(y, 1) * image.size[0] + inside(x, 0)]);
    let part = Image { size: wide, pixels: pixels.collect() };
    let new = size.map(|side| side * TIMES);
    if part.pixels.iter().all(|&pixel| pixel == part.pixels[0] || pixel[3] == 0 && part.pixels[0][3] == 0) {
        return Image { size: new, pixels: vec![part.pixels[0]; new[0] * new[1]] };
    }
    let large = sharpened(&colours(&part).doubled().doubled());
    let shape = shape(&part);
    let row = large.size[0];
    // Which of the large points lie in a point of the new picture, and how much of each. Doubled two times, a point lies at the first of its
    // four and not in their middle.
    let parts = |at: usize| {
        const OFF: f32 = 1.5;
        let long = LARGE as f32 / TIMES as f32;
        let from = (AROUND * LARGE) as f32 - OFF + at as f32 * long;
        (from as usize..(from + long).ceil() as usize).map(move |i| (i, ((from + long).min(i as f32 + 1.0) - from.max(i as f32)) / long))
    };
    let across: Vec<Vec<(usize, f32)>> = (0..new[0]).map(|x| parts(x).collect()).collect();
    let mut pixels = Vec::with_capacity(new[0] * new[1]);
    for y in 0..new[1] {
        let down: Vec<(usize, f32)> = parts(y).collect();
        for across in &across {
            let (mut sum, mut solid, mut all) = ([0.0; 3], 0.0, [0.0; 3]);
            for &(y, down) in &down {
                for &(x, across) in across {
                    let i = y * row + x;
                    let whole = down * across;
                    let part = whole * shape.as_ref().map_or(1.0, |shape| shape[i]);
                    let point = &large.points[i];
                    solid += part;
                    for channel in 0..3 {
                        sum[channel] += point[channel] * part;
                        all[channel] += point[channel] * whole;
                    }
                }
            }
            // What is not drawn has a colour, too: the card mixes it in at the edge.
            let colour = if solid > 0.0 { sum.map(|part| part / solid) } else { all };
            let [red, green, blue] = colour.map(|part| (part * 255.0 + 0.5) as u8);
            pixels.push([red, green, blue, (solid * 255.0 + 0.5) as u8]);
        }
    }
    Image { size: new, pixels }
}

/// Many pictures at once, on all processors, each [`TIMES`] as large.
pub fn all(images: &[Image]) -> Vec<Image> {
    let blocks = |image: &Image| {
        let [width, height] = image.size;
        (0..height).step_by(BLOCK).flat_map(move |y| (0..width).step_by(BLOCK).map(move |x| ([x, y], [BLOCK.min(width - x), BLOCK.min(height - y)])))
    };
    let work: Vec<(usize, [usize; 2], [usize; 2])> = images.iter().enumerate().flat_map(|(i, image)| blocks(image).map(move |(from, size)| (i, from, size))).collect();
    let next = AtomicUsize::new(0);
    let draw = || {
        let mut done = Vec::new();
        while let Some(&(i, from, size)) = work.get(next.fetch_add(1, Ordering::Relaxed)) {
            done.push((i, from, block(&images[i], from, size)));
        }
        done
    };
    let count = std::thread::available_parallelism().map_or(1, usize::from).min(work.len().max(1));
    let done: Vec<(usize, [usize; 2], Image)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..count).map(|_| scope.spawn(draw)).collect();
        threads.into_iter().flat_map(|thread| thread.join().expect("drawing does not fail")).collect()
    });
    let mut out: Vec<Image> = images.iter().map(|image| {
        let size = image.size.map(|side| side * TIMES);
        Image { size, pixels: vec![[0; 4]; size[0] * size[1]] }
    }).collect();
    for (i, from, block) in done {
        let [left, top] = from.map(|side| side * TIMES);
        let row = out[i].size[0];
        for (y, points) in block.pixels.chunks_exact(block.size[0]).enumerate() {
            let at = (top + y) * row + left;
            out[i].pixels[at..at + points.len()].copy_from_slice(points);
        }
    }
    out
}

/// Pictures that lie side by side on the screen: each by its number, and where. They are drawn anew as one, so that no seam shows.
pub type Joined = &'static [(usize, [usize; 2])];

/// All pictures of a row of them, those that belong together as one.
pub fn all_joined(images: &[Image], joined: &[Joined]) -> Vec<Image> {
    let groups: Vec<Joined> = joined.iter().copied().filter(|group| group.iter().all(|&(i, _)| i < images.len())).collect();
    let mut work: Vec<Image> = groups.iter().map(|group| {
        let size = [0, 1].map(|axis| group.iter().map(|&(i, at)| at[axis] + images[i].size[axis]).max().unwrap_or(0));
        let mut sheet = Image { size, pixels: vec![[0; 4]; size[0] * size[1]] };
        for &(i, at) in group.iter() {
            sheet.lay(&images[i], at);
        }
        sheet
    }).collect();
    let count = work.len();
    work.extend(images.iter().cloned());
    for &(i, _) in groups.iter().copied().flatten() {
        // It comes out of the joined picture.
        work[count + i] = Image { size: [0, 0], pixels: Vec::new() };
    }
    let mut done = all(&work);
    let mut out = done.split_off(count);
    for (group, sheet) in groups.iter().zip(&done) {
        for &(i, at) in group.iter().rev() {
            out[i] = sheet.part(at.map(|side| side * TIMES), images[i].size.map(|side| side * TIMES));
        }
    }
    out
}

/// A newspaper with its article and its photo laid on it, drawn anew as one. The photo keeps most of its grain: drawn along its edges, that
/// would turn into little lines.
pub fn paper(page: &Image, article: &(Image, [usize; 2]), photo: &(Image, [usize; 2])) -> Image {
    /// From where to where the photo gets its grain back, in points from its edge: the frame is drawn anew.
    const FROM: usize = 6;
    const TO: usize = 12;
    let mut whole = page.clone();
    for (image, at) in [article, photo] {
        whole.lay(image, *at);
    }
    let mut made = all(std::slice::from_ref(&whole)).swap_remove(0);
    let (photo, [left, top]) = photo;
    let depth = depth(photo, TO);
    keep_grain(&mut made, &whole, |x, y| {
        let (Some(x), Some(y)) = (x.checked_sub(*left), y.checked_sub(*top)) else { return 0.0 };
        let inside = if x < photo.size[0] && y < photo.size[1] { depth[y * photo.size[0] + x].saturating_sub(FROM) } else { 0 };
        inside as f32 / (TO - FROM) as f32
    });
    made
}

/// A picture that is painted as finely as a photo, with its grain.
pub fn relief(image: &Image) -> Image {
    let mut made = all(std::slice::from_ref(image)).swap_remove(0);
    keep_grain(&mut made, image, |_, _| 1.0);
    made
}

/// Mixes the picture as it was into the one drawn anew. `share`: how much of it at a point of the shipped picture, of the most there can be.
fn keep_grain(made: &mut Image, before: &Image, share: impl Fn(usize, usize) -> f32) {
    const MOST: f32 = 0.65;
    let width = made.size[0];
    for (i, point) in made.pixels.iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        let share = MOST * share(x / TIMES, y / TIMES);
        if share > 0.0 {
            let plain = before.between(x, y);
            for channel in 0..3 {
                point[channel] = (f32::from(point[channel]) * (1.0 - share) + plain[channel] * share + 0.5) as u8;
            }
        }
    }
}

/// Lands that lie side by side on a map, each of which gets a colour of its own later. Drawn anew by themselves they leave gaps where several
/// meet, and lie over each other: there it is made even again.
pub fn lands(images: &[Image], at: &[[usize; 2]]) -> Vec<Image> {
    const NEAR: usize = 3;
    const WHOLE: f32 = 255.0;
    let mut made = all(images);
    let places: Vec<[usize; 2]> = at.iter().map(|place| place.map(|side| side * TIMES)).collect();
    let count = places.len().min(made.len());
    let size = [0, 1].map(|axis| (0..count).map(|i| places[i][axis] + made[i].size[axis]).max().unwrap_or(0) + NEAR);
    let mut sum = vec![0.0; size[0] * size[1]];
    // Whose a point is for the most part, counted from 1.
    let mut owner = vec![0; sum.len()];
    let spots = |made: &[Image], i: usize| -> Vec<(usize, usize)> {
        let ([left, top], [width, height]) = (places[i], made[i].size);
        (0..width * height).map(|k| (k, (top + k / width) * size[0] + left + k % width)).collect()
    };
    for i in 0..count {
        for (k, spot) in spots(&made, i) {
            let solid = f32::from(made[i].pixels[k][3]);
            sum[spot] += solid;
            if solid > WHOLE / 2.0 {
                owner[spot] = i + 1;
            }
        }
    }
    let around = |spot: usize| {
        let (x, y) = (spot % size[0], spot / size[0]);
        (y.saturating_sub(NEAR)..(y + NEAR + 1).min(size[1])).flat_map(move |y| (x.saturating_sub(NEAR)..(x + NEAR + 1).min(size[0])).map(move |x| y * size[0] + x))
    };
    for i in 0..count {
        for (k, spot) in spots(&made, i) {
            let solid = f32::from(made[i].pixels[k][3]);
            let new = if sum[spot] > WHOLE {
                solid * WHOLE / sum[spot]
            } else if sum[spot] < WHOLE {
                let near: Vec<usize> = around(spot).map(|spot| owner[spot]).filter(|&owner| owner != 0).collect();
                if near.iter().all(|&owner| Some(&owner) == near.first()) {
                    continue;
                }
                // The gap goes to the one that has the most of the points around.
                let most = near.iter().max_by_key(|&&one| (near.iter().filter(|&&other| other == one).count(), one));
                if most == Some(&(i + 1)) { solid + WHOLE - sum[spot] } else { continue }
            } else {
                continue;
            };
            made[i].pixels[k][3] = (new + 0.5) as u8;
        }
    }
    made
}

/// How far each point lies inside of what is drawn, up to `most`.
fn depth(image: &Image, most: usize) -> Vec<usize> {
    let [width, height] = image.size;
    let mut depth: Vec<usize> = image.pixels.iter().map(|pixel| if pixel[3] == 0 { 0 } else { most }).collect();
    for step in 1..most {
        let before = depth.clone();
        for (i, own) in depth.iter_mut().enumerate().filter(|(_, own)| **own == most) {
            let (x, y) = (i % width, i / width);
            let is_edge = x == 0 || y == 0 || x + 1 == width || y + 1 == height;
            if is_edge || [i - 1, i + 1, i - width, i + width].iter().any(|&beside| before[beside] < step) {
                *own = step;
            }
        }
    }
    depth
}

impl Image {
    /// The colour at a point of a picture [`TIMES`] as large, mixed from the four around it.
    fn between(&self, x: usize, y: usize) -> [f32; 3] {
        let at = |i: usize, side: usize| {
            let at = ((i as f32 + 0.5) / TIMES as f32 - 0.5).clamp(0.0, side as f32 - 1.0);
            (at as usize, (at as usize + 1).min(side - 1), at.fract())
        };
        let ((left, right, across), (top, bottom, down)) = (at(x, self.size[0]), at(y, self.size[1]));
        let pixel = |x: usize, y: usize| self.pixels[y * self.size[0] + x].map(f32::from);
        let [a, b, c, d] = [pixel(left, top), pixel(right, top), pixel(left, bottom), pixel(right, bottom)];
        std::array::from_fn(|i| (a[i] * (1.0 - across) + b[i] * across) * (1.0 - down) + (c[i] * (1.0 - across) + d[i] * across) * down)
    }

    pub(super) fn part(&self, [left, top]: [usize; 2], size: [usize; 2]) -> Image {
        let rows = self.pixels.chunks_exact(self.size[0]).skip(top).take(size[1]);
        Image { size, pixels: rows.flat_map(|row| &row[left..left + size[0]]).copied().collect() }
    }

    /// What reaches over the edge is cut off.
    fn lay(&mut self, other: &Image, [left, top]: [usize; 2]) {
        let long = other.size[0].min(self.size[0].saturating_sub(left));
        for (y, row) in other.pixels.chunks_exact(other.size[0].max(1)).enumerate().take(self.size[1].saturating_sub(top)) {
            let at = (top + y) * self.size[0] + left;
            for (to, from) in self.pixels[at..at + long].iter_mut().zip(row).filter(|(_, from)| from[3] != 0) {
                *to = *from;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(rows: &[&str]) -> Image {
        let pixel = |sign: u8| match sign {
            b'.' => [0; 4],
            b'#' => [0, 0, 0, 255],
            _ => [200, 100, 0, 255],
        };
        Image { size: [rows[0].len(), rows.len()], pixels: rows.iter().flat_map(|row| row.bytes()).map(pixel).collect() }
    }

    fn at(image: &Image, x: usize, y: usize) -> [u8; 4] {
        image.pixels[y * image.size[0] + x]
    }

    #[test]
    fn a_plain_picture_stays_plain() {
        let made = all(&[image(&["oooo"; 5]), image(&["...."; 5])]);
        assert_eq!((made[0].size, made[1].size), ([12, 15], [12, 15]));
        assert!(made[0].pixels.iter().all(|&pixel| pixel == [200, 100, 0, 255]) && made[1].pixels.iter().all(|pixel| pixel[3] == 0));
    }

    #[test]
    fn an_edge_stays_where_it_is_and_gets_sharp() {
        let made = &all(&[image(&["oooooo######"; 12])])[0];
        // It lies between the points 17 and 18.
        let row: Vec<u8> = (0..36).map(|x| at(made, x, 18)[0]).collect();
        assert!(row[..16].iter().all(|&red| red > 190) && row[20..].iter().all(|&red| red < 10), "{row:?}");
        assert!((90..=110).contains(&((u16::from(row[17]) + u16::from(row[18])) / 2)), "{row:?}");
    }

    #[test]
    fn a_slope_is_cut_out_without_steps() {
        let rows: Vec<String> = (0..16).map(|y| (0..16).map(|x| if x < y { 'o' } else { '.' }).collect()).collect();
        let made = &all(&[image(&rows.iter().map(String::as_str).collect::<Vec<_>>())])[0];
        // Every row ends one point further than the one above it.
        let ends: Vec<usize> = (15..36).map(|y| (0..48).filter(|&x| at(made, x, y)[3] > 127).count()).collect();
        assert!(ends.windows(2).all(|two| two[1] == two[0] + 1), "{ends:?}");
    }

    #[test]
    fn the_depth_of_a_picture_grows_from_its_edge() {
        assert_eq!(depth(&image(&[".oooo", ".oooo", ".oooo", ".oooo", ".oooo"]), 3), [0, 1, 1, 1, 1, 0, 1, 2, 2, 1, 0, 1, 2, 2, 1, 0, 1, 2, 2, 1, 0, 1, 1, 1, 1]);
    }

    #[test]
    fn lands_leave_no_gap_between_them() {
        // Three that meet in one point.
        let rows = ["aaaaabbbbb", "aaaaabbbbb", "aaaaabbbbb", "aaaaabbbbb", "cccccccccc", "cccccccccc", "cccccccccc", "cccccccccc"];
        let land = |sign: char| image(&rows.map(|row| row.chars().map(|own| if own == sign { 'o' } else { '.' }).collect::<String>()).each_ref().map(String::as_str));
        let made = lands(&['a', 'b', 'c'].map(land), &[[0; 2]; 3]);
        for i in 0..made[0].pixels.len() {
            let all: i32 = made.iter().map(|image| i32::from(image.pixels[i][3])).sum();
            assert!((254..=257).contains(&all), "{i}: {all}");
        }
    }

    #[test]
    fn a_paper_has_its_article_and_its_photo() {
        let [page, article, photo] = [image(&["oooooooooo"; 30]), image(&["###"; 3]), image(&["##########"; 26])];
        let made = paper(&page, &(article, [2, 1]), &(photo, [0, 8]));
        assert_eq!(made.size, [30, 90]);
        assert_eq!((at(&made, 28, 2)[0], at(&made, 10, 7)[0]), (200, 0), "page and article");
        assert_eq!(at(&made, 15, 60)[0], 0, "the photo, which is cut off below");
    }

    #[test]
    fn joined_pictures_have_no_seam() {
        const PAIR: Joined = &[(0, [0, 0]), (1, [8, 0])];
        let whole = image(&["ooooooo##ooooooo"; 12]);
        let halves = [whole.part([0, 0], [8, 12]), whole.part([8, 0], [8, 12])];
        let made = all_joined(&halves, &[PAIR]);
        let one = &all(&[whole])[0];
        assert!((0..36).all(|y| (0..24).all(|x| at(&made[0], x, y) == at(one, x, y) && at(&made[1], x, y) == at(one, x + 24, y))));
    }
}
