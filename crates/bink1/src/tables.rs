//! The numbers of the format that nobody has published. They come out of the library that every game with such films brings with it.

use crate::{Error, Result};

/// The next bits as the place, and there: how many of them the code really has, and which of the sixteen it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Code {
    pub width: u32,
    pub entries: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tables {
    pub(crate) codes: Vec<Code>,
    /// Ways through a block for runs of one colour: the places in the order they are taken.
    pub(crate) ways: Vec<[u8; 64]>,
    /// Where each frequency of a block belongs, the lowest ones first.
    pub(crate) order: [u8; 64],
    /// What frequencies are multiplied with, for whole blocks and for changes: sixteen degrees of each.
    pub(crate) whole: Vec<[i32; 64]>,
    pub(crate) changes: Vec<[i32; 64]>,
}

/// Kinds of codes, ways and degrees: a number of four bits chooses among them.
const KINDS: usize = 16;

impl Tables {
    /// Finds them in the bytes of the library by what they begin with, and makes sure that they are what they have to be.
    pub fn find(library: &[u8]) -> Result<Tables> {
        const WIDTHS: [u8; KINDS] = [4, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 7, 7, 7];
        let find = |beginning: &[u8], length: usize| {
            let mut places = library.windows(beginning.len()).enumerate().filter(|(_, part)| *part == beginning).map(|(at, _)| at);
            match (places.next(), places.next()) {
                (Some(at), None) => library.get(at..at + length).ok_or(Error("the film library ends within its numbers")),
                (None, _) => Err(Error("the film library is another one: its numbers are not found")),
                _ => Err(Error("the film library is another one: its numbers are there more than once")),
            }
        };
        let degrees = |second: i32, third: i32| {
            let beginning = [0x1_0000, second, third].map(i32::to_le_bytes).concat();
            let bytes = find(&beginning, KINDS * 64 * 4)?;
            let numbers: Vec<i32> = bytes.as_chunks().0.iter().map(|four| i32::from_le_bytes(*four)).collect();
            Ok(rows(&numbers))
        };
        // The first code is four bits as they are, the second begins with one bit for the first of the sixteen.
        let mut beginning: Vec<u8> = (0x40..0x50).collect();
        beginning.push(0x10);
        let mut rest = find(&beginning, WIDTHS.iter().map(|&width| 1 << width).sum())?;
        let codes = WIDTHS.iter().map(|&width| {
            let (entries, behind) = rest.split_at(1 << width);
            rest = behind;
            Code { width: width.into(), entries: entries.to_vec() }
        });
        let tables = Tables {
            codes: codes.collect(),
            ways: rows(find(&[0, 8, 16, 24, 32, 40, 48, 56, 57, 49, 41, 33], KINDS * 64)?),
            order: rows(find(&[0, 1, 8, 9, 2, 3, 10, 11, 4, 5], 64)?)[0],
            whole: degrees(90_901, 85_627)?,
            changes: degrees(96_582, 90_979)?,
        };
        if tables.make_sense() { Ok(tables) } else { Err(Error("the numbers of the film library make no sense")) }
    }

    fn make_sense(&self) -> bool {
        let is_whole = |places: &[u8; 64]| {
            let mut sorted = *places;
            sorted.sort_unstable();
            sorted.iter().enumerate().all(|(i, &place)| i == usize::from(place))
        };
        self.codes.iter().all(Code::makes_sense) && self.ways.iter().all(is_whole) && is_whole(&self.order)
            && self.whole.iter().chain(&self.changes).flatten().all(|&factor| factor > 0)
    }

    /// Simple ones for tests: every code is four bits as they are, every way goes line by line, frequencies stay what they are.
    #[cfg(test)]
    pub(crate) fn plain() -> Tables {
        let line_by_line = std::array::from_fn(|i| i as u8);
        Tables {
            codes: vec![Code { width: 4, entries: (0x40..0x50).collect() }; KINDS],
            ways: vec![line_by_line; KINDS],
            order: line_by_line,
            whole: vec![[1 << 11; 64]; KINDS],
            changes: vec![[1 << 11; 64]; KINDS],
        }
    }
}

fn rows<T: Copy>(numbers: &[T]) -> Vec<[T; 64]> {
    numbers.as_chunks().0.to_vec()
}

impl Code {
    /// The bits that stand ahead: how many belong to the code, and which of the sixteen it means.
    pub fn look_up(&self, ahead: u32) -> (u32, usize) {
        let entry = self.entries[ahead as usize];
        (u32::from(entry >> 4), usize::from(entry & 15))
    }

    /// Each of the sixteen has exactly one code, and no bits are without a meaning.
    fn makes_sense(&self) -> bool {
        let mut known = [None; 16];
        let fits = (0..1u32 << self.width).all(|ahead| {
            let (length, which) = self.look_up(ahead);
            let code = Some((length, ahead & ((1 << length) - 1)));
            (1..=self.width).contains(&length) && *known[which].get_or_insert(code) == code
        });
        fits && known.iter().all(Option::is_some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_that_can_not_be_are_refused() {
        assert!(Tables::plain().make_sense());
        let mut tables = Tables::plain();
        tables.order[5] = 4;
        assert!(!tables.make_sense());
        let mut tables = Tables::plain();
        tables.codes[3].entries[2] = 0x41;
        assert!(!tables.make_sense());
        assert!(Tables::find(&[0; 1000]).is_err());
    }
}
