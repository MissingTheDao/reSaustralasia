//! Numbers of any length in bits, the lowest bit first.

/// Behind the end there are only zeros, so that a damaged film ends in an error and not in a crash: ask [`Bits::ran_out`].
#[derive(Debug, Clone)]
pub struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Bits<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Bits { bytes, at: 0 }
    }

    /// The next bits, at least 57 of them, without going on.
    fn ahead(&self) -> u64 {
        let rest = self.bytes.get(self.at / 8..).unwrap_or_default();
        let word = match rest.first_chunk() {
            Some(eight) => u64::from_le_bytes(*eight),
            None => rest.iter().rev().fold(0, |word, &byte| word << 8 | u64::from(byte)),
        };
        word >> (self.at % 8)
    }

    pub fn peek(&self, count: u32) -> u32 {
        (self.ahead() & ((1 << count) - 1)) as u32
    }

    pub fn skip(&mut self, count: u32) {
        self.at += count as usize;
    }

    /// Up to 32 bits.
    pub fn take(&mut self, count: u32) -> u32 {
        let number = self.peek(count);
        self.skip(count);
        number
    }

    pub fn is_set(&mut self) -> bool {
        self.take(1) == 1
    }

    /// The number, or the same below zero if the next bit says so. Zero has no such bit.
    pub fn with_sign(&mut self, number: i32) -> i32 {
        if number != 0 && self.is_set() { -number } else { number }
    }

    /// On to the next whole word of four bytes.
    pub fn align(&mut self) {
        self.at = self.at.next_multiple_of(32);
    }

    pub fn ran_out(&self) -> bool {
        self.at > self.bytes.len() * 8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lowest_bit_comes_first() {
        let mut bits = Bits::new(&[0b1010_0110, 0xff, 1]);
        assert_eq!((bits.take(3), bits.peek(5), bits.take(5), bits.take(9)), (6, 20, 20, 0x1ff));
        assert_eq!(bits.with_sign(0), 0);
        bits.align();
        assert!(bits.ran_out());
        assert_eq!(bits.take(32), 0);
    }
}
