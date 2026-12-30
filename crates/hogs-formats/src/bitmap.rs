//! Windows bitmaps without packing, of 4, 8 or 24 bits.

use crate::{Error, Reader, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub pixels: Pixels,
}

/// Row by row from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pixels {
    /// One index into the colours for every pixel. An index may lie outside: the game then draws whatever it finds there.
    Indexed { indices: Vec<u8>, colours: Vec<[u8; 3]> },
    /// Red, green, blue.
    Direct(Vec<[u8; 3]>),
}

impl Bitmap {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let mut r = Reader::new(bytes);
        if r.take(2)? != b"BM" {
            return Err(Error::new(0, "not a bitmap"));
        }
        r.take(4)?; // the length, wrong in some files
        r.zeros(4)?;
        let picture_at = r.size()?;
        let header = r.u32()?;
        // The older header has short numbers and colours without the empty fourth byte. The English game has one such file.
        let old = header == 12;
        let (width, height) = if old { (r.u16()? as usize, r.u16()? as usize) } else { (r.size()?, r.size()?) };
        let (planes, bits) = (r.u16()?, r.u16()?);
        let (packing, used_colours) = if old {
            (0, 0)
        } else {
            let packing = r.u32()?;
            r.take(12)?; // length of the picture (0 allowed), dots to a metre
            let used_colours = r.size()?;
            r.take(4)?;
            (packing, used_colours)
        };
        if !matches!(header, 12 | 40) || (planes, packing) != (1, 0) || width == 0 || height == 0 || width > 4096 || height > 4096 {
            return Err(Error::new(14, format!("bitmap of an unknown kind: {header} {planes} {packing}, {width} x {height}")));
        }
        let colour_count = match bits {
            4 | 8 if used_colours == 0 => 1 << bits,
            4 | 8 if used_colours <= 1 << bits => used_colours,
            24 => 0,
            _ => return Err(Error::new(28, format!("{bits} bits, {used_colours} colours"))),
        };
        let blue_first = |c: &[u8]| [c[2], c[1], c[0]];
        let colour_length = if old { 3 } else { 4 };
        let colours = r.take(colour_length * colour_count)?.chunks(colour_length).map(blue_first).collect();
        r.take(picture_at.checked_sub(r.at()).ok_or_else(|| r.error("the picture begins within the colours"))?)?;
        let row_length = (width * usize::from(bits)).div_ceil(32) * 4;
        let picture = r.take(row_length * height)?;
        // A few files have some bytes behind the picture.
        let rows = picture.chunks(row_length).rev();
        let pixels = match bits {
            24 => Pixels::Direct(rows.flat_map(|row| row[..3 * width].chunks(3).map(blue_first)).collect()),
            8 => Pixels::Indexed { indices: rows.flat_map(|row| row[..width].iter().copied()).collect(), colours },
            _ => Pixels::Indexed { indices: rows.flat_map(|row| (0..width).map(|i| row[i / 2] >> (4 * (1 - i % 2)) & 15)).collect(), colours },
        };
        Ok(Bitmap { width, height, pixels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bmp(width: u8, bits: u8, colours: u8, picture: &[u8]) -> Vec<u8> {
        let mut b = b"BM".to_vec();
        b.resize(54, 0);
        (b[10], b[14], b[18], b[22], b[26], b[28], b[46]) = (54 + 4 * colours, 40, width, 2, 1, bits, colours);
        for c in 0..colours {
            b.extend([c, 10 + c, 20 + c, 0]);
        }
        b.extend(picture);
        b
    }

    #[test]
    fn turns_rows_and_colours() {
        let b = Bitmap::read(&bmp(3, 4, 2, &[0x12, 0x30, 0, 0, 0x45, 0x60, 0, 0])).unwrap();
        assert_eq!(b.pixels, Pixels::Indexed { indices: vec![4, 5, 6, 1, 2, 3], colours: vec![[20, 10, 0], [21, 11, 1]] });
        let b = Bitmap::read(&bmp(1, 24, 0, &[1, 2, 3, 0, 4, 5, 6, 0])).unwrap();
        assert_eq!(b.pixels, Pixels::Direct(vec![[6, 5, 4], [3, 2, 1]]));
        assert!(Bitmap::read(&bmp(3, 16, 0, &[0; 16])).is_err());
        assert!(Bitmap::read(&bmp(3, 8, 2, &[0; 7])).is_err());
        assert!(Bitmap::read(&[]).is_err());
    }
}
