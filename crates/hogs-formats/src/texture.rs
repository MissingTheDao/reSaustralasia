//! PlayStation textures (`.TIM`), which the PC game uses too, and the texture lists of the ground (`.PTG`).

use crate::{Error, Reader, Result};

/// A picture of 4 or 8 bits a pixel with its colours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    pub width: usize,
    pub height: usize,
    /// Where the picture and its colours lay in the console's video memory: fonts give the places of their letters that way.
    pub place: (u16, u16),
    pub colours_place: (u16, u16),
    /// One index into `colours` for every pixel, row by row from the top.
    pub pixels: Vec<u8>,
    /// 16 or 256 colours: 5 bits each of red (lowest), green, blue, and a bit for half transparent. A value of 0 is not drawn.
    pub colours: Vec<u16>,
}

impl Texture {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let mut r = Reader::new(bytes);
        let texture = Self::next(&mut r)?;
        r.end()?;
        Ok(texture)
    }

    fn next(r: &mut Reader) -> Result<Self> {
        let start = r.at();
        let (mark, kind) = (r.u32()?, r.u32()?);
        let colour_count = match (mark, kind) {
            (0x10, 8) => 16,
            (0x10, 9) => 256,
            _ => return Err(Error::new(start, format!("not a texture of a known kind: {mark:x} {kind:x}"))),
        };
        let start = r.at();
        let length = r.size()?;
        let colours_place = (r.u16()?, r.u16()?);
        let (columns, rows) = (usize::from(r.u16()?), usize::from(r.u16()?));
        if (columns, rows) != (colour_count, 1) || length != 12 + 2 * colour_count {
            return Err(Error::new(start, format!("{columns} x {rows} colours in {length} bytes")));
        }
        let colours = (0..colour_count).map(|_| r.u16()).collect::<Result<_>>()?;
        let start = r.at();
        let length = r.size()?;
        let place = (r.u16()?, r.u16()?);
        let (row_length, height) = (2 * usize::from(r.u16()?), usize::from(r.u16()?));
        if row_length * height == 0 {
            return Err(Error::new(start, format!("{height} rows of {row_length} bytes")));
        }
        let data = r.take(row_length * height)?;
        let (width, pixels) = match colour_count {
            16 => (2 * row_length, data.iter().flat_map(|&b| [b & 15, b >> 4]).collect()),
            // A row has an even length. In five files the picture is narrower by one, which only the length tells; the last column is white.
            _ if length == 12 + (row_length - 1) * height => (row_length - 1, data.chunks(row_length).flat_map(|row| &row[..row_length - 1]).copied().collect()),
            _ => (row_length, data.to_vec()),
        };
        Ok(Texture { width, height, place, colours_place, pixels, colours })
    }
}

/// The textures of a map's ground or of a sky, all of the same size.
pub fn read_ground_textures(bytes: &[u8]) -> Result<Vec<Texture>> {
    let mut r = Reader::new(bytes);
    let count = r.size()?;
    if count == 0 {
        return Err(r.error("no textures"));
    }
    let mut textures = Vec::new();
    for _ in 0..count {
        let start = r.at();
        let texture = Texture::next(&mut r)?;
        if (texture.width, texture.height) != (32, 32) {
            return Err(Error::new(start, "a texture of the ground that is not 32 x 32"));
        }
        textures.push(texture);
    }
    r.end()?;
    Ok(textures)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tim(colours: u16, columns: u16, rows: u16) -> Vec<u8> {
        let mut b = vec![0x10, 0, 0, 0, if colours == 16 { 8 } else { 9 }, 0, 0, 0];
        b.extend((12 + 2 * u32::from(colours)).to_le_bytes());
        b.extend([1, 0, 2, 0]);
        b.extend(colours.to_le_bytes());
        b.extend([1, 0]);
        b.extend((0..colours).flat_map(|c| c.to_le_bytes()));
        b.extend((12 + 2 * u32::from(columns * rows)).to_le_bytes());
        b.extend([3, 0, 4, 0]);
        b.extend(columns.to_le_bytes());
        b.extend(rows.to_le_bytes());
        b.extend((0..2 * columns * rows).map(|i| i as u8 | 0x50));
        b
    }

    #[test]
    fn reads_both_depths() {
        let small = Texture::read(&tim(16, 1, 2)).unwrap();
        assert_eq!((small.width, small.height, small.place, small.colours_place), (4, 2, (3, 4), (1, 2)));
        assert_eq!(small.pixels, [0, 5, 1, 5, 2, 5, 3, 5]);
        let large = Texture::read(&tim(256, 1, 1)).unwrap();
        assert_eq!((large.width, &large.pixels[..], large.colours[255]), (2, &[0x50, 0x51][..], 255));
    }

    #[test]
    fn refuses_broken_ones() {
        let good = tim(16, 1, 2);
        assert!(Texture::read(&[]).is_err());
        assert!(Texture::read(&good[..good.len() - 1]).is_err());
        assert!(Texture::read(&[&good[..], &[0]].concat()).is_err());
        for i in [0, 4, 8, 16, 18, 60, 62] {
            let mut bad = good.clone();
            bad[i] += 1;
            assert!(Texture::read(&bad).is_err(), "byte {i}");
        }
    }
}
