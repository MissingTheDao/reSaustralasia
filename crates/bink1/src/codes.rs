//! Numbers from 0 to 15 written so that the common ones are short. A film says for each row of values which code it takes and what
//! the sixteen codes stand for, the shortest first.

use crate::bits::Bits;
use crate::tables::{Code, Tables};

pub struct Reading<'t> {
    code: &'t Code,
    meaning: [u8; 16],
}

impl<'t> Reading<'t> {
    pub fn read(bits: &mut Bits, tables: &'t Tables) -> Reading<'t> {
        let kind = bits.take(4) as usize;
        let in_order = std::array::from_fn(|i| i as u8);
        let meaning = match kind {
            0 => in_order,
            _ if bits.is_set() => named_first(bits),
            _ => merged(bits, in_order),
        };
        Reading { code: &tables.codes[kind], meaning }
    }

    pub fn next(&self, bits: &mut Bits) -> i16 {
        let (length, which) = self.code.look_up(bits.peek(self.code.width));
        bits.skip(length);
        self.meaning[which].into()
    }
}

/// Up to eight are named, the others follow in their order.
fn named_first(bits: &mut Bits) -> [u8; 16] {
    let mut meaning = [0; 16];
    let count = bits.take(3) as usize + 1;
    meaning[..count].fill_with(|| bits.take(4) as u8);
    let named = meaning;
    let others = (0..16).filter(|number| !named[..count].contains(number));
    // A damaged film may name one twice; then some stay 0.
    meaning[count..].iter_mut().zip(others).for_each(|(place, number)| *place = number);
    meaning
}

/// Runs of one, two, four and eight are merged two by two, as far as the film says: a bit for each number tells from which run it comes.
fn merged(bits: &mut Bits, mut numbers: [u8; 16]) -> [u8; 16] {
    let last = bits.take(2);
    for length in (0..=last).map(|pass| 1 << pass) {
        for pair in numbers.chunks_exact_mut(2 * length) {
            let before = pair.to_vec();
            let (mut first, mut second) = before.split_at(length);
            for place in pair {
                let run = if second.is_empty() || !first.is_empty() && !bits.is_set() { &mut first } else { &mut second };
                *place = run[0];
                *run = &run[1..];
            }
        }
    }
    numbers
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Writes bits as they are read.
    #[derive(Default)]
    pub struct Written(pub Vec<bool>);

    impl Written {
        pub fn put(&mut self, number: u32, count: u32) -> &mut Self {
            self.0.extend((0..count).map(|i| number >> i & 1 != 0));
            self
        }
        pub fn bytes(&self) -> Vec<u8> {
            self.0.chunks(8).map(|byte| byte.iter().rev().fold(0, |sum, &bit| sum << 1 | u8::from(bit))).collect()
        }
    }

    fn meaning(written: &Written, left: usize) -> [u8; 16] {
        let (bytes, tables) = (written.bytes(), Tables::plain());
        let mut bits = Bits::new(&bytes);
        let read = Reading::read(&mut bits, &tables);
        bits.skip(left as u32);
        assert!(!bits.ran_out(), "more bits were read than there are");
        bits.skip(8);
        assert!(bits.ran_out(), "bits are left over");
        read.meaning
    }

    #[test]
    fn some_are_named_first() {
        let mut written = Written::default();
        written.put(5, 4).put(1, 1).put(2, 3).put(9, 4).put(1, 4).put(7, 4);
        assert_eq!(meaning(&written, 0), [9, 1, 7, 0, 2, 3, 4, 5, 6, 8, 10, 11, 12, 13, 14, 15]);
    }

    #[test]
    fn or_runs_are_merged() {
        // Only pairs, of which the second and third are turned round.
        let mut written = Written::default();
        written.put(3, 4).put(0, 1).put(0, 2).put(0b110, 8);
        assert_eq!(meaning(&written, 0)[..8], [0, 1, 3, 2, 5, 4, 6, 7]);
        // No pair is turned round, but the first two pairs change places: two bits are enough.
        let mut written = Written::default();
        written.put(3, 4).put(0, 1).put(1, 2).put(0, 8).put(0b11, 2).put(0, 6);
        assert_eq!(meaning(&written, 0)[..8], [2, 3, 0, 1, 4, 5, 6, 7]);
    }
}
