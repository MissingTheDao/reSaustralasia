//! The finer parts of a block: frequencies, or small changes, written bit by bit from the highest down, and the way from frequencies
//! to points.

use crate::bits::Bits;

#[derive(Debug, Clone, Copy)]
enum Group {
    /// Four, and sixteen that follow them.
    Twenty,
    Sixteen,
    Four,
    One,
}

/// Groups of places of which nothing is known yet. Each time round the film says for every group whether something in it begins now;
/// then it falls apart into smaller ones.
struct Unknown {
    groups: [Option<(u8, Group)>; Unknown::ROOM],
    first: usize,
    behind: usize,
}

impl Unknown {
    /// Each of 64 places can come alone to the front once, and nine groups of four to the end.
    const ROOM: usize = 64 + 16;

    fn new(at_first: &[(u8, Group)]) -> Unknown {
        let mut groups = [None; Unknown::ROOM];
        for (place, &group) in groups[64..].iter_mut().zip(at_first) {
            *place = Some(group);
        }
        Unknown { groups, first: 64, behind: 64 + at_first.len() }
    }

    /// Goes round once. `begins` is told each place where something begins; if it answers no, nothing more is read.
    fn go_round(&mut self, bits: &mut Bits, mut begins: impl FnMut(&mut Bits, usize) -> bool) -> bool {
        let mut at = self.first;
        while at < self.behind {
            let Some((place, group)) = self.groups[at].filter(|_| bits.is_set()) else {
                at += 1;
                continue;
            };
            let goes_on = match group {
                Group::Twenty => {
                    self.groups[at] = Some((place + 4, Group::Sixteen));
                    self.open(bits, place, &mut begins)
                }
                Group::Sixteen => {
                    self.groups[at] = Some((place, Group::Four));
                    for next in 1..4 {
                        self.groups[self.behind] = Some((place + 4 * next, Group::Four));
                        self.behind += 1;
                    }
                    true
                }
                Group::Four => {
                    self.groups[at] = None;
                    at += 1;
                    self.open(bits, place, &mut begins)
                }
                Group::One => {
                    self.groups[at] = None;
                    at += 1;
                    begins(bits, place.into())
                }
            };
            if !goes_on {
                return false;
            }
        }
        true
    }

    /// Four places: each begins now, or waits alone at the front for the next time round.
    fn open(&mut self, bits: &mut Bits, from: u8, begins: &mut impl FnMut(&mut Bits, usize) -> bool) -> bool {
        (from..from + 4).all(|place| {
            if !bits.is_set() {
                return begins(bits, place.into());
            }
            self.first -= 1;
            self.groups[self.first] = Some((place, Group::One));
            true
        })
    }
}

/// All frequencies but the lowest one, which stays 0 here.
pub fn read(bits: &mut Bits) -> [i32; 64] {
    use Group::{One, Twenty};
    let mut sizes = [0; 64];
    let mut unknown = Unknown::new(&[(4, Twenty), (24, Twenty), (44, Twenty), (1, One), (2, One), (3, One)]);
    for lower in (0..bits.take(4)).rev() {
        unknown.go_round(bits, |bits, place| {
            let size = 1 << lower | bits.take(lower) as i32;
            sizes[place] = bits.with_sign(size);
            true
        });
    }
    sizes
}

/// Small changes for points. They come nearer to what they shall be each time round, until so many steps were made.
pub fn read_changes(bits: &mut Bits) -> [i8; 64] {
    use Group::{Four, Twenty};
    let mut changes = [0i8; 64];
    let mut steps = bits.take(7) + 1;
    let mut begun = Vec::with_capacity(64);
    let mut unknown = Unknown::new(&[(4, Twenty), (24, Twenty), (44, Twenty), (0, Four)]);
    let rounds = bits.take(3);
    // The highest size does not fit and is below zero, as in the original.
    let sizes = (0..=rounds).scan((1u8 << rounds) as i8, |size, _| Some(std::mem::replace(size, *size >> 1)));
    for size in sizes {
        for &place in &begun {
            if bits.is_set() {
                let change: &mut i8 = &mut changes[place];
                *change = if *change < 0 { change.wrapping_sub(size) } else { change.wrapping_add(size) };
                steps -= 1;
                if steps == 0 {
                    return changes;
                }
            }
        }
        let goes_on = unknown.go_round(bits, |bits, place| {
            begun.push(place);
            changes[place] = if bits.is_set() { size.wrapping_neg() } else { size };
            steps -= 1;
            steps != 0
        });
        if !goes_on {
            break;
        }
    }
    changes
}

/// From frequencies, multiplied with their factors, to points. Whole numbers are cut off, not rounded, and a point that is too bright
/// or too dark comes out on the other side: the films are made so that this does not happen.
pub fn to_points(frequencies: &[i32; 64], factors: &[i32; 64]) -> [u8; 64] {
    let mut between = [0; 64];
    for column in 0..8 {
        let line = turn(std::array::from_fn(|row| {
            let at = row * 8 + column;
            frequencies[at].wrapping_mul(factors[at]) >> FRACTION
        }));
        (0..8).for_each(|row| between[row * 8 + column] = line[row]);
    }
    let mut points = [0; 64];
    for (points, line) in points.as_chunks_mut::<8>().0.iter_mut().zip(between.as_chunks::<8>().0) {
        points.iter_mut().zip(turn(*line)).for_each(|(point, sum)| *point = (sum.wrapping_add(0x7f) >> 8) as u8);
    }
    points
}

const FRACTION: u32 = 11;

/// The inverse cosine transform of eight numbers, in the way of Arai, Agui and Nakajima: the factors hold the rest of it.
fn turn(from: [i32; 8]) -> [i32; 8] {
    /// The square root of 2, twice the cosine of 22.5 degrees, and their like, as whole numbers with this fraction.
    const ROOT: i32 = 2896;
    const COSINE: i32 = 3784;
    const SUM: i32 = 5352;
    const DIFFERENCE: i32 = 2217;
    let times = |number: i32, factor: i32| number.wrapping_mul(factor) >> FRACTION;
    let both = |a: i32, b: i32| (a.wrapping_add(b), a.wrapping_sub(b));

    let (sum_04, difference_04) = both(from[0], from[4]);
    let (sum_26, difference_26) = both(from[2], from[6]);
    let rest = times(difference_26, ROOT).wrapping_sub(sum_26);
    let (even_0, even_3) = both(sum_04, sum_26);
    let (even_1, even_2) = both(difference_04, rest);

    let (sum_53, difference_53) = both(from[5], from[3]);
    let (sum_17, difference_17) = both(from[1], from[7]);
    let shared = times(difference_17.wrapping_add(difference_53), COSINE);
    let odd_0 = sum_17.wrapping_add(sum_53);
    let odd_1 = times(difference_53, -SUM).wrapping_sub(odd_0).wrapping_add(shared);
    let odd_2 = times(sum_17.wrapping_sub(sum_53), ROOT).wrapping_sub(odd_1);
    let odd_3 = times(difference_17, DIFFERENCE).wrapping_sub(shared).wrapping_add(odd_2);

    let ((p0, p7), (p1, p6)) = (both(even_0, odd_0), both(even_1, odd_1));
    let ((p2, p5), (p4, p3)) = (both(even_2, odd_2), both(even_3, odd_3));
    [p0, p1, p2, p3, p4, p5, p6, p7]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes::tests::Written;

    #[test]
    fn a_block_of_one_colour() {
        let mut frequencies = [0; 64];
        frequencies[0] = 1000;
        assert_eq!(to_points(&frequencies, &[1 << FRACTION; 64]), [4; 64]);
        frequencies[0] = 65_536 + 1000;
        assert_eq!(to_points(&frequencies, &[1 << FRACTION; 64]), [4; 64]);
    }

    #[test]
    fn frequencies_begin_one_by_one() {
        let bytes = Written::default().put(1, 4).put(0, 3).put(1, 1).put(1, 1).put(0, 2).bytes();
        let sizes = read(&mut Bits::new(&bytes));
        assert_eq!((sizes[1], sizes.iter().filter(|&&size| size != 0).count()), (-1, 1));
        assert_eq!(read(&mut Bits::new(&[0])), [0; 64]);
    }

    #[test]
    fn nothing_that_can_be_written_goes_beyond_a_block() {
        // Every group opens and every place waits: as many groups as there can be.
        for bytes in [[0xff; 200], [0x55; 200], [0xdb; 200], [0x7f; 200]] {
            read(&mut Bits::new(&bytes));
            read_changes(&mut Bits::new(&bytes));
        }
    }
}
