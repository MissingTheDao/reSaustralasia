//! What the blocks of a picture are made of comes in nine rows of values, each with its own way of being written. Before every line of
//! blocks those rows are filled again that have run empty.

use crate::bits::Bits;
use crate::codes::Reading;
use crate::tables::Tables;
use crate::{Error, Result};

/// A row of values, and how many of them are used.
pub struct Row {
    values: Vec<i16>,
    used: usize,
    /// How many bits say the number of values that follow.
    width: u32,
    /// The film has said that nothing more comes.
    is_over: bool,
}

impl Row {
    /// For a line of `across` blocks that may each need so many values.
    fn new(across: usize, each: usize) -> Row {
        const MORE: usize = 511;
        Row { values: Vec::new(), used: 0, width: usize::BITS - (across * each + MORE).leading_zeros(), is_over: false }
    }

    pub fn next(&mut self) -> Result<i16> {
        let value = self.values.get(self.used).ok_or(Error("a picture of the film needs more values than it has"))?;
        self.used += 1;
        Ok(*value)
    }

    /// If the row is empty: how many values follow now.
    fn refill(&mut self, bits: &mut Bits) -> Option<usize> {
        if self.is_over || self.used < self.values.len() {
            return None;
        }
        self.values.clear();
        self.used = 0;
        let count = bits.take(self.width) as usize;
        self.is_over = count == 0;
        (count != 0).then_some(count)
    }

    /// Kinds of blocks: the four highest numbers mean that the last one comes several times more.
    fn fill_with_kinds(&mut self, bits: &mut Bits, reading: &Reading) {
        const FIRST_REPEAT: i16 = 12;
        const REPEATS: [usize; 4] = [4, 8, 12, 32];
        let Some(count) = self.refill(bits) else { return };
        if bits.is_set() {
            return self.values.resize(count, bits.take(4) as i16);
        }
        let mut last = 0;
        while self.values.len() < count {
            let number = reading.next(bits);
            let times = if number < FIRST_REPEAT {
                last = number;
                1
            } else {
                REPEATS[(number - FIRST_REPEAT) as usize]
            };
            self.values.resize((self.values.len() + times).min(count), last);
        }
    }

    /// Lengths of runs, or steps of a movement, which have a sign.
    fn fill(&mut self, bits: &mut Bits, reading: &Reading, has_sign: bool) {
        let Some(count) = self.refill(bits) else { return };
        let sign = |bits: &mut Bits, number: i16| if has_sign { bits.with_sign(number.into()) as i16 } else { number };
        if bits.is_set() {
            let number = bits.take(4) as i16;
            self.values.resize(count, sign(bits, number));
        } else {
            self.values.extend((0..count).map(|_| {
                let number = reading.next(bits);
                sign(bits, number)
            }));
        }
    }

    /// Eight points in two colours, one bit for each.
    fn fill_with_patterns(&mut self, bits: &mut Bits, reading: &Reading) {
        let Some(count) = self.refill(bits) else { return };
        self.values.extend((0..count).map(|_| reading.next(bits) | reading.next(bits) << 4));
    }

    /// The mean of a block: each as the difference to the one before, eight with the same number of bits.
    fn fill_with_means(&mut self, bits: &mut Bits, has_sign: bool) {
        const WIDTH: u32 = 11;
        const TOGETHER: usize = 8;
        let Some(count) = self.refill(bits) else { return };
        let mut mean = if has_sign {
            let size = bits.take(WIDTH - 1) as i32;
            bits.with_sign(size)
        } else {
            bits.take(WIDTH) as i32
        };
        self.values.push(mean as i16);
        while self.values.len() < count {
            let width = bits.take(4);
            for _ in 0..TOGETHER.min(count - self.values.len()) {
                let step = bits.take(width) as i32;
                mean += bits.with_sign(step);
                self.values.push(mean as i16);
            }
        }
    }
}

/// Everything the blocks of one plane need.
pub struct Values<'t> {
    pub kinds: Row,
    /// What the large blocks are made of.
    pub large_kinds: Row,
    pub colours: Row,
    pub patterns: Row,
    pub across: Row,
    pub down: Row,
    pub means: Row,
    /// The same for blocks that change what was there.
    pub changed_means: Row,
    pub runs: Row,
    read: Readings<'t>,
    /// The upper half of the last colour: each has a code of its own for the next.
    last_upper: usize,
}

struct Readings<'t> {
    kinds: Reading<'t>,
    large_kinds: Reading<'t>,
    upper: Vec<Reading<'t>>,
    lower: Reading<'t>,
    patterns: Reading<'t>,
    across: Reading<'t>,
    down: Reading<'t>,
    runs: Reading<'t>,
}

impl<'t> Values<'t> {
    pub fn begin(bits: &mut Bits, tables: &'t Tables, blocks: usize) -> Values<'t> {
        let mut read = || Reading::read(bits, tables);
        let read = Readings {
            kinds: read(),
            large_kinds: read(),
            upper: (0..16).map(|_| read()).collect(),
            lower: read(),
            patterns: read(),
            across: read(),
            down: read(),
            runs: read(),
        };
        let row = |each| Row::new(blocks, each);
        Values {
            kinds: row(1),
            large_kinds: Row::new(blocks / 2, 1),
            colours: row(64),
            patterns: row(8),
            across: row(1),
            down: row(1),
            means: row(1),
            changed_means: row(1),
            runs: row(48),
            read,
            last_upper: 0,
        }
    }

    pub fn refill(&mut self, bits: &mut Bits) {
        self.kinds.fill_with_kinds(bits, &self.read.kinds);
        self.large_kinds.fill_with_kinds(bits, &self.read.large_kinds);
        self.fill_with_colours(bits);
        self.patterns.fill_with_patterns(bits, &self.read.patterns);
        self.across.fill(bits, &self.read.across, true);
        self.down.fill(bits, &self.read.down, true);
        self.means.fill_with_means(bits, false);
        self.changed_means.fill_with_means(bits, true);
        self.runs.fill(bits, &self.read.runs, false);
    }

    fn fill_with_colours(&mut self, bits: &mut Bits) {
        const MIDDLE: i16 = 0x80;
        let Some(count) = self.colours.refill(bits) else { return };
        let is_one_colour = bits.is_set();
        for _ in 0..if is_one_colour { 1 } else { count } {
            let upper = self.read.upper[self.last_upper].next(bits);
            self.last_upper = upper as usize;
            let size = (upper & 7) << 4 | self.read.lower.next(bits);
            self.colours.values.push(if upper & 8 != 0 { MIDDLE - size } else { MIDDLE + size });
        }
        self.colours.values.resize(count, self.colours.values[0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes::tests::Written;

    #[test]
    fn means_go_on_from_each_other() {
        let mut written = Written::default();
        // Eleven values: -5, then eight that rise by 1, then two without a step.
        written.put(11, 9).put(5, 10).put(1, 1).put(1, 4);
        (0..8).for_each(|_| _ = written.put(1, 1).put(0, 1));
        written.put(0, 4);
        let bytes = written.bytes();
        let mut row = Row::new(0, 1);
        row.fill_with_means(&mut Bits::new(&bytes), true);
        assert_eq!(row.values, [-5, -4, -3, -2, -1, 0, 1, 2, 3, 3, 3]);
    }

    #[test]
    fn a_row_that_is_over_is_not_filled_again() {
        let bytes = [0, 0, 0xff, 0xff];
        let (mut row, mut bits) = (Row::new(1, 1), Bits::new(&bytes));
        assert_eq!((row.refill(&mut bits), row.refill(&mut bits)), (None, None));
        assert_eq!(row.width, 10);
        assert_eq!(bits.take(6), 0);
        assert!(row.next().is_err());
    }
}
