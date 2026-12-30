//! The game's letters in hard points: each point is letter or not. The shipped ones have shades at their edges, which a large screen
//! smears. All strokes are two points wide and all letters equally high here, also those with an accent, which are thin and low in the
//! shipped fonts: they are the plain letter with the accent above it. It happens on the player's PC, from the player's own files.

use std::collections::HashSet;
use std::ops::RangeInclusive;

use super::art::{FIRST_LETTER, Image};

/// The sheet has every point so many times, so that it stays hard when the card draws it at any size.
pub const TIMES: usize = 6;

/// Hearts and buttons, counted from [`FIRST_LETTER`]. They keep their shades.
const SIGNS: RangeInclusive<usize> = 61..=73;

/// Letters that are the same on both sides are made exactly so.
const LEFT_AND_RIGHT: &[u8] = b"AIMOTUVWX";
const ABOVE_AND_BELOW: &[u8] = b"CDOX";
/// These have strokes of one point inside, which would grow together.
const NARROW: &[u8] = b"08#$%&*@";

/// From this share of light on, a point belongs to the letter.
const LEAST: f32 = 0.5;
/// The slanting stroke of an N would fill the whole letter. This is for what lies between its upright strokes.
const LEAST_IN_N: f32 = 0.65;
/// This much shows where a letter begins and ends.
const FAINT: f32 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Accent {
    Grave,
    Acute,
    Hat,
    Tilde,
    Dots,
}

/// The letters with an accent, in the order of the fonts, by the plain letter and its accents. Between A and E stands one with a hook.
const ACCENTED: [(usize, u8, &[Accent]); 6] = {
    use Accent::*;
    const FOUR: &[Accent] = &[Grave, Acute, Hat, Dots];
    const FIVE: &[Accent] = &[Grave, Acute, Hat, Tilde, Dots];
    [(78, b'A', FIVE), (84, b'E', FOUR), (88, b'I', FOUR), (92, b'N', &[Tilde]), (93, b'O', FIVE), (98, b'U', FOUR)]
};
/// By their places: letters of the small font of the battle that have too few points to be mended. They are drawn anew; the last is the
/// sharp S.
const DRAWN: [(usize, [&str; 8]); 6] = [
    (18, [".###.", "##.##", "...##", ".###.", "...##", "...##", "##.##", ".###."]),
    (20, ["######", "##....", "##....", "#####.", "....##", "....##", "##..##", ".####."]),
    (23, [".####.", "##..##", "##..##", ".####.", "##..##", "##..##", "##..##", ".####."]),
    (24, [".####.", "##..##", "##..##", ".#####", "....##", "....##", "...##.", "..##.."]),
    (54, ["##....##", "##....##", "##....##", "##....##", "##.##.##", "########", "###..###", "##....##"]),
    (102, [".####.", "##..##", "##..##", "##.##.", "##..##", "##..##", "##.##.", "##...."]),
];

/// A letter in hard points. An accent stands on so many rows above the place of the letter.
pub struct Letter {
    pub image: Image,
    pub above: usize,
}

fn light([red, green, blue, solid]: [u8; 4]) -> f32 {
    if solid == 0 { 0.0 } else { f32::from(red.max(green).max(blue)) / 255.0 }
}

/// Every point so many times.
pub fn enlarged(image: &Image) -> Image {
    let [width, height] = image.size;
    let size = [width * TIMES, height * TIMES];
    let point = |at: usize| image.pixels[at / size[0] / TIMES * width + at % size[0] / TIMES];
    Image { size, pixels: (0..size[0] * size[1]).map(point).collect() }
}

/// The points of a letter by column and row, in a picture of this size.
struct Points {
    size: [usize; 2],
    above: usize,
    set: HashSet<(usize, usize)>,
}

impl Points {
    fn columns(&self) -> Option<(usize, usize)> {
        Some((self.set.iter().map(|spot| spot.0).min()?, self.set.iter().map(|spot| spot.0).max()?))
    }

    /// A lower letter is stretched so that it goes from the first to the last of these rows. Tips are often too faint to count.
    fn stretched_to(self, (first, last): (usize, usize)) -> Points {
        let rows = || self.set.iter().map(|spot| spot.1);
        let Some((top, bottom)) = rows().min().zip(rows().max()) else { return self };
        let (long, wanted) = (bottom + 1 - top, last + 1 - first);
        if long >= wanted {
            return self;
        }
        let from = |y: usize| top + (2 * (y - first) + 1) * long / (2 * wanted);
        let spots = (first..=last).flat_map(|y| (0..self.size[0]).map(move |x| (x, y)));
        let set = spots.filter(|&(x, y)| self.set.contains(&(x, from(y)))).collect();
        Points { set, ..self }
    }

    /// With an accent. `width` is that of the accented letter in the font, `rim` how much room is needed around.
    fn with_accent(self, accent: Accent, width: usize, rim: usize) -> Points {
        let Some((left, right)) = self.columns() else { return self };
        let top = self.set.iter().map(|spot| spot.1).min().unwrap_or(0);
        let long = right - left + 1;
        let is_large = self.size[1] > 20;
        // The points of a battle are twice as high as wide.
        let dot_height = [[2, 2], [1, 2]][rim.min(1)][usize::from(is_large)];
        let accent_rows: &[&str] = match accent {
            Accent::Grave => &["##..", ".##."],
            Accent::Acute => &[".##.", "##.."],
            Accent::Hat => &[".##.", "#..#"],
            Accent::Tilde => &[".#.#", "#.#."],
            Accent::Dots => &[],
        };
        let high = if accent == Accent::Dots { dot_height } else { accent_rows.len() };
        let above = (high + 1 + rim).saturating_sub(top);
        let width = width.max(long + 2 * rim);
        let begin = if rim > 0 { rim } else { (width - long) / 2 };
        let first_row = above + top - 1 - high;
        let mut set: HashSet<(usize, usize)> = self.set.iter().map(|&(x, y)| (x - left + begin, y + above)).collect();
        if accent == Accent::Dots {
            const WIDE: usize = 2;
            let inside = if long < 8 { 0 } else { (long - 5) / 3 };
            for from in [begin + inside, (begin + long).saturating_sub(inside + WIDE)] {
                set.extend((from..from + WIDE).flat_map(|x| (first_row..first_row + high).map(move |y| (x, y))));
            }
        } else {
            let from = (begin + long / 2).saturating_sub(2);
            set.extend(drawn(accent_rows).map(|(x, y)| (from + x, first_row + y)));
        }
        set.retain(|spot| spot.0 < width);
        Points { size: [width, self.size[1] + above], above, set }
    }

    /// With a dark rim of one point all round, and in the large fonts the same once more to the right and down.
    fn painted(&self, bright: [u8; 4], rim: Option<([u8; 4], bool)>) -> Letter {
        let [width, height] = self.size;
        let is_near = |x: usize, y: usize| (x.saturating_sub(1)..=x + 1).any(|x| (y.saturating_sub(1)..=y + 1).any(|y| self.set.contains(&(x, y))));
        let point = |at: usize| {
            let (x, y) = (at % width, at / width);
            match rim {
                _ if self.set.contains(&(x, y)) => bright,
                Some((dark, has_shadow)) if is_near(x, y) || (has_shadow && x > 0 && y > 0 && is_near(x - 1, y - 1)) => dark,
                _ => [0; 4],
            }
        };
        Letter { image: Image { size: self.size, pixels: (0..width * height).map(point).collect() }, above: self.above }
    }
}

fn drawn(rows: &'static [&str]) -> impl Iterator<Item = (usize, usize)> {
    rows.iter().enumerate().flat_map(|(y, row)| row.bytes().enumerate().filter(|&(_, sign)| sign == b'#').map(move |(x, _)| (x, y)))
}

/// The points of a font that are letter or rim, all signs left out, and how light the lightest is.
fn points_of(letters: &[Image]) -> (Vec<[u8; 4]>, f32) {
    let all = letters.iter().enumerate().filter(|(i, _)| !SIGNS.contains(i)).flat_map(|(_, image)| image.pixels.iter().copied());
    let all: Vec<[u8; 4]> = all.filter(|pixel| pixel[3] != 0).collect();
    let most = all.iter().map(|&pixel| light(pixel)).fold(0.01, f32::max);
    (all, most)
}

/// All letters of a font, not enlarged yet. `shapes` is the same font in the colour that gives all others their shapes: each colour has
/// shades of its own, and a letter must not change when its line is chosen.
pub fn hard(letters: &[Image], shapes: &[Image]) -> Vec<Letter> {
    let (all, most) = points_of(letters);
    let mean = |pixels: Vec<[u8; 4]>| {
        let part = |i: usize| (pixels.iter().map(|pixel| u32::from(pixel[i])).sum::<u32>() / pixels.len().max(1) as u32) as u8;
        [part(0), part(1), part(2), 255]
    };
    let bright = mean(all.iter().copied().filter(|&pixel| light(pixel) > 0.8 * most).collect());
    let dark: Vec<[u8; 4]> = all.iter().copied().filter(|&pixel| light(pixel) < 0.3 * most).collect();
    // The letters of a battle have a dark rim. Elsewhere dark points are only the ends of light ones.
    let has_rim = dark.len() * 2 > all.len();
    let height = letters.iter().map(|image| image.size[1]).max().unwrap_or(0);
    let is_large = height > 20;
    let rim = has_rim.then(|| (mean(dark), is_large));
    let (_, most) = points_of(shapes);
    let shares: Vec<Shares> = shapes.iter().map(|image| Shares::of(image, most)).collect();
    // As high as this one are all letters and digits.
    let whole = shares.get(usize::from(b'H' - FIRST_LETTER)).and_then(Shares::rows);
    let plain = |i: usize| {
        let letter = i as u8 + FIRST_LETTER;
        let points = Points { size: shares[i].size, above: 0, set: shares[i].letter(letter) };
        match whole.filter(|_| letter.is_ascii_alphanumeric()) {
            Some(whole) => points.stretched_to(whole),
            None => points,
        }
    };
    letters.iter().enumerate().map(|(i, image)| {
        if SIGNS.contains(&i) {
            return Letter { image: image.clone(), above: 0 };
        }
        let accent = ACCENTED.iter().find_map(|&(first, letter, accents)| Some((letter, *accents.get(i.checked_sub(first)?)?)));
        let points = match accent {
            Some((letter, accent)) => plain(usize::from(letter - FIRST_LETTER)).with_accent(accent, image.size[0], usize::from(has_rim)),
            None => match DRAWN.iter().find(|(place, _)| *place == i && has_rim && !is_large) {
                Some((_, rows)) => Points { size: image.size, above: 0, set: drawn(rows).map(|(x, y)| (x + 1, y + 2)).collect() },
                None => plain(i),
            },
        };
        points.painted(bright, rim)
    }).collect()
}

/// How much of each point is letter, 0 to 1.
struct Shares {
    size: [usize; 2],
    values: Vec<f32>,
}

impl Shares {
    fn of(image: &Image, most: f32) -> Shares {
        /// The rim is not wholly dark.
        const DARK: f32 = 0.15;
        let share = |&pixel: &[u8; 4]| ((light(pixel) / most - DARK) / (1.0 - DARK)).max(0.0);
        Shares { size: image.size, values: image.pixels.iter().map(share).collect() }.with_corners()
    }

    /// Nothing is there outside.
    fn at(&self, x: isize, y: isize) -> f32 {
        let [width, height] = self.size.map(|side| side as isize);
        if (0..width).contains(&x) && (0..height).contains(&y) { self.values[(y * width + x) as usize] } else { 0.0 }
    }

    /// The point at a square corner lies dark twice over, once for each side. It gets the light of its sides; one at a round corner has a
    /// neighbour outside and stays.
    fn with_corners(self) -> Shares {
        let [width, height] = self.size.map(|side| side as isize);
        let repaired = |x: isize, y: isize| {
            let here = self.at(x, y);
            let corner = [(-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().find_map(|(right, down)| {
                let outside = [(-right, down), (0, down), (right, down), (right, 0), (right, -down)];
                let is_alone = outside.iter().all(|&(i, j)| self.at(x + i, y + j) < 0.12);
                let sides = [self.at(x - right, y), self.at(x, y - down)];
                let least = sides[0].min(sides[1]);
                let is_square = here > 0.2 && here < least && here > 0.62 * sides[0] * sides[1] && self.at(x - right, y - down) > 0.6;
                (is_alone && is_square).then_some(least)
            });
            corner.unwrap_or(here)
        };
        let values = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| repaired(x, y)).collect();
        Shares { size: self.size, values }
    }

    /// The first and the last row with something in it.
    fn rows(&self) -> Option<(usize, usize)> {
        let lit = || (0..self.values.len()).filter(|&i| self.values[i] >= FAINT).map(|i| i / self.size[0]);
        lit().min().zip(lit().max())
    }

    fn columns(&self) -> Option<(usize, usize)> {
        let lit = || (0..self.values.len()).filter(|&i| self.values[i] >= FAINT).map(|i| i % self.size[0]);
        lit().min().zip(lit().max())
    }

    /// Which points belong to it.
    fn letter(&self, letter: u8) -> HashSet<(usize, usize)> {
        let [width, height] = self.size;
        let Some(((left, right), (top, bottom))) = self.columns().zip(self.rows()) else { return HashSet::new() };
        let is_mirrored = LEFT_AND_RIGHT.contains(&letter);
        let share = |x: usize, y: usize| {
            let at = |x: usize, y: usize| self.values[y * width + x];
            if !(left..=right).contains(&x) || !(top..=bottom).contains(&y) {
                return at(x, y);
            }
            let sideways = is_mirrored.then(|| at(left + right - x, y));
            let upside_down = ABOVE_AND_BELOW.contains(&letter).then(|| at(x, top + bottom - y));
            let shares: Vec<f32> = [Some(at(x, y)), sideways, upside_down].into_iter().flatten().collect();
            shares.iter().sum::<f32>() / shares.len() as f32
        };
        let least = |x: usize| if letter == b'N' && (left + 2..=right.saturating_sub(2)).contains(&x) { LEAST_IN_N } else { LEAST };
        let thin: HashSet<(usize, usize)> = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).filter(|&(x, y)| share(x, y) >= least(x)).collect();
        if NARROW.contains(&letter) {
            return thin;
        }
        // A stroke of one point in a row gets a second one, on the side where there is more of it, if that does not close a gap.
        let mut set = thin.clone();
        for y in 0..height {
            for x in left..=right {
                let is_there = |x: Option<usize>, set: &HashSet<(usize, usize)>| x.is_some_and(|x| set.contains(&(x, y)));
                // One in the middle of a letter that is the same on both sides stays alone.
                let is_middle = is_mirrored && 2 * x == left + right;
                if is_middle || !thin.contains(&(x, y)) || is_there(x.checked_sub(1), &thin) || is_there(Some(x + 1), &thin) {
                    continue;
                }
                let beside = [(x.checked_sub(1), x.checked_sub(2)), (Some(x + 1), Some(x + 2))];
                let free = beside.into_iter().filter(|&(_, next)| !is_there(next, &thin) && !is_there(next, &set)).filter_map(|(beside, _)| beside);
                let weight = |&beside: &usize| {
                    // A point that hangs on to the strokes above and below is better.
                    let holds = [y.checked_sub(1), Some(y + 1)].into_iter().flatten().filter(|&y| thin.contains(&(beside, y))).count();
                    let inwards = is_mirrored && (beside > x) == (2 * x < left + right);
                    share(beside, y) + 0.3 * holds as f32 + if inwards { 0.01 } else { 0.0 }
                };
                let best = free.filter(|beside| (left..=right).contains(beside)).max_by(|one, other| weight(one).total_cmp(&weight(other)));
                set.extend(best.map(|beside| (beside, y)));
            }
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A digit is a light from 0 to 9, a point nothing.
    fn image(rows: &[&str]) -> Image {
        let pixel = |sign: u8| {
            let light = if sign == b'.' { 0 } else { (sign - b'0') * 28 };
            [light, light, light, if sign == b'.' { 0 } else { 255 }]
        };
        Image { size: [rows[0].len(), rows.len()], pixels: rows.iter().flat_map(|row| row.bytes()).map(pixel).collect() }
    }

    /// `letter` as a set in which it is the only one that is not empty.
    fn alone(letter: u8, rows: &[&str]) -> Vec<String> {
        let mut set = vec![image(&["."]); usize::from(letter - FIRST_LETTER)];
        set.push(image(rows));
        let made = hard(&set, &set).pop().unwrap().image;
        made.pixels.chunks(made.size[0]).map(|row| row.iter().map(|pixel| if pixel[3] == 0 { '.' } else if pixel[0] > 200 { '#' } else { 'o' }).collect()).collect()
    }

    #[test]
    fn shades_become_letter_or_nothing() {
        assert_eq!(alone(b'L', &["99..", "99..", "9973", "9986"]), ["##..", "##..", "###.", "####"]);
    }

    #[test]
    fn a_square_corner_belongs_to_the_letter() {
        // Both sides have eight parts of nine, so the corner has less than either.
        assert_eq!(alone(b'E', &["....", ".998", ".998", ".885", "...."]), ["....", ".###", ".###", ".###", "...."]);
    }

    #[test]
    fn both_sides_of_a_t_are_the_same() {
        assert_eq!(alone(b'T', &["79995", ".194."]), ["#####", "..#.."]);
    }

    #[test]
    fn a_letter_of_a_battle_has_a_dark_rim() {
        assert_eq!(alone(b'I', &["1111", "1991", "1941", "1111"]), ["oooo", "o##o", "o##o", "oooo"]);
        assert_eq!(alone(b'J', &["11111", "19941", "11111"]), ["oooo.", "o##o.", "oooo."]);
    }

    #[test]
    fn thin_strokes_get_a_second_point() {
        // The slanting stroke goes on to the side where a part of it lies.
        assert_eq!(alone(b'Z', &["9999", "...9", ".59.", "9999"]), ["####", "..##", ".##.", "####"]);
        assert_eq!(alone(b'K', &["9.9", "99.", "9.9"]), ["#.#", "##.", "#.#"], "a gap stays open");
    }

    #[test]
    fn an_n_is_stretched_to_the_others() {
        // Its ends are fainter than the rest, and so are the points beside its slanting stroke.
        assert_eq!(alone(b'N', &["66..66", "996.99", "999699", "996999", "66..66"]), ["##..##", "##..##", "###.##", "##.###", "##..##"]);
    }

    #[test]
    fn a_letter_has_the_same_shape_in_every_colour() {
        let [dim, bright] = [["45", "44"], ["94", "99"]].map(|rows| image(&rows));
        let [made, same] = [&dim, &bright].map(|colour| hard(std::slice::from_ref(colour), std::slice::from_ref(&dim)).pop().unwrap().image.pixels);
        assert!(made.iter().zip(&same).all(|(one, other)| one[3] == other[3]));
        assert_ne!(made, same);
    }

    #[test]
    fn an_accented_letter_is_the_plain_one_with_an_accent_above() {
        let plain = ["99..99", "99..99", "999999"];
        let mut set: Vec<Image> = (0..=101).map(|_| image(&["......"; 3])).collect();
        set[usize::from(b'U' - FIRST_LETTER)] = image(&plain);
        let made = hard(&set, &set).pop().unwrap();
        assert_eq!((made.above, made.image.size), (3, [6, 6]));
        let rows: Vec<String> = made.image.pixels.chunks(6).map(|row| row.iter().map(|pixel| if pixel[3] == 0 { '.' } else { '#' }).collect()).collect();
        assert_eq!(rows, ["##..##", "##..##", "......", "##..##", "##..##", "######"]);
    }
}
