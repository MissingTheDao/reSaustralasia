//! Tables of the fonts (`.TAB`): for each letter its place in the picture of the font.

use crate::{Error, Reader, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Letter {
    pub column: i16,
    pub row: i16,
    pub width: i16,
    pub height: i16,
}

/// The first two entries are empty in every file, the game writes the size of its largest letters there.
/// Entry 2 is the letter `!`. Places count from a corner that differs from font to font.
pub fn read_font(bytes: &[u8]) -> Result<Vec<Letter>> {
    let mut r = Reader::new(bytes);
    r.zeros(16)?;
    let mut letters = Vec::new();
    while r.left() > 0 {
        let start = r.at();
        let letter = Letter { column: r.i16()?, row: r.i16()?, width: r.i16()?, height: r.i16()? };
        if letter.column < 0 || letter.row < 0 || letter.width < 0 || !(0..=64).contains(&letter.height) {
            return Err(Error::new(start, format!("unknown {letter:?}")));
        }
        letters.push(letter);
    }
    if letters.is_empty() { Err(r.error("no letters")) } else { Ok(letters) }
}
