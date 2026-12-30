//! The packing of the menu pictures (`.MGL` inside `FEBMP.MAD`; `.MGL1` too): short orders, each a byte with its kind and a count.
//! Unpacked, they are ordinary bitmaps.

use crate::{Reader, Result};

pub fn unpack(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut input = Reader::new(bytes);
    let mut out: Vec<u8> = Vec::new();
    loop {
        let order = input.u8()?;
        let (count, low) = (usize::from(order & 0x3f), usize::from(order & 0x0f));
        match order {
            0 => return Ok(out),
            1..=0x3f => out.extend(input.take(count)?),
            // The last byte goes on rising or falling by the same step, 0x50 the same with two-byte values.
            0x40..=0x4f => {
                let step = last(&out, 1, &input)?.wrapping_sub(last(&out, 2, &input)?);
                for _ in 0..low + 3 {
                    out.push(last(&out, 1, &input)?.wrapping_add(step));
                }
            }
            0x50..=0x5f => {
                let step = last_pair(&out, 2, &input)?.wrapping_sub(last_pair(&out, 4, &input)?);
                for _ in 0..low + 2 {
                    let next = last_pair(&out, 2, &input)?.wrapping_add(step);
                    out.extend(next.to_le_bytes());
                }
            }
            0x60..=0x6f => copy(&mut out, 1, low + 3, &input)?,
            0x70..=0x7f => copy(&mut out, 2, 2 * (low + 2), &input)?,
            0x80..=0xbf => copy(&mut out, count + 3, 3, &input)?,
            0xc0..=0xdf => {
                let back = usize::from(order & 3) * 256 + usize::from(input.u8()?) + 3;
                copy(&mut out, back, usize::from(order >> 2 & 7) + 4, &input)?;
            }
            0xe0..=0xff => {
                let back = usize::from(order & 0x1f) * 256 + usize::from(input.u8()?) + 3;
                let length = usize::from(input.u8()?) + 5;
                copy(&mut out, back, length, &input)?;
            }
        }
    }
}

fn last(out: &[u8], back: usize, input: &Reader) -> Result<u8> {
    let at = out.len().checked_sub(back).ok_or_else(|| input.error("points before the beginning"))?;
    Ok(out[at])
}

fn last_pair(out: &[u8], back: usize, input: &Reader) -> Result<u16> {
    Ok(u16::from_le_bytes([last(out, back, input)?, last(out, back - 1, input)?]))
}

/// Byte by byte, because the copy may reach into what it is just writing.
fn copy(out: &mut Vec<u8>, back: usize, length: usize, input: &Reader) -> Result<()> {
    for _ in 0..length {
        let byte = last(out, back, input)?;
        out.push(byte);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_every_order() {
        let ok = |packed: &[u8], plain: &[u8]| assert_eq!(unpack(packed).unwrap(), plain, "{packed:x?}");
        ok(&[0], &[]);
        ok(&[2, 7, 9, 0x40, 0], &[7, 9, 11, 13, 15]);
        ok(&[4, 1, 0, 3, 0, 0x50, 0], &[1, 0, 3, 0, 5, 0, 7, 0]);
        ok(&[2, 7, 9, 0x60, 0], &[7, 9, 9, 9, 9]);
        ok(&[2, 7, 9, 0x70, 0], &[7, 9, 7, 9, 7, 9]);
        ok(&[4, 1, 2, 3, 4, 0x81, 0], &[1, 2, 3, 4, 1, 2, 3]);
        ok(&[4, 1, 2, 3, 4, 0xc4, 0, 0], &[1, 2, 3, 4, 2, 3, 4, 2, 3]);
        ok(&[4, 1, 2, 3, 4, 0xe0, 1, 1, 0], &[1, 2, 3, 4, 1, 2, 3, 4, 1, 2]);
    }

    #[test]
    fn refuses_broken_ones() {
        for packed in [&[][..], &[3, 1], &[1, 1], &[0x60, 0], &[1, 1, 0x40, 0], &[1, 1, 0x80, 0], &[0xc0]] {
            assert!(unpack(packed).is_err(), "{packed:x?}");
        }
    }
}
