//! Texts of the menus. They have fonts of their own, whose letters stand among the pictures of a page, and little pictures between the
//! words.

use hogs_formats::font::{read_font, Letter};
use hogs_formats::Files;

use crate::hud::art::{Source, FIRST_LETTER};
use crate::hud::list::Mirror;
use crate::hud::text::NEW_LINE;

use super::Brush;

/// The menus place their texts on a screen of 1024 x 820.
pub fn on_screen([x, y]: [i32; 2]) -> [i32; 2] {
    [x * 640 / 1024, y * 480 / 820]
}

const TABLES: [&str; 2] = ["fetext/chars2.tab", "fetext/chars3.tab"];
/// The small letters as they are, and brighter ones for the chosen line; then the large ones; then small ones that are dark.
const PICTURES: [&str; 4] = ["fetext/chars2.bmp", "fetext/chars2l.bmp", "fetext/chars3.bmp", "fetext/chars2d.bmp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Small,
    Bright,
    Large,
    Dark,
}

/// A piece of a line.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Letters(Vec<u8>),
    /// A picture of the page, by its number on the sheet.
    Picture(u16),
    /// What follows stands two pixels lower.
    Lower,
}

pub struct MenuFonts {
    letters: [Vec<Letter>; 2],
    /// Where the letters begin on the sheet.
    first: u16,
}

/// Room between two letters, for a gap between words, and between two lines.
const APART: i32 = 3;
const GAP: i32 = 8;
const BETWEEN_LINES: i32 = 1;
/// Pictures are counted a little narrower than they are when a line is centred.
const COUNTED: i32 = 22;
/// A slash is counted as wide as this letter: a fault of the original.
const SLASH_COUNTS_AS: u8 = b'N';

impl MenuFonts {
    pub const SOURCES: [Source<'static>; 4] = [
        Source::Letters(TABLES[0], PICTURES[0]),
        Source::Letters(TABLES[0], PICTURES[1]),
        Source::Letters(TABLES[1], PICTURES[2]),
        Source::Letters(TABLES[0], PICTURES[3]),
    ];

    /// `first`: the number of the page's picture with which [`MenuFonts::SOURCES`] begin.
    pub fn load(files: &dyn Files, first: u16) -> Result<MenuFonts, String> {
        let table = |name: &str| read_font(&files.read(name)?).map_err(|e| format!("{name}: {e}"));
        Ok(MenuFonts { letters: [table(TABLES[0])?, table(TABLES[1])?], first })
    }

    fn table(&self, font: Font) -> &[Letter] {
        &self.letters[usize::from(font == Font::Large)]
    }

    fn picture(&self, font: Font, number: usize) -> u16 {
        let small = self.letters[0].len();
        let before = match font {
            Font::Small => 0,
            Font::Bright => small,
            Font::Large => 2 * small,
            Font::Dark => 2 * small + self.letters[1].len(),
        };
        self.first + (before + number) as u16
    }

    /// How far the next line is below a line.
    pub fn line(&self, font: Font) -> i32 {
        self.table(font).first().map_or(0, |letter| i32::from(letter.height)) + BETWEEN_LINES
    }

    fn letter_width(&self, font: Font, letter: u8) -> i32 {
        if letter == b' ' {
            return GAP;
        }
        let width = letter.checked_sub(FIRST_LETTER).and_then(|number| self.table(font).get(usize::from(number))).map(|letter| i32::from(letter.width));
        width.map_or(0, |width| width + APART)
    }

    /// Width and height of a letter's picture.
    pub fn letter_size(&self, font: Font, letter: u8) -> [i32; 2] {
        let letter = letter.checked_sub(FIRST_LETTER).and_then(|number| self.table(font).get(usize::from(number)));
        letter.map_or([0; 2], |letter| [letter.width.into(), letter.height.into()])
    }

    /// Of the widest line.
    pub fn width(&self, font: Font, pieces: &[Piece]) -> i32 {
        let counted = |letter: u8| self.letter_width(font, if letter == b'/' { SLASH_COUNTS_AS } else { letter });
        let (mut widest, mut width) = (0, 0);
        for piece in pieces {
            match piece {
                Piece::Letters(letters) => {
                    for &letter in letters {
                        (widest, width) = if letter == NEW_LINE { (widest.max(width), 0) } else { (widest, width + counted(letter)) };
                    }
                }
                Piece::Picture(_) => width += COUNTED + APART,
                Piece::Lower => {}
            }
        }
        widest.max(width) - APART
    }

    fn centred(&self, font: Font, pieces: &[Piece], [left, room]: [i32; 2]) -> i32 {
        left + (room - self.width(font, pieces)) / 2
    }

    /// Writes a line in the middle of a stretch that begins at `left` and is `room` wide.
    pub(crate) fn write(&self, brush: &mut Brush, font: Font, pieces: &[Piece], [left, y]: [i32; 2], room: i32) {
        self.write_pressed(brush, font, pieces, [left, y], room, |height| [height, 0]);
    }

    /// In the middle of a stretch, on a plate that turns over: `pressed` gives for the height of the letters how many of their upper rows are
    /// left, and how much lower they begin.
    pub(crate) fn write_pressed(&self, brush: &mut Brush, font: Font, pieces: &[Piece], [left, y]: [i32; 2], room: i32, pressed: impl Fn(i32) -> [i32; 2]) {
        self.write_so(brush, font, pieces, [self.centred(font, pieces, [left, room]), y], Some([left, room]), pressed);
    }

    /// Writes from a place to the right, and gives back where the next letter would stand.
    pub(crate) fn write_from(&self, brush: &mut Brush, font: Font, pieces: &[Piece], at: [i32; 2]) -> i32 {
        self.write_so(brush, font, pieces, at, None, |height| [height, 0])
    }

    /// `middle`: the stretch in whose middle a new line stands. Without one it begins below the first.
    fn write_so(&self, brush: &mut Brush, font: Font, pieces: &[Piece], [first, mut y]: [i32; 2], middle: Option<[i32; 2]>, pressed: impl Fn(i32) -> [i32; 2]) -> i32 {
        /// The original counts a letter of its sign for a new line as a part of that line, so it stands a little too far to the left.
        const COUNTED_IN: u8 = b'N';
        let mut x = first;
        const PICTURES_HIGHER: i32 = 2;
        const LOWER: i32 = 2;
        for piece in pieces {
            match piece {
                Piece::Lower => y += LOWER,
                Piece::Picture(picture) => {
                    brush.put(*picture, [x as f32, (y - PICTURES_HIGHER) as f32]);
                    x += brush.size(*picture)[0] as i32 + APART;
                }
                Piece::Letters(letters) => {
                    for (i, &letter) in letters.iter().enumerate() {
                        if letter == NEW_LINE {
                            let line = [&[COUNTED_IN], &letters[i + 1..]].concat();
                            x = middle.map_or(first, |middle| self.centred(font, &[Piece::Letters(line)], middle));
                            y += self.line(font);
                            continue;
                        }
                        if let Some(number) = letter.checked_sub(FIRST_LETTER).filter(|&number| usize::from(number) < self.table(font).len()) {
                            let picture = self.picture(font, number.into());
                            let [width, height] = brush.size(picture);
                            let [height, lower] = pressed(height as i32);
                            brush.part(picture, [0.0, 0.0, width, height as f32], [x as f32, (y + lower) as f32, width, height as f32], Mirror::NONE);
                        }
                        x += self.letter_width(font, letter);
                    }
                }
            }
        }
        x
    }

    #[cfg(test)]
    pub fn for_tests(first: u16) -> MenuFonts {
        let letters = |height| vec![Letter { column: 0, row: 0, width: 7, height }; 100];
        MenuFonts { letters: [letters(16), letters(30)], first }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::art::{Art, Picture};
    use crate::pages::Order;

    #[test]
    fn a_line_with_a_picture_is_centred() {
        let fonts = MenuFonts::for_tests(1);
        let pieces = [Piece::Picture(0), Piece::Letters(b" 12".to_vec())];
        assert_eq!(fonts.width(Font::Small, &pieces), 25 + 8 + 20 - 3);
        let sizes: Vec<_> = (0..301).map(|i| (Picture::Page(i), 24, 16)).collect();
        let art = Art::for_tests(&sizes);
        let mut brush = Brush::new(&art, (640, 480), Order::Up);
        fonts.write(&mut brush, Font::Bright, &pieces, [100, 50], 150);
        let at: Vec<[f32; 2]> = brush.finish().iter().map(|quad| quad.corners[0].at).collect();
        assert_eq!(at, [[150.0, 48.0], [185.0, 50.0], [195.0, 50.0]]);
        assert_eq!((fonts.line(Font::Small), fonts.line(Font::Large)), (17, 31));
    }

    #[test]
    fn a_new_line_is_centred_by_itself() {
        let fonts = MenuFonts::for_tests(0);
        let texts = crate::hud::text::Texts { menus: vec![b"ABCD/NE//F".to_vec()], ..Default::default() };
        let words = [Piece::Letters(texts.of_page(0))];
        assert_eq!(words, [Piece::Letters(b"ABCD\nE/F".to_vec())]);
        assert_eq!(fonts.width(Font::Small, &words), 37, "the longer one");
        let art = Art::for_tests(&(0..400).map(|i| (Picture::Page(i), 7, 16)).collect::<Vec<_>>());
        let places = |middle: bool| {
            let mut brush = Brush::new(&art, (640, 480), Order::Up);
            if middle { fonts.write(&mut brush, Font::Small, &words, [100, 50], 137) } else { fonts.write_from(&mut brush, Font::Small, &words, [100, 50]); }
            let quads = brush.finish();
            assert_eq!(quads.len(), 7);
            [0, 4].map(|i| quads[i].corners[0].at)
        };
        // Below, a letter N is counted in: four letters, so both begin at the same place.
        assert_eq!(places(true), [[150.0, 50.0], [150.0, 67.0]]);
        assert_eq!(places(false), [[100.0, 50.0], [100.0, 67.0]]);
    }

    #[test]
    fn a_slash_is_counted_as_another_letter() {
        let mut fonts = MenuFonts::for_tests(0);
        fonts.letters[0][usize::from(b'/' - FIRST_LETTER)].width = 4;
        assert_eq!(fonts.width(Font::Small, &[Piece::Letters(b"A/A".to_vec())]), 27);
        let art = Art::for_tests(&(0..400).map(|i| (Picture::Page(i), 7, 16)).collect::<Vec<_>>());
        let mut brush = Brush::new(&art, (640, 480), Order::Up);
        assert_eq!(fonts.write_from(&mut brush, Font::Dark, &[Piece::Letters(b"A/A".to_vec())], [10, 0]), 37);
        assert_eq!(fonts.picture(Font::Dark, 0), 300);
    }

    #[test]
    fn from_the_screen_of_the_menus() {
        assert_eq!(on_screen([344, 572]), [215, 334]);
        assert_eq!(on_screen([526, 168 + 125]), [328, 171]);
    }
}
