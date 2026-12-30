//! Texts of the game: how letters are counted, how words are put into a text, and how it is written on the screen.

use hogs_formats::texts::read_texts;
use hogs_formats::Files;

use super::art::{softened, Art, Face, Picture, FIRST_LETTER};
use super::list::{Colour, Layer, Mirror, Painter, Quad};

/// Letters as the fonts count them: ASCII up to `]`, and the letters of the languages from [`SPECIAL`] on.
pub type Letters = Vec<u8>;

/// The four pictures of a beating heart, one after the other.
pub const HEARTS: std::ops::Range<u8> = 0x5e..0x62;
/// A gap is as wide as this.
const GAP: f32 = 8.0;

const SPECIAL: u8 = 0x6b;
const SPECIAL_LETTERS: &str = "¡©®¿ÀÁÂÃÄÇÈÉÊËÌÍÎÏÑÒÓÔÕÖÙÚÛÜß";

/// Words that do not come from the game's files, in the fonts' letters. All of them are capitals. What the fonts do not have
/// becomes a gap.
pub fn letters(words: &str) -> Letters {
    let code = |letter: char| match letter {
        '!'..=']' => letter as u8,
        _ => SPECIAL_LETTERS.chars().zip(SPECIAL..).find(|&(special, _)| special == letter).map_or(b' ', |(_, code)| code),
    };
    // One that is capital already must not be split into two, as the sharp s would be.
    words.chars().map(|letter| if letter == 'ß' { letter } else { letter.to_uppercase().next().unwrap_or(letter) }).map(code).collect()
}

/// Among the letters of a page of the menus.
pub const NEW_LINE: u8 = b'\n';

/// The texts of the battle, and those of the menus, which hold the names of the pigs.
#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub battle: Vec<Letters>,
    pub menus: Vec<Letters>,
    /// Names that the player or the campaign has given, by numbers which no text has.
    pub others: Vec<(i32, Letters)>,
}

impl Texts {
    pub fn load(files: &dyn Files) -> Result<Texts, String> {
        let read = |name: &str| {
            let [places, letters] = ["ofs", "bin"].map(|ending| files.read(&format!("language/text/{name}.{ending}")));
            read_texts(&places?, &letters?).map_err(|e| format!("{name}: {e}"))
        };
        Ok(Texts { battle: read("gtext")?, menus: read("fetext")?, others: Vec::new() })
    }

    /// A text of the battle, empty for one that is not there.
    pub fn get(&self, number: i32) -> &[u8] {
        get(&self.battle, number)
    }

    pub fn of_menus(&self, number: i32) -> &[u8] {
        let other = self.others.iter().find(|(its, _)| *its == number);
        other.map_or_else(|| get(&self.menus, number), |(_, letters)| letters)
    }

    /// A text of the menus as it is written on a page. A stroke stands twice in the file; one with an N behind it begins a new line.
    pub fn of_page(&self, number: i32) -> Letters {
        let mut out = Letters::new();
        let mut letters = self.of_menus(number).iter().copied().peekable();
        while let Some(letter) = letters.next() {
            let sign = letters.next_if(|&next| letter == b'/' && matches!(next, b'/' | b'N'));
            out.push(if sign == Some(b'N') { NEW_LINE } else { letter });
        }
        out
    }

    /// Puts words and numbers in order into the marks of a text.
    pub fn filled(&self, number: i32, words: &[Word]) -> Letters {
        fill(self.get(number), words)
    }
}

fn get(texts: &[Letters], number: i32) -> &[u8] {
    usize::try_from(number).ok().and_then(|number| texts.get(number)).map(Vec::as_slice).unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word<'a> {
    Number(i32),
    Letters(&'a [u8]),
}

/// `>S` stands for words, `>N` for a number, `>2N` for one with at least two digits.
fn fill(text: &[u8], words: &[Word]) -> Letters {
    let mut words = words.iter();
    let mut out = Vec::new();
    let mut rest = text;
    while let Some((&letter, behind)) = rest.split_first() {
        let digits = usize::from(behind.first().is_some_and(u8::is_ascii_digit));
        let is_mark = letter == b'>' && matches!(behind.get(digits), Some(b'N' | b'S'));
        if !is_mark {
            out.push(letter);
            rest = behind;
            continue;
        }
        let least = if digits == 1 { usize::from(behind[0] - b'0') } else { 1 };
        match words.next() {
            Some(Word::Number(number)) => out.extend(format!("{number:0least$}").bytes()),
            Some(Word::Letters(letters)) => out.extend_from_slice(letters),
            None => {}
        }
        rest = &behind[digits + 1..];
    }
    out
}

/// Words of one colour after the other in one line.
pub type Phrase = Vec<(Colour, Letters)>;

pub fn width(art: &Art, face: Face, letters: &[u8]) -> f32 {
    letters.iter().map(|&letter| letter_width(art, face, letter)).sum()
}

/// As the original measures a line that is to be centred: it takes a stroke to be as wide as an N.
pub fn phrase_width(art: &Art, face: Face, phrase: &Phrase) -> f32 {
    let measured = |letter: u8| if letter == b'/' { b'N' } else { letter };
    phrase.iter().flat_map(|(_, letters)| letters).map(|&letter| letter_width(art, face, measured(letter))).sum()
}

fn number_of(letter: u8) -> Option<u8> {
    letter.checked_sub(FIRST_LETTER)
}

fn letter_width(art: &Art, face: Face, letter: u8) -> f32 {
    if letter == b' ' {
        return GAP;
    }
    let picture = number_of(letter).and_then(|number| art.letters(face).get(usize::from(number)));
    picture.map_or(0.0, |picture| f32::from(picture.width))
}

/// The letters are stored half as high as they are shown, and none is shown higher than this.
fn shown_height(height: f32) -> f32 {
    const MOST: f32 = 45.0;
    (2.0 * height).min(MOST)
}

/// How far the next line is below a line.
pub fn line_height(art: &Art, face: Face) -> f32 {
    let height = art.letters(face).first().map_or(0.0, |letter| f32::from(letter.height));
    (height + 1.0) * 2.0 + if face == Face::Small { 0.0 } else { 5.0 }
}

/// Writes from a place to the right.
pub fn write(painter: &mut Painter, face: Face, phrase: &Phrase, at: [f32; 2], layer: Layer) {
    let art = painter.art();
    let quads = quads(art, face, phrase, at, layer);
    painter.text(quads);
}

pub fn quads(art: &Art, face: Face, phrase: &Phrase, [mut x, y]: [f32; 2], layer: Layer) -> Vec<Quad> {
    let mut quads = Vec::new();
    for (colour, letters) in phrase {
        for &letter in letters {
            let width = letter_width(art, face, letter);
            if let Some(number) = number_of(letter) {
                quads.extend(letter_quad(art, face, number, [x, y], *colour, layer));
            }
            x += width;
        }
    }
    quads
}

fn letter_quad(art: &Art, face: Face, number: u8, [x, y]: [f32; 2], colour: Colour, layer: Layer) -> Option<Quad> {
    let picture = Picture::Letter(face, number);
    let [width, height] = art.size(picture);
    if width == 0.0 || height == 0.0 {
        return None;
    }
    // The first row of a letter is always empty, and the original leaves it out.
    let shown = shown_height(height);
    let top = 1.0 - (height - 1.0) / (2.0 * shown);
    // The game begins to read a letter half a pixel late and still goes to its end.
    let [left, right] = if art.has_soft_letters { softened([0.0, width], [0.5, 0.0], width) } else { [0.0, width] };
    art.part(picture, [left, top, right, top + height - 1.0], [x, y, width, shown], colour, layer, Mirror::NONE)
}

/// Writes a line whose middle is at `x`.
pub fn write_centred(painter: &mut Painter, face: Face, phrase: &Phrase, [x, y]: [f32; 2], layer: Layer) {
    let width = phrase_width(painter.art(), face, phrase);
    write(painter, face, phrase, [x - (width / 2.0).floor(), y], layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_words_into_a_text() {
        assert_eq!(fill(b"MISSION >2N : >S", &[Word::Number(3), Word::Letters(b"CAMP")]), b"MISSION 03 : CAMP");
        assert_eq!(fill(b">N>", &[Word::Number(-12)]), b"-12>");
        assert_eq!(fill(b"A >X >S", &[]), b"A >X ");
    }

    #[test]
    fn knows_the_letters_of_the_languages() {
        assert_eq!(letters("Ä 7ß"), [0x73, b' ', b'7', 0x87]);
        assert_eq!(letters("ü~"), [0x86, b' ']);
    }

    #[test]
    fn a_line_is_centred() {
        let art = Art::for_tests(&[(Picture::Letter(Face::Small, 0), 8, 12)]);
        let phrase = vec![([255; 4], b"! !".to_vec())];
        assert_eq!(phrase_width(&art, Face::Small, &phrase), 24.0);
        assert_eq!(line_height(&art, Face::Small), 26.0);
        let quads = quads(&art, Face::Small, &phrase, [100.0, 5.0], Layer::Front);
        let left: Vec<f32> = quads.iter().map(|quad| quad.corners[0].at[0]).collect();
        assert_eq!((left, quads[0].corners[2].at[1]), (vec![100.0, 116.0], 29.0));
    }
}
