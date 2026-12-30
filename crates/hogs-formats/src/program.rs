//! The game's own program file. It holds a few long lists that belong to the game's data, such as the names of all models. They are
//! found by what they begin with, never by their place.

use crate::{Error, Reader, Result};

pub struct Program<'a> {
    bytes: &'a [u8],
    base: u32,
    sections: Vec<Section>,
}

struct Section {
    /// Where it lies in memory, counted from the base, and in the file.
    memory: u32,
    file: u32,
    length: u32,
}

impl<'a> Program<'a> {
    /// Reads the table of contents of a Windows program of 32 bits.
    pub fn read(bytes: &'a [u8]) -> Result<Self> {
        const HEADER_AT: usize = 0x3c;
        const FILE_HEADER: usize = 24;
        const SECTION: usize = 40;
        let no_program = |at| Error::new(at, "not a program for Windows");
        let half = |at: usize| Reader::new(bytes.get(at..).unwrap_or_default()).u16();
        let word = |at: usize| Reader::new(bytes.get(at..).unwrap_or_default()).u32();
        let header = word(HEADER_AT)? as usize;
        if bytes.get(..2) != Some(b"MZ") || bytes.get(header..header.saturating_add(4)) != Some(b"PE\0\0") {
            return Err(no_program(0));
        }
        let more = header + FILE_HEADER;
        if half(more)? != 0x10b {
            return Err(no_program(more));
        }
        let first = more + usize::from(half(header + 20)?);
        let sections = (0..usize::from(half(header + 6)?)).map(|i| {
            let at = first + i * SECTION;
            Ok(Section { memory: word(at + 12)?, file: word(at + 20)?, length: word(at + 16)? })
        });
        Ok(Program { bytes, base: word(more + 28)?, sections: sections.collect::<Result<_>>()? })
    }

    /// Where a place of the file lies in memory.
    fn address(&self, at: usize) -> Option<u32> {
        let at = u32::try_from(at).ok()?;
        self.sections.iter().find(|s| at >= s.file && at - s.file < s.length).map(|s| self.base + s.memory + (at - s.file))
    }

    fn text_at(&self, address: u32) -> Option<String> {
        let from_base = address.checked_sub(self.base)?;
        let section = self.sections.iter().find(|s| from_base >= s.memory && from_base - s.memory < s.length)?;
        let rest = self.bytes.get((section.file + (from_base - section.memory)) as usize..)?;
        let text = &rest[..rest.iter().position(|&b| b == 0)?];
        text.iter().all(|b| (b' '..0x7f).contains(b)).then(|| text.iter().map(|&b| char::from(b)).collect())
    }

    /// So many bytes behind the only place with these.
    pub fn bytes_after(&self, pattern: &[u8], count: usize) -> Result<&'a [u8]> {
        let mut places = self.bytes.windows(pattern.len().max(1)).enumerate().filter(|(_, window)| *window == pattern).map(|(at, _)| at + pattern.len());
        match (places.next(), places.next()) {
            (Some(at), None) => self.bytes.get(at..at + count).ok_or_else(|| Error::new(at, "cut off")),
            _ => Err(Error::new(0, "what stands before the numbers is not there, or there twice")),
        }
    }

    /// A list of so many texts that begins with these two.
    pub fn texts(&self, first: &str, second: &str, count: usize) -> Result<Vec<String>> {
        let not_there = || Error::new(0, format!("no list that begins with {first}, {second}"));
        let bytes = [first.as_bytes(), b"\0"].concat();
        let places = self.bytes.windows(bytes.len()).enumerate().filter(|(_, w)| *w == bytes).filter_map(|(at, _)| self.address(at));
        let places: Vec<[u8; 4]> = places.map(u32::to_le_bytes).collect();
        let words = |at: usize| (0..count).map(move |i| at + 4 * i).map(|at| Some(u32::from_le_bytes(self.bytes.get(at..at + 4)?.try_into().ok()?)));
        let is_start = |at: &usize| places.iter().any(|p| self.bytes[*at..].starts_with(p)) && words(*at).nth(1).flatten().and_then(|a| self.text_at(a)).as_deref() == Some(second);
        let start = (0..self.bytes.len()).step_by(4).find(is_start).ok_or_else(not_there)?;
        words(start).map(|address| address.and_then(|a| self.text_at(a))).collect::<Option<_>>().ok_or_else(not_there)
    }
}

/// The names of everything a map or a model can be, by the number the game calls it.
pub struct ThingNames(Vec<String>);

impl ThingNames {
    pub fn read(program: &Program) -> Result<Self> {
        const COUNT: usize = 466;
        Ok(ThingNames(program.texts("START_OF_BUILDINGS", "BIG_GUN", COUNT)?))
    }

    /// 0 for a name that is not among them.
    pub fn number(&self, name: &str) -> i32 {
        self.0.iter().position(|n| n.eq_ignore_ascii_case(name)).map_or(0, |i| i as i32)
    }

    pub fn name(&self, number: i32) -> Option<&str> {
        self.0.get(usize::try_from(number).ok()?).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_list_by_its_beginning() {
        let mut bytes = vec![0; 0x200];
        let mut put = |at: usize, what: &[u8]| bytes[at..at + what.len()].copy_from_slice(what);
        put(0, b"MZ");
        put(0x3c, &[0x40]);
        put(0x40, b"PE\0\0");
        put(0x46, &[1]); // one section
        put(0x54, &[0x20]); // the length of the second header
        put(0x58, &[0x0b, 0x01]);
        put(0x58 + 28, &0x40_0000u32.to_le_bytes());
        let section = 0x78;
        put(section + 12, &0x1000u32.to_le_bytes());
        put(section + 16, &0x100u32.to_le_bytes());
        put(section + 20, &0x100u32.to_le_bytes());
        put(0x100, b"TWO\0ONE\0SIX\0");
        for (i, address) in [0x40_1004u32, 0x40_1008, 0x40_1004, 0x40_1000, 0x40_1008].into_iter().enumerate() {
            put(0x110 + 4 * i, &address.to_le_bytes());
        }
        let program = Program::read(&bytes).unwrap();
        assert_eq!(program.texts("ONE", "TWO", 3).unwrap(), ["ONE", "TWO", "SIX"]);
        assert!(program.texts("ONE", "TWO", 4).is_err(), "the fourth is no text");
        assert!(program.texts("SIX", "TWO", 2).is_err());
        assert!(Program::read(b"MZ").is_err());
    }
}
