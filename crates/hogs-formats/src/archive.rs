//! Archives (`.MAD`, `.MTD`): a table of names with places, then the files.
//! The table has no length of its own: it ends where the first file begins.

use crate::{Error, Reader, Result};

const ENTRY: usize = 24;

pub struct Archive<'a> {
    pub files: Vec<File<'a>>,
}

pub struct File<'a> {
    /// As written in the archive. Capital and small letters are mixed, compare with [`Archive::get`].
    pub name: String,
    pub bytes: &'a [u8],
}

impl<'a> Archive<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Self> {
        let mut table = Reader::new(bytes);
        let mut files = Vec::new();
        let mut table_end = ENTRY;
        let mut last_end = 0;
        while table.at() < table_end {
            let entry = table.at();
            let name = table.name(16)?;
            let (start, length) = (table.size()?, table.size()?);
            if files.is_empty() {
                table_end = start;
                last_end = start;
            }
            // Between two files there may be a gap of a few bytes, never an overlap.
            let end = start.checked_add(length).filter(|&end| end <= bytes.len() && start >= last_end);
            let end = end.ok_or_else(|| Error::new(entry, format!("{name}: {length} bytes at {start} do not fit")))?;
            files.push(File { name, bytes: &bytes[start..end] });
            last_end = end;
        }
        if table.at() != table_end {
            return Err(table.error("the table does not end where the first file begins"));
        }
        if last_end != bytes.len() {
            return Err(Error::new(last_end, "bytes behind the last file"));
        }
        Ok(Archive { files })
    }

    pub fn get(&self, name: &str) -> Option<&'a [u8]> {
        self.files.iter().find(|f| f.name.eq_ignore_ascii_case(name)).map(|f| f.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &[u8], start: u32, length: u32) -> Vec<u8> {
        let mut e = name.to_vec();
        e.resize(16, 0);
        e.extend(start.to_le_bytes());
        e.extend(length.to_le_bytes());
        e
    }

    #[test]
    fn finds_files_by_name() {
        let bytes = [entry(b"a.TIM", 48, 2), entry(b"B.tim", 51, 1), vec![1, 2, 0, 3]].concat();
        let archive = Archive::read(&bytes).unwrap();
        assert_eq!(archive.get("A.tim"), Some(&[1, 2][..]));
        assert_eq!(archive.get("b.tim"), Some(&[3][..]));
        assert_eq!(archive.get("c.tim"), None);
    }

    #[test]
    fn refuses_what_does_not_fit() {
        assert!(Archive::read(&[]).is_err());
        assert!(Archive::read(&[entry(b"a", 24, 2), vec![1]].concat()).is_err(), "file longer than the archive");
        assert!(Archive::read(&[entry(b"a", 24, 1), vec![1, 2]].concat()).is_err(), "a byte left over");
        assert!(Archive::read(&[entry(b"a", 48, 2), entry(b"b", 49, 1), vec![1, 2]].concat()).is_err(), "overlap");
        assert!(Archive::read(&[entry(b"a", 30, 1), vec![0; 7]].concat()).is_err(), "table of a crooked length");
    }
}
