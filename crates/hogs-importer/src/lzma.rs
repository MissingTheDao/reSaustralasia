//! Unpacks LZMA and LZMA2, written from the public description of the format. Everything comes from memory and goes there, so what has
//! been unpacked is also the window that is copied from.

/// What was wrong with the packed data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Broken;

/// Chances are kept in parts of 2048.
const EVEN: u16 = 1 << 10;

/// Reads bits, each with its own chance.
struct Bits<'a> {
    input: &'a [u8],
    at: usize,
    range: u32,
    code: u32,
}

impl<'a> Bits<'a> {
    fn begin(input: &'a [u8]) -> Result<Bits<'a>, Broken> {
        let start = input.get(..5).ok_or(Broken)?;
        if start[0] != 0 {
            return Err(Broken);
        }
        Ok(Bits { input, at: 5, range: u32::MAX, code: u32::from_be_bytes([start[1], start[2], start[3], start[4]]) })
    }

    /// More was read than there is. It is only looked at now and then, until then there are zeros.
    fn ran_out(&self) -> bool {
        self.at > self.input.len()
    }

    fn fill(&mut self) {
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.code = self.code << 8 | u32::from(self.input.get(self.at).copied().unwrap_or(0));
            self.at += 1;
        }
    }

    fn bit(&mut self, chance: &mut u16) -> u32 {
        const SLOW: u32 = 5;
        let bound = (self.range >> 11) * u32::from(*chance);
        let bit = if self.code < bound {
            self.range = bound;
            *chance += (2048 - *chance) >> SLOW;
            0
        } else {
            self.range -= bound;
            self.code -= bound;
            *chance -= *chance >> SLOW;
            1
        };
        self.fill();
        bit
    }

    /// Bits that are as often set as not.
    fn even(&mut self, count: u32) -> u32 {
        (0..count).fold(0, |value, _| {
            self.range >>= 1;
            let bit = u32::from(self.code >= self.range);
            self.code -= self.range * bit;
            self.fill();
            value << 1 | bit
        })
    }

    /// The highest bit first; every bit has a chance for each way it was reached.
    fn tree(&mut self, chances: &mut [u16], count: u32) -> u32 {
        (0..count).fold(1, |node, _| node << 1 | self.bit(&mut chances[node as usize])) - (1 << count)
    }

    /// The lowest bit first.
    fn tree_from_below(&mut self, chances: &mut [u16], count: u32) -> u32 {
        let (mut node, mut value) = (1, 0);
        for i in 0..count {
            let bit = self.bit(&mut chances[node as usize]);
            node = node << 1 | bit;
            value |= bit << i;
        }
        value
    }
}

/// How long a copy is.
#[derive(Clone)]
struct Lengths {
    choice: [u16; 2],
    low: [[u16; 8]; 16],
    middle: [[u16; 8]; 16],
    high: [u16; 256],
}

impl Lengths {
    const NEW: Lengths = Lengths { choice: [EVEN; 2], low: [[EVEN; 8]; 16], middle: [[EVEN; 8]; 16], high: [EVEN; 256] };

    fn read(&mut self, bits: &mut Bits, place: usize) -> usize {
        let more = if bits.bit(&mut self.choice[0]) == 0 {
            bits.tree(&mut self.low[place], 3)
        } else if bits.bit(&mut self.choice[1]) == 0 {
            8 + bits.tree(&mut self.middle[place], 3)
        } else {
            16 + bits.tree(&mut self.high, 8)
        };
        2 + more as usize
    }
}

/// Of the three numbers in the first byte: how much of the last letter and of the place counts for the chances.
#[derive(Clone, Copy)]
struct Shape {
    of_letter: u32,
    of_place: u32,
    of_copies: u32,
}

impl Shape {
    fn read(byte: u8) -> Result<Shape, Broken> {
        if byte >= 9 * 5 * 5 {
            return Err(Broken);
        }
        let byte = u32::from(byte);
        Ok(Shape { of_letter: byte % 9, of_place: byte / 9 % 5, of_copies: byte / 45 })
    }
}

/// Everything that is learned while unpacking.
struct Learned {
    shape: Shape,
    state: usize,
    /// How far back the last four copies reached, less one.
    far: [usize; 4],
    letters: Vec<[u16; 0x300]>,
    is_copy: [[u16; 16]; 12],
    is_again: [u16; 12],
    is_not_last: [u16; 12],
    is_long: [[u16; 16]; 12],
    is_not_second: [u16; 12],
    is_fourth: [u16; 12],
    slots: [[u16; 64]; 4],
    middle: [u16; 128],
    lowest: [u16; 16],
    lengths: Lengths,
    lengths_again: Lengths,
}

impl Learned {
    fn new(shape: Shape) -> Learned {
        Learned {
            shape,
            state: 0,
            far: [0; 4],
            letters: vec![[EVEN; 0x300]; 1 << (shape.of_letter + shape.of_place)],
            is_copy: [[EVEN; 16]; 12],
            is_again: [EVEN; 12],
            is_not_last: [EVEN; 12],
            is_long: [[EVEN; 16]; 12],
            is_not_second: [EVEN; 12],
            is_fourth: [EVEN; 12],
            slots: [[EVEN; 64]; 4],
            middle: [EVEN; 128],
            lowest: [EVEN; 16],
            lengths: Lengths::NEW,
            lengths_again: Lengths::NEW,
        }
    }

    fn letter(&mut self, bits: &mut Bits, out: &mut Vec<u8>, start: usize) -> Result<(), Broken> {
        let place = (out.len() - start) & ((1 << self.shape.of_place) - 1);
        let last = if out.len() > start { usize::from(out[out.len() - 1]) } else { 0 };
        let chances = &mut self.letters[(place << self.shape.of_letter) + (last >> (8 - self.shape.of_letter))];
        let mut node = 1;
        // After a copy the letter that would have come next is a hint, until the two differ.
        if self.state >= 7 {
            let mut hint = usize::from(back(out, start, self.far[0])?);
            while node < 0x100 {
                let wanted = hint >> 7 & 1;
                hint <<= 1;
                let bit = bits.bit(&mut chances[((1 + wanted) << 8) + node]) as usize;
                node = node << 1 | bit;
                if bit != wanted {
                    break;
                }
            }
        }
        while node < 0x100 {
            node = node << 1 | bits.bit(&mut chances[node]) as usize;
        }
        out.push(node as u8);
        self.state = match self.state {
            0..4 => 0,
            4..10 => self.state - 3,
            _ => self.state - 6,
        };
        Ok(())
    }

    fn distance(&mut self, bits: &mut Bits, length: usize) -> usize {
        let slot = bits.tree(&mut self.slots[(length - 2).min(3)], 6);
        if slot < 4 {
            return slot as usize;
        }
        let low = (slot >> 1) - 1;
        let high = (2 | slot & 1) << low;
        let rest = if slot < 14 {
            bits.tree_from_below(&mut self.middle[(high - slot) as usize..], low)
        } else {
            (bits.even(low - 4) << 4) + bits.tree_from_below(&mut self.lowest, 4)
        };
        high.wrapping_add(rest) as usize
    }

    /// Unpacks until `out` is so long. `start`: nothing before it may be copied. `true`: the packed data said itself that this was the end.
    fn unpack(&mut self, bits: &mut Bits, out: &mut Vec<u8>, start: usize, end: usize) -> Result<bool, Broken> {
        while out.len() < end {
            if bits.ran_out() {
                return Err(Broken);
            }
            let (state, place) = (self.state, (out.len() - start) & ((1 << self.shape.of_copies) - 1));
            if bits.bit(&mut self.is_copy[state][place]) == 0 {
                self.letter(bits, out, start)?;
                continue;
            }
            let after_letter = state < 7;
            let length = if bits.bit(&mut self.is_again[state]) == 0 {
                let length = self.lengths.read(bits, place);
                let far = self.distance(bits, length);
                if far == u32::MAX as usize {
                    return Ok(true);
                }
                self.far = [far, self.far[0], self.far[1], self.far[2]];
                self.state = if after_letter { 7 } else { 10 };
                length
            } else {
                if bits.bit(&mut self.is_not_last[state]) == 0 {
                    if bits.bit(&mut self.is_long[state][place]) == 0 {
                        self.state = if after_letter { 9 } else { 11 };
                        out.push(back(out, start, self.far[0])?);
                        continue;
                    }
                } else {
                    let which = if bits.bit(&mut self.is_not_second[state]) == 0 { 1 } else { 2 + bits.bit(&mut self.is_fourth[state]) as usize };
                    self.far[..=which].rotate_right(1);
                }
                self.state = if after_letter { 8 } else { 11 };
                self.lengths_again.read(bits, place)
            };
            if length > end - out.len() {
                return Err(Broken);
            }
            back(out, start, self.far[0])?;
            // It may reach into what it copies itself.
            for _ in 0..length {
                out.push(out[out.len() - 1 - self.far[0]]);
            }
        }
        Ok(false)
    }
}

fn back(out: &[u8], start: usize, far: usize) -> Result<u8, Broken> {
    if far < out.len() - start { Ok(out[out.len() - 1 - far]) } else { Err(Broken) }
}

/// Five bytes that say how it was packed, then the data up to its own mark for the end, at most `most` bytes.
pub fn unpack(input: &[u8], most: usize) -> Result<Vec<u8>, Broken> {
    let (head, input) = input.split_at_checked(5).ok_or(Broken)?;
    let mut out = Vec::new();
    let mut bits = Bits::begin(input)?;
    let has_ended = Learned::new(Shape::read(head[0])?).unpack(&mut bits, &mut out, 0, most)?;
    if has_ended && !bits.ran_out() { Ok(out) } else { Err(Broken) }
}

/// One byte for the size of the window, then pieces that each say what they are. They have to give `size` bytes.
pub fn unpack2(input: &[u8], size: usize) -> Result<Vec<u8>, Broken> {
    let mut out = Vec::with_capacity(size);
    let mut learned: Option<Learned> = None;
    let (mut at, mut start) = (1, None);
    let number = |at: usize| input.get(at..at + 2).map(|two| usize::from(u16::from_be_bytes([two[0], two[1]]))).ok_or(Broken);
    loop {
        let kind = *input.get(at).ok_or(Broken)?;
        if kind == 0 {
            return if out.len() == size { Ok(out) } else { Err(Broken) };
        }
        let begins_anew = kind == 1 || kind >= 0xe0;
        if begins_anew {
            start = Some(out.len());
        }
        let start = start.ok_or(Broken)?;
        if kind < 0x80 {
            // As it is.
            let length = number(at + 1)? + 1;
            let piece = input.get(at + 3..at + 3 + length).ok_or(Broken)?;
            if kind > 2 || length > size - out.len() {
                return Err(Broken);
            }
            out.extend_from_slice(piece);
            at += 3 + length;
            continue;
        }
        let length = (usize::from(kind & 0x1f) << 16) + number(at + 1)? + 1;
        let packed = number(at + 3)? + 1;
        at += 5;
        match kind >> 5 & 3 {
            0 => {}
            1 => learned = Some(Learned::new(learned.as_ref().ok_or(Broken)?.shape)),
            _ => {
                learned = Some(Learned::new(Shape::read(*input.get(at).ok_or(Broken)?)?));
                at += 1;
            }
        }
        if length > size - out.len() {
            return Err(Broken);
        }
        let mut bits = Bits::begin(input.get(at..at + packed).ok_or(Broken)?)?;
        let end = out.len() + length;
        if learned.as_mut().ok_or(Broken)?.unpack(&mut bits, &mut out, start, end)? || bits.ran_out() {
            return Err(Broken);
        }
        at += packed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text() -> Vec<u8> {
        [b"pigs in mud, ".repeat(9), (0..60).collect(), b"mud in pigs, ".repeat(5)].concat()
    }

    /// [`text`], packed by another program in both ways.
    const ONE: &[u8] = &[
        93, 0, 0, 1, 0, 0, 56, 26, 73, 26, 179, 67, 211, 26, 85, 231, 24, 196, 207, 33, 232, 97, 45, 250, 192, 217, 201, 198, 103, 117, 189, 163,
        75, 212, 9, 97, 217, 167, 251, 49, 5, 167, 119, 56, 0, 93, 189, 4, 132, 161, 248, 245, 61, 242, 126, 42, 61, 57, 35, 22, 80, 164, 83, 74,
        185, 213, 52, 116, 0, 152, 8, 200, 202, 3, 53, 13, 236, 166, 108, 210, 73, 154, 40, 62, 76, 54, 169, 111, 147, 26, 246, 124, 43, 255, 254,
        146, 56, 0,
    ];
    const TWO: &[u8] = &[
        16, 224, 0, 241, 0, 87, 93, 0, 56, 26, 73, 26, 179, 67, 211, 26, 85, 231, 24, 196, 207, 33, 232, 97, 45, 250, 192, 217, 201, 198, 103, 117,
        189, 163, 75, 212, 9, 97, 217, 167, 251, 49, 5, 167, 119, 56, 0, 93, 189, 4, 132, 161, 248, 245, 61, 242, 126, 42, 61, 57, 35, 22, 80, 164,
        83, 74, 185, 213, 52, 116, 0, 152, 8, 200, 202, 3, 53, 13, 236, 166, 108, 210, 73, 154, 40, 62, 76, 54, 169, 111, 147, 24, 46, 128, 0, 0,
    ];

    #[test]
    fn unpacks_what_another_program_has_packed() {
        assert_eq!(unpack(ONE, 10_000), Ok(text()));
        assert_eq!(unpack2(TWO, text().len()), Ok(text()));
        assert_eq!(unpack2(&[0, 1, 0, 2, 7, 8, 9, 2, 0, 0, 6, 0], 4), Ok(vec![7, 8, 9, 6]), "pieces that are not packed");
    }

    #[test]
    fn broken_data_is_an_error_and_never_more() {
        assert_eq!(unpack(ONE, 20), Err(Broken));
        assert_eq!([0, 1, 9999].map(|size| unpack2(TWO, size)), [const { Err(Broken) }; 3]);
        for (packed, unpacks) in [(ONE, (|data| unpack(data, 5000)) as fn(&[u8]) -> Result<Vec<u8>, Broken>), (TWO, |data| unpack2(data, 242))] {
            for i in 0..packed.len() {
                let _ = unpacks(&packed[..i]);
                for bit in 0..8 {
                    let mut changed = packed.to_vec();
                    changed[i] ^= 1 << bit;
                    let _ = unpacks(&changed);
                }
            }
        }
    }
}
