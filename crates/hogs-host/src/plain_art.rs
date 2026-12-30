//! Boards, screws and letters that belong to the program itself: before the game's files are there nothing of the game can be shown.
//! Everything is drawn into a picture of points, on a screen of 1440 x 1080 that is as large as the window allows.

use crate::pictures::Picture;

pub type Colour = [u8; 3];

/// The colours of the menus' boards, or close to them.
pub const GREEN: Colour = [128, 122, 18];
pub const BRASS: Colour = [140, 90, 4];
pub const BLUE: Colour = [48, 66, 96];
pub const DARK: Colour = [10, 10, 10];
pub const BEHIND: Colour = [24, 17, 12];
pub const WHITE: Colour = [255; 3];
pub const GREY: Colour = [170; 3];
const LINE: Colour = [20, 10, 0];

pub const SCREEN: [f32; 2] = [1440.0, 1080.0];

pub struct Easel {
    size: (usize, usize),
    pixels: Vec<Colour>,
    scale: f32,
    left: f32,
    top: f32,
}

/// Left, top, width and height.
pub type Place = [f32; 4];

impl Easel {
    pub fn new(window: (u32, u32)) -> Easel {
        let size = (window.0.max(1) as usize, window.1.max(1) as usize);
        let scale = (size.0 as f32 / SCREEN[0]).min(size.1 as f32 / SCREEN[1]);
        let [left, top] = [size.0 as f32 - SCREEN[0] * scale, size.1 as f32 - SCREEN[1] * scale].map(|room| room / 2.0);
        Easel { size, pixels: vec![BEHIND; size.0 * size.1], scale, left, top }
    }

    /// Where a pixel of such a window is on the screen.
    pub fn on_screen(window: (u32, u32), at: [f32; 2]) -> [f32; 2] {
        let size = [window.0.max(1) as f32, window.1.max(1) as f32];
        let scale = (size[0] / SCREEN[0]).min(size[1] / SCREEN[1]);
        [0, 1].map(|i| (at[i] - (size[i] - SCREEN[i] * scale) / 2.0) / scale)
    }

    pub fn finish(self) -> Picture {
        Picture { size: self.size, pixels: self.pixels }
    }

    /// Every point of a place for which `inside` says how much of it is covered, of 1. It is asked for the middle of the point.
    fn paint(&mut self, [x, y, width, height]: Place, colour: Colour, inside: impl Fn(f32, f32) -> f32) {
        let on = |v: f32, shift: f32, most: usize| ((v * self.scale + shift).clamp(0.0, most as f32)) as usize;
        let (left, right) = (on(x, self.left, self.size.0), on(x + width + 1.0, self.left, self.size.0));
        let (top, bottom) = (on(y, self.top, self.size.1), on(y + height + 1.0, self.top, self.size.1));
        for row in top..bottom {
            for column in left..right {
                let at = [(column as f32 + 0.5 - self.left) / self.scale, (row as f32 + 0.5 - self.top) / self.scale];
                let part = inside(at[0], at[1]).clamp(0.0, 1.0);
                let below = &mut self.pixels[row * self.size.0 + column];
                *below = std::array::from_fn(|i| (f32::from(below[i]) + (f32::from(colour[i]) - f32::from(below[i])) * part).round() as u8);
            }
        }
    }

    /// With round corners.
    fn plate(&mut self, place: Place, round: f32, colour: Colour) {
        let ([x, y, width, height], scale) = (place, self.scale);
        self.paint(place, colour, |px, py| {
            let beyond = |v: f32, from: f32, length: f32| ((from + round - v).max(v - (from + length - round))).max(0.0);
            let far = beyond(px, x, width).hypot(beyond(py, y, height));
            let is_in = px >= x && px <= x + width && py >= y && py <= y + height;
            if is_in { (round - far) * scale + 0.5 } else { 0.0 }
        });
    }

    /// The same with a dark line around it, as everything in the menus has.
    pub fn board(&mut self, place: Place, round: f32, colour: Colour) {
        const WIDE: f32 = 5.0;
        let [x, y, width, height] = place;
        self.plate(place, round, LINE);
        self.plate([x + WIDE, y + WIDE, width - 2.0 * WIDE, height - 2.0 * WIDE], (round - WIDE).max(1.0), colour);
    }

    pub fn disc(&mut self, [x, y]: [f32; 2], radius: f32, colour: Colour) {
        const WIDE: f32 = 4.0;
        let place = |radius: f32| [x - radius, y - radius, 2.0 * radius, 2.0 * radius];
        self.plate(place(radius), radius, LINE);
        self.plate(place(radius - WIDE), radius - WIDE, colour);
    }

    pub fn screw(&mut self, at: [f32; 2]) {
        self.disc(at, 11.0, [110, 70, 8]);
        let ([x, y], scale) = (at, self.scale);
        // The slot goes from the upper left to the lower right.
        self.paint([x - 7.0, y - 7.0, 14.0, 14.0], LINE, |px, py| (2.0 - ((px - x) - (py - y) * 1.4).abs() / 1.7) * scale);
    }

    /// Letters stand on places of 5 x 7 squares. `middle`: the middle of the line and its upper edge, `square`: how large one of them is.
    pub fn write(&mut self, words: &str, [middle, top]: [f32; 2], square: f32, colour: Colour) {
        let mut x = middle - width(words, square) / 2.0;
        for letter in capitals(words) {
            let rows = glyph(letter);
            for (row, bits) in rows.into_iter().enumerate() {
                for column in (0..5).filter(|column| bits >> (4 - column) & 1 != 0) {
                    let place = [x + column as f32 * square, top + row as f32 * square * TALL, square, square * TALL];
                    let [left, upper, wide, high] = place;
                    self.paint(place, colour, |px, py| f32::from(u8::from(px >= left && px < left + wide && py >= upper && py < upper + high)));
                }
            }
            x += ADVANCE * square;
        }
    }
}

/// The letters of the menus are narrow and tall, too.
const TALL: f32 = 1.5;
const ADVANCE: f32 = 6.0;

/// How high a line of such letters is.
pub fn height(square: f32) -> f32 {
    7.0 * square * TALL
}

pub fn width(words: &str, square: f32) -> f32 {
    (capitals(words).count() as f32 * ADVANCE - 1.0) * square
}

/// Words from outside, such as the name of a folder: a letter that is not known here becomes a line at the foot, and of too long ones the end is kept, by
/// which folders differ.
pub fn tidy(words: &str, square: f32, room: f32) -> String {
    const LEFT_OUT: &str = "...";
    let known: String = words.chars().map(|letter| if letter == ' ' || capitals(&letter.to_string()).all(|capital| glyph(capital) != [0; 7]) { letter } else { '_' }).collect();
    let fits = |words: &String| width(words, square) <= room;
    if fits(&known) {
        return known;
    }
    let ends = known.char_indices().map(|(at, _)| format!("{LEFT_OUT}{}", &known[at..]));
    ends.skip(1).find(fits).unwrap_or_default()
}

fn capitals(words: &str) -> impl Iterator<Item = char> + '_ {
    words.chars().map(|letter| letter.to_uppercase().next().unwrap_or(letter))
}

/// Seven rows from the top, the leftmost square in the highest of five bits. What is not known is a gap.
fn glyph(letter: char) -> [u8; 7] {
    match letter {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'Ä' => [10, 0, 14, 17, 31, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 14],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'Ö' => [10, 0, 14, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'Ü' => [10, 0, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 27, 17],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 6, 8, 16, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        ',' => [0, 0, 0, 0, 12, 4, 8],
        ':' => [0, 12, 12, 0, 12, 12, 0],
        '?' => [14, 17, 1, 6, 4, 0, 4],
        '!' => [4, 4, 4, 4, 4, 0, 4],
        '-' => [0, 0, 0, 14, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 31],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        '(' => [2, 4, 8, 8, 8, 4, 2],
        ')' => [8, 4, 2, 2, 2, 4, 8],
        '\'' => [4, 4, 8, 0, 0, 0, 0],
        '&' => [12, 18, 20, 8, 21, 18, 13],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        'À' => [8, 4, 14, 17, 31, 17, 17],
        'Á' => [2, 4, 14, 17, 31, 17, 17],
        'Ç' => [14, 17, 16, 16, 17, 14, 4],
        'È' => [8, 4, 31, 16, 30, 16, 31],
        'É' => [2, 4, 31, 16, 30, 16, 31],
        'Ê' => [4, 10, 31, 16, 30, 16, 31],
        'Í' => [2, 4, 14, 4, 4, 4, 14],
        'Ñ' => [13, 18, 17, 25, 21, 19, 17],
        'Ó' => [2, 4, 14, 17, 17, 17, 14],
        'Ô' => [4, 10, 14, 17, 17, 17, 14],
        'Ù' => [8, 4, 17, 17, 17, 17, 14],
        'Ú' => [2, 4, 17, 17, 17, 17, 14],
        '¿' => [4, 0, 4, 12, 16, 17, 14],
        '¡' => [4, 0, 4, 4, 4, 4, 4],
        _ => [0; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_folders_are_made_to_fit() {
        assert_eq!(tidy("GOG/Hogs of War (de)", 3.7, 1000.0), "GOG/Hogs of War (de)");
        assert_eq!(tidy("Spiele/Große Säue/猪", 3.7, 1000.0), "Spiele/Große Säue/_");
        let short = tidy(&format!("{}/Hogs of War 2", "x".repeat(200)), 3.7, 500.0);
        assert!(short.starts_with("...x") && short.ends_with("/Hogs of War 2") && width(&short, 3.7) <= 500.0, "{short}");
        assert_eq!(tidy("abc", 3.7, 1.0), "");
    }

    #[test]
    fn letters_lie_in_the_middle_and_in_any_window() {
        for window in [(1440, 1080), (720, 540), (1920, 1080), (400, 900), (1, 1)] {
            let mut easel = Easel::new(window);
            easel.board([170.0, 290.0, 1100.0, 640.0], 30.0, GREEN);
            easel.screw([190.0, 310.0]);
            easel.write("Öl!", [720.0, 500.0], 8.0, WHITE);
            let picture = easel.finish();
            assert_eq!(picture.pixels.len(), (window.0 * window.1) as usize);
            if window.0 == 1440 {
                let bright: Vec<usize> = (0..1440).filter(|x| (400..700).any(|y| picture.pixels[y * 1440 + x] == WHITE)).collect();
                assert_eq!(bright.first().unwrap() + bright.last().unwrap(), 1439 - 16, "the point of the ! stands in the middle of its place");
            }
        }
        assert!(('A'..='Z').chain('0'..='9').chain("ÄÖÜ.,:?!-_/()'&+ÀÁÇÈÉÊÍÑÓÔÙÚ¿¡".chars()).all(|letter| glyph(letter) != [0; 7]));
    }
}
