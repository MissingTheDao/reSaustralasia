//! Sounds in files (`.WAV`): plain samples of 8 or 16 bits, one or two channels.

use hogs_formats::{Error, Reader, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wave<'a> {
    pub channels: usize,
    /// Pictures of the sound in a second.
    pub rate: u32,
    /// Bits of one sample: 8 without a sign or 16 with one.
    pub bits: u16,
    pub samples: &'a [u8],
}

impl<'a> Wave<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Wave<'a>> {
        const PLAIN: u16 = 1;
        let mut file = Reader::new(bytes);
        let (kind, length, content) = (file.take(4)?, file.size()?, file.take(4)?);
        if kind != b"RIFF" || length != bytes.len() - 8 || content != b"WAVE" {
            return Err(Error::new(0, "not a sound, or cut off"));
        }
        let (mut format, mut samples) = (None, None);
        while file.left() > 0 {
            let at = file.at();
            let (name, length) = (file.take(4)?, file.size()?);
            let mut part = Reader::new(file.take(length)?);
            // Parts begin at even places.
            if length % 2 == 1 {
                file.take(1)?;
            }
            match name {
                b"fmt " => {
                    let (kind, channels, rate) = (part.u16()?, usize::from(part.u16()?), part.u32()?);
                    let (speed, frame, bits) = (part.u32()?, part.u16()?, part.u16()?);
                    let is_known = kind == PLAIN && matches!(channels, 1 | 2) && matches!(bits, 8 | 16) && rate > 0;
                    let fits = usize::from(frame) == channels * usize::from(bits / 8) && rate.checked_mul(u32::from(frame)) == Some(speed);
                    if !is_known || !fits || format.is_some() {
                        return Err(Error::new(at, format!("sound of kind {kind}: {channels} channels, {bits} bits, {rate} a second")));
                    }
                    format = Some((channels, rate, bits));
                }
                b"data" if samples.is_none() => samples = Some(part.take(length)?),
                // How many samples there are, once more, and notes of the program that made the file.
                b"fact" | b"LIST" => {}
                _ => return Err(Error::new(at, format!("a part {:?} nobody knows", String::from_utf8_lossy(name)))),
            }
        }
        let (Some((channels, rate, bits)), Some(samples)) = (format, samples) else {
            return Err(Error::new(bytes.len(), "a sound without a format or without samples"));
        };
        Ok(Wave { channels, rate, bits, samples })
    }

    /// How long it is, in pictures of the sound. A part of one at the end does not count.
    pub fn frames(&self) -> usize {
        self.samples.len() / (self.channels * usize::from(self.bits / 8))
    }
}

/// A file with so much silence, for tests.
#[cfg(test)]
pub(crate) fn silent_file(rate: u32, frames: usize) -> Vec<u8> {
    let length = frames as u32 * 2;
    let mut file = b"RIFF".to_vec();
    file.extend((length + 36).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([1, 0, 1, 0]);
    file.extend(rate.to_le_bytes());
    file.extend((rate * 2).to_le_bytes());
    file.extend([2, 0, 16, 0]);
    file.extend(b"data");
    file.extend(length.to_le_bytes());
    file.resize(file.len() + length as usize, 0);
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_sound() {
        let mut file = silent_file(22_050, 3);
        let wave = Wave::read(&file).unwrap();
        assert_eq!((wave.channels, wave.rate, wave.bits, wave.frames()), (1, 22_050, 16, 3));
        // Notes of an odd length behind it.
        file.extend(b"LIST\x01\0\0\0xy");
        let length = file.len() as u32 - 8;
        file[4..8].copy_from_slice(&length.to_le_bytes());
        assert_eq!(Wave::read(&file).unwrap().frames(), 3);
    }

    #[test]
    fn refuses_others() {
        let file = silent_file(22_050, 3);
        let with = |at: usize, value: u8| {
            let mut file = file.clone();
            file[at] = value;
            Wave::read(&file).is_err()
        };
        assert!(with(0, b'X') && with(4, 0) && with(20, 2) && with(22, 3) && with(34, 12) && with(36, b'x'));
        assert!(Wave::read(&file[..file.len() - 1]).is_err(), "cut off");
        assert!(Wave::read(&[]).is_err());
    }
}
