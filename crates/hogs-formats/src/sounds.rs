//! Lists of sounds (`.SRL`), as text: how many, two zeros, the folder, then a number and a file for each.

use crate::{Error, Result};

/// The files in the order of their numbers, as paths with `/`.
pub fn read_sound_list(bytes: &[u8]) -> Result<Vec<String>> {
    let text = std::str::from_utf8(bytes).map_err(|e| Error::new(e.valid_up_to(), "not text"))?;
    let mut words = text.split_whitespace();
    let mut next = |what: &str| words.next().ok_or_else(|| Error::new(bytes.len(), format!("ends before {what}")));
    let count: usize = number(next("the count")?)?;
    for _ in 0..2 {
        if number(next("the second and third number")?)? != 0 {
            return Err(Error::new(0, "second and third number are not 0"));
        }
    }
    next("the folder")?;
    let mut files = Vec::new();
    for i in 0..count {
        let written = number(next("a number")?)?;
        if written != i {
            return Err(Error::new(0, format!("sound {written} where {i} was due")));
        }
        files.push(next("a file")?.replace('\\', "/"));
    }
    match words.next() {
        None if count > 0 => Ok(files),
        None => Err(Error::new(0, "no sounds")),
        Some(word) => Err(Error::new(0, format!("{word:?} behind the last sound"))),
    }
}

fn number(word: &str) -> Result<usize> {
    word.parse().map_err(|_| Error::new(0, format!("{word:?} is not a number")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_list() {
        assert_eq!(read_sound_list(b"002\r\n000\r\n000\r\nA\\B\r\n0\r\nA\\x.wav\r\n1\r\nA\\y.wav\r\n").unwrap(), ["A/x.wav", "A/y.wav"]);
        for bad in ["", "0 0 0 A", "1 0 0 A 1 x", "2 0 0 A 0 x", "1 0 0 A 0 x y", "1 0 2 A 0 x"] {
            assert!(read_sound_list(bad.as_bytes()).is_err(), "{bad}");
        }
    }
}
