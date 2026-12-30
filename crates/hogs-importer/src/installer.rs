//! Reads the installation program that GOG delivers, so that nobody has to run it. It is one of Inno Setup, version 5.5: a table at a
//! place of its own in the program leads to two packed lists, what is to be installed and where it lies, and to the files themselves.

use crate::lzma;
use crate::Error;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Where a file lies in the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    at: u64,
    packed: u64,
    size: u64,
    /// Calls in a program were rewritten so that it packs better.
    has_calls: bool,
}

#[derive(Debug)]
pub struct Installer {
    path: PathBuf,
    file: File,
    /// Of every file its name below the folder of the game, in small letters and with `/`.
    places: BTreeMap<String, Place>,
}

/// The table: this mark, then numbers of four bytes.
const TABLE: [u8; 12] = *b"rDlPtS\xcd\xe6\xd7\x7b\x0b\x2a";
const VERSION: &[u8] = b"Inno Setup Setup Data (5.5.0) (u)";

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

impl Installer {
    /// [`Error::NoInstaller`] if it is something else.
    pub fn open(path: &Path) -> Result<Installer, Error> {
        let failed = |e| Error::File(path.to_path_buf(), e);
        let mut file = File::open(path).map_err(failed)?;
        // The table lies in the small program at the front.
        const FRONT: u64 = 1 << 20;
        let mut front = Vec::new();
        file.by_ref().take(FRONT).read_to_end(&mut front).map_err(failed)?;
        let numbers = front.windows(TABLE.len()).position(|bytes| bytes == TABLE).map(|at| at + TABLE.len()).ok_or(Error::NoInstaller)?;
        // Version, size of everything, three about the program that installs, then the lists and the files.
        let [lists, files] = [20, 24].map(|at| number(&front, numbers + at).map(u64::from));
        let (lists, files) = lists.zip(files).ok_or(Error::NoInstaller)?;
        let mut version = [0; 64];
        file.seek(SeekFrom::Start(lists)).and_then(|_| file.read_exact(&mut version)).map_err(failed)?;
        if !version.starts_with(VERSION) {
            return Err(Error::UnknownInstaller);
        }
        let mut list = || read_list(&mut file).map_err(failed)?.ok_or(Error::UnknownInstaller);
        let (names, places) = (list()?, list()?);
        Ok(Installer { path: path.to_path_buf(), file, places: join(&names, &places, files).ok_or(Error::UnknownInstaller)? })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.places.keys().map(String::as_str)
    }

    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, Error> {
        const MARK: &[u8] = b"zlb\x1a";
        /// The longest file of the game has 27 million bytes.
        const LONGEST: u64 = 1 << 28;
        let place = *self.places.get(name).ok_or(Error::NoInstaller)?;
        if place.packed.max(place.size) > LONGEST {
            return Err(Error::NoInstaller);
        }
        let mut packed = vec![0; MARK.len() + place.packed as usize];
        self.file.seek(SeekFrom::Start(place.at)).and_then(|_| self.file.read_exact(&mut packed)).map_err(|e| Error::File(self.path.clone(), e))?;
        let packed = packed.strip_prefix(MARK).ok_or(Error::NoInstaller)?;
        let mut file = lzma::unpack2(packed, place.size as usize).map_err(|_| Error::NoInstaller)?;
        if place.has_calls {
            restore_calls(&mut file);
        }
        Ok(file)
    }
}

/// A checksum, the length and whether it is packed; then pieces of 4096 bytes, each after a checksum of its own. That everything is right
/// shows later, by the contents of the files. Nothing: it is not such a list.
fn read_list(file: &mut File) -> std::io::Result<Option<Vec<u8>>> {
    const PIECE: usize = 4096;
    const LONGEST: u32 = 1 << 24;
    let mut head = [0; 9];
    file.read_exact(&mut head)?;
    let length = number(&head, 4).unwrap_or_default();
    if length > LONGEST || head[8] != 1 {
        return Ok(None);
    }
    let mut stored = vec![0; length as usize];
    file.read_exact(&mut stored)?;
    let packed: Vec<u8> = stored.chunks(4 + PIECE).flat_map(|piece| piece.get(4..).unwrap_or_default()).copied().collect();
    Ok(lzma::unpack(&packed, LONGEST as usize).ok())
}

/// `files`: where the files begin. Nothing: a file is there more than once, as in a program for several languages, and nobody knows which one counts.
fn join(names: &[u8], places: &[u8], files: u64) -> Option<BTreeMap<String, Place>> {
    const LONG: usize = 74;
    let place = |number: u32| {
        let entry = places.as_chunks::<LONG>().0.get(number as usize)?;
        // Two numbers of parts, where it is packed, where in that pack it lies, its size, how much is packed; at the end what was done to it.
        const HAS_CALLS: u8 = 1 << 4;
        let place = Place { at: files + u64::from(self::number(entry, 8)?), packed: long(entry, 28)?, size: long(entry, 20)?, has_calls: entry[72] & HAS_CALLS != 0 };
        // Every file of the game is packed by itself.
        (long(entry, 12)? == 0).then_some(place)
    };
    let mut found: BTreeMap<String, u32> = BTreeMap::new();
    for (name, number) in installed(names) {
        // The file itself comes before links to it, and links have no number of their own. They lead to programs, which lie at the top.
        let can_have_links = !name.contains('/');
        if *found.entry(name).or_insert(number) != number && !can_have_links {
            return None;
        }
    }
    Some(found.into_iter().filter_map(|(name, number)| Some((name, place(number)?))).collect())
}

/// What goes into the folder of the game, and which of the places it is. The list also has much else, so only entries are taken that look
/// like a file: the name, eight more texts, two versions of Windows, the number.
fn installed(list: &[u8]) -> Vec<(String, u32)> {
    let folder: Vec<u8> = "{app}\\".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let text = |at: usize| -> Option<(&[u8], usize)> {
        const LONGEST: usize = 2000;
        let length = number(list, at)? as usize;
        let text = list.get(at + 4..)?.get(..length).filter(|_| length <= LONGEST && length.is_multiple_of(2))?;
        Some((text, at + 4 + length))
    };
    let entry = |at: usize| {
        const MORE: usize = 8;
        const VERSIONS: usize = 20;
        let (name, mut after) = text(at)?;
        for _ in 0..MORE {
            after = text(after)?.1;
        }
        let name = String::from_utf16(&name.as_chunks().0.iter().map(|two| u16::from_le_bytes(*two)).collect::<Vec<_>>()).ok()?;
        let name = name.strip_prefix("{app}\\")?.to_lowercase().replace('\\', "/");
        Some((name, number(list, after + VERSIONS)?))
    };
    (4..list.len()).filter(|&at| list[at..].starts_with(&folder)).filter_map(|at| entry(at - 4)).collect()
}

/// Calls and jumps (E8, E9) say how far to go. To pack better, the place itself was written there instead, its lower three bytes.
fn restore_calls(program: &mut [u8]) {
    const PIECE: usize = 1 << 16;
    let mut at = 0;
    while at + 5 <= program.len() {
        let is_call = matches!(program[at], 0xe8 | 0xe9);
        at += 1;
        // None goes from one piece into the next.
        if !is_call || (at - 1) % PIECE + 5 > PIECE {
            continue;
        }
        let after = at + 4;
        if matches!(program[at + 3], 0 | 0xff) {
            let far = (u32::from_le_bytes([program[at], program[at + 1], program[at + 2], 0])).wrapping_sub(after as u32) & 0xff_ffff;
            program[at..at + 3].copy_from_slice(&far.to_le_bytes()[..3]);
            if far & 0x80_0000 != 0 {
                program[at + 3] = !program[at + 3];
            }
        }
        at = after;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_are_as_they_were() {
        let mut program = [0x90, 0xe8, 0x16, 0, 0, 0, 0xe9, 0x05, 0, 0, 0, 0xe8, 1, 2, 3, 4, 0x90];
        restore_calls(&mut program);
        // The call goes 16 bytes on from the end of the instruction, the jump 6 back, and the last one goes too far to be meant.
        assert_eq!(program, [0x90, 0xe8, 0x10, 0, 0, 0, 0xe9, 0xfa, 0xff, 0xff, 0xff, 0xe8, 1, 2, 3, 4, 0x90]);
    }

    #[test]
    fn only_files_of_the_game_are_taken() {
        let text = |text: &str| {
            let letters: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            [&(letters.len() as u32).to_le_bytes()[..], &letters].concat()
        };
        let entry = |name: &str, number: u32| [text(name), text("").repeat(8), vec![0; 20], number.to_le_bytes().to_vec()].concat();
        let list = [text("{app}\\alone"), vec![0xff; 4], entry("{app}\\Maps\\One.PMG", 7), entry("{tmp}\\other", 1), entry("{app}\\maps\\one.pmg", 7)].concat();
        assert_eq!(installed(&list), [("maps/one.pmg".to_string(), 7), ("maps/one.pmg".to_string(), 7)]);
        assert_eq!(join(&list, &[0; 74 * 8], 0).unwrap().len(), 1);
        assert_eq!(join(&[entry("{app}\\one.exe", 5), entry("{app}\\one.exe", 0)].concat(), &[0; 74 * 8], 0).unwrap().len(), 1);
        // The same file for two languages.
        assert_eq!(join(&[list, entry("{app}\\maps\\one.pmg", 6)].concat(), &[0; 74 * 8], 0), None);
    }
}
