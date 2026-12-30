//! The file: a head, what is known of its tracks of sound, where each frame begins, and the frames.

use crate::{Error, Result};

#[derive(Debug, Clone)]
pub struct Film<'a> {
    bytes: &'a [u8],
    pub size: (usize, usize),
    /// Pictures in a second, as a fraction.
    pub rate: (u32, u32),
    pub tracks: Vec<Track>,
    /// Where every frame begins, and the last one ends.
    starts: Vec<usize>,
}

/// One track of sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Track {
    pub samples_per_second: u32,
    pub is_stereo: bool,
    /// Made by another kind of transform, which is not written here.
    pub is_other_kind: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Frame<'a> {
    /// For each track what belongs to this frame: how many bytes of samples it makes, and the packet. Often there is none.
    pub sound: Vec<Option<(usize, &'a [u8])>>,
    pub picture: &'a [u8],
}

fn word(bytes: &[u8], at: usize) -> Result<u32> {
    let four = bytes.get(at..).and_then(|rest| rest.first_chunk()).ok_or(Error("the film ends too early"))?;
    Ok(u32::from_le_bytes(*four))
}

impl<'a> Film<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Film<'a>> {
        const HEAD: usize = 44;
        const MOST_TRACKS: usize = 256;
        const LARGEST: usize = 0x7fff;
        if !bytes.starts_with(b"BIKf") {
            return Err(Error("not a film of the known kind"));
        }
        let number = |at| word(bytes, at);
        let (frames, tracks) = (number(8)? as usize, number(40)? as usize);
        let size = (number(20)? as usize, number(24)? as usize);
        let rate = (number(28)?, number(32)?);
        let is_sound = |length: usize| (1..=LARGEST).contains(&length);
        if frames == 0 || tracks > MOST_TRACKS || !is_sound(size.0) || !is_sound(size.1) || rate.0 == 0 || rate.1 == 0 {
            return Err(Error("the head of the film makes no sense"));
        }
        // The first row for the tracks is only the size of their largest packets, the last their numbers.
        let track = |i| {
            const STEREO: u32 = 1 << 29;
            const OTHER_KIND: u32 = 1 << 28;
            let kind = number(HEAD + 4 * (tracks + i))?;
            Ok(Track { samples_per_second: kind & 0xffff, is_stereo: kind & STEREO != 0, is_other_kind: kind & OTHER_KIND != 0 })
        };
        let table = HEAD + 12 * tracks;
        // The lowest bit marks frames that need none before them.
        let start = |i| number(table + 4 * i).map(|start| (start & !1) as usize);
        // Nothing is set aside before it is known that the file is as long as it says.
        number(table + 4 * frames)?;
        let starts: Vec<usize> = (0..=frames).map(start).collect::<Result<_>>()?;
        if !starts.is_sorted() || starts.last().is_none_or(|&end| end > bytes.len()) {
            return Err(Error("the frames of the film are not where it says"));
        }
        Ok(Film { bytes, size, rate, tracks: (0..tracks).map(track).collect::<Result<_>>()?, starts })
    }

    pub fn frames(&self) -> usize {
        self.starts.len() - 1
    }

    pub fn frame(&self, number: usize) -> Result<Frame<'a>> {
        const SHORT: Error = Error("a frame of the film is too short");
        let &[start, end] = self.starts.get(number..).and_then(|rest| rest.first_chunk()).ok_or(Error("there is no such frame"))?;
        let mut rest = &self.bytes[start..end];
        let mut sound = Vec::with_capacity(self.tracks.len());
        for _ in &self.tracks {
            let length = word(rest, 0).map_err(|_| SHORT)? as usize;
            let packet = rest.get(4..4 + length).ok_or(SHORT)?;
            rest = &rest[4 + length..];
            sound.push(if packet.is_empty() { None } else { Some((word(packet, 0).map_err(|_| SHORT)? as usize, &packet[4..])) });
        }
        Ok(Frame { sound, picture: rest })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two frames and a track; only the first frame has sound.
    fn film() -> Vec<u8> {
        let numbers = [0, 2, 0, 2, 16, 8, 25, 1, 0, 1, 100, 44100 | 1 << 29, 7, 68 | 1, 82, 90];
        let mut bytes = b"BIKf".to_vec();
        bytes.extend(numbers.iter().flat_map(|n: &u32| n.to_le_bytes()));
        bytes.extend([6, 0, 0, 0, 2, 0, 0, 0, 0xaa, 0xbb, 1, 2, 3, 4]);
        bytes.extend([0, 0, 0, 0, 5, 6, 7, 8]);
        bytes
    }

    #[test]
    fn a_film_is_cut_into_its_parts() {
        let bytes = film();
        let film = Film::read(&bytes).unwrap();
        assert_eq!((film.size, film.rate, film.frames()), ((16, 8), (25, 1), 2));
        assert_eq!(film.tracks, [Track { samples_per_second: 44100, is_stereo: true, is_other_kind: false }]);
        assert_eq!(film.frame(0), Ok(Frame { sound: vec![Some((2, &[0xaa, 0xbb]))], picture: &[1, 2, 3, 4] }));
        assert_eq!(film.frame(1), Ok(Frame { sound: vec![None], picture: &[5, 6, 7, 8] }));
        assert!(film.frame(2).is_err());
    }

    #[test]
    fn what_is_no_film_is_refused() {
        assert!(Film::read(b"RIFF").is_err());
        for (at, byte) in [(3, b'i'), (8, 0), (32, 0), (11, 0x7f), (60, 1)] {
            let mut bytes = film();
            bytes[at] = byte;
            assert!(Film::read(&bytes).is_err(), "byte {at}");
        }
        assert!(Film::read(&film()[..89]).is_err());
    }
}
