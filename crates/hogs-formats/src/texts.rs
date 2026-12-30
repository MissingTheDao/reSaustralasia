//! The texts of the game: `.OFS` says where each begins in `.BIN`. A letter is stored 31 too low.

use crate::{Error, Reader, Result};

/// Letters as the game's fonts count them: ASCII up to `Z`, behind that the letters of the language. A `/` begins an order
/// to the drawing of texts (a picture of a button, a colour).
pub fn read_texts(places: &[u8], letters: &[u8]) -> Result<Vec<Vec<u8>>> {
    let mut p = Reader::new(places);
    let mut texts = Vec::new();
    let mut due = 0;
    while p.left() > 0 {
        let start = p.at();
        let place = p.u16()? as usize;
        if place != due {
            return Err(Error::new(start, format!("text {} at {place}, the one before ends at {due}", texts.len())));
        }
        let rest = &letters[place..];
        let length = rest.iter().position(|&b| b == 0).ok_or_else(|| Error::new(start, format!("text {} has no end", texts.len())))?;
        texts.push(rest[..length].iter().map(|&b| b.checked_add(31).ok_or(Error::new(place, "unknown letter"))).collect::<Result<_>>()?);
        due = place + length + 1;
    }
    if texts.is_empty() || due != letters.len() {
        return Err(Error::new(due, "texts and places do not fit together"));
    }
    Ok(texts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_texts() {
        assert_eq!(read_texts(&[0, 0, 3, 0], &[34, 35, 0, 36, 0]).unwrap(), [b"AB".to_vec(), b"C".to_vec()]);
        assert!(read_texts(&[], &[]).is_err());
        assert!(read_texts(&[0, 0], &[34, 35]).is_err(), "no end");
        assert!(read_texts(&[0, 0], &[34, 0, 35, 0]).is_err(), "text nobody names");
        assert!(read_texts(&[0, 0, 1, 0], &[34, 0, 35, 0]).is_err(), "wrong place");
    }
}
