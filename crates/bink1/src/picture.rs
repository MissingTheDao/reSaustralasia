//! The pictures of a film, one after the other. Each consists of a plane of brightness and two of colour with half as many points in
//! both directions, and is made out of the one before.

use crate::bits::Bits;
use crate::blocks::{self, kind, Block};
use crate::tables::Tables;
use crate::values::Values;
use crate::{Error, Result};

/// Where a plane lies among the points of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Plane {
    first: usize,
    /// Points from one line to the next.
    line: usize,
    /// How many blocks it has.
    across: usize,
    down: usize,
}

pub struct Decoder {
    tables: Tables,
    size: (usize, usize),
    planes: [Plane; 3],
    /// All planes one behind the other: a movement may reach from one into the next.
    points: Vec<u8>,
    /// The picture before the last one.
    before: Vec<u8>,
    /// For each field of 16 x 16 points of the picture, line by line: the last frame has changed something there.
    changed: Vec<bool>,
}

/// Points of a block's side, and how many of them a line of fields has.
const SIDE: usize = 8;
const FIELD: usize = 16;

impl Decoder {
    pub fn new(size: (usize, usize), tables: Tables) -> Decoder {
        let blocks_of_colour = |length: usize| length.div_ceil(2).div_ceil(SIDE);
        let (across, down) = (blocks_of_colour(size.0), blocks_of_colour(size.1));
        let (line, of_colour) = (across * FIELD, across * SIDE * down * SIDE);
        let colour = |first| Plane { first, line: line / 2, across, down };
        let brightness = Plane { first: 0, line, across: size.0.div_ceil(SIDE), down: size.1.div_ceil(SIDE) };
        let points = vec![0; 6 * of_colour];
        Decoder {
            tables,
            size,
            planes: [brightness, colour(4 * of_colour), colour(5 * of_colour)],
            before: points.clone(),
            points,
            changed: vec![false; across * down],
        }
    }

    pub fn size(&self) -> (usize, usize) {
        self.size
    }

    /// Makes the next picture out of the part of a frame that is meant for it.
    pub fn decode(&mut self, frame: &[u8]) -> Result<()> {
        std::mem::swap(&mut self.points, &mut self.before);
        self.changed.fill(false);
        let mut bits = Bits::new(frame);
        for plane in self.planes {
            bits.align();
            self.decode_plane(&mut bits, plane)?;
        }
        Ok(())
    }

    fn decode_plane(&mut self, bits: &mut Bits, plane: Plane) -> Result<()> {
        let tables = &self.tables;
        let mut values = Values::begin(bits, tables, plane.across);
        // The original counts the fields of the planes of colour as if they had half as many in a line. So below the first line it
        // marks others than those that have changed.
        let fields_in_line = plane.line / FIELD;
        let is_brightness = plane.first == 0;
        for down in 0..plane.down {
            values.refill(bits);
            let mut across = 0;
            while across < plane.across {
                let at = plane.first + (down * plane.line + across) * SIDE;
                let kind = values.kinds.next()?;
                let is_large = kind == kind::LARGE;
                if (kind::LARGE..=kind::POINT_BY_POINT).contains(&kind) {
                    for block in across..=across + usize::from(is_large) {
                        let field = down / 2 * fields_in_line + if is_brightness { block / 2 } else { block };
                        if let Some(is_changed) = self.changed.get_mut(field) {
                            *is_changed = true;
                        }
                    }
                }
                if is_large {
                    // It is told of twice, but stands only in the upper line.
                    if down % 2 == 0 {
                        let kind = values.large_kinds.next()?;
                        if let Some(block) = blocks::make(kind, &mut values, bits, tables)? {
                            put_large(&mut self.points, at, plane.line, &block)?;
                        }
                    }
                } else if let Some(block) = blocks::make(kind, &mut values, bits, tables)? {
                    put(&mut self.points, at, plane.line, &block)?;
                } else if matches!(kind, kind::SAME | kind::MOVED | kind::MOVED_WITH_CHANGES | kind::MOVED_WITH_FREQUENCIES) {
                    let step = if kind == kind::SAME { 0 } else {
                        let (x, y) = (values.across.next()?, values.down.next()?);
                        isize::from(x) + isize::from(y) * plane.line as isize
                    };
                    let mut block = take(&self.before, at.checked_add_signed(step), plane.line)?;
                    blocks::change(&mut block, kind, &mut values, bits, tables)?;
                    put(&mut self.points, at, plane.line, &block)?;
                }
                across += if is_large { 2 } else { 1 };
            }
            if bits.ran_out() {
                return Err(Error("a picture of the film ends too early"));
            }
        }
        Ok(())
    }

    /// Whether the last frame has changed something in a field of 16 x 16 points. See [`crate::colour::Surface`].
    pub(crate) fn has_changed(&self, [x, y]: [usize; 2]) -> bool {
        self.changed[y * (self.planes[0].line / FIELD) + x]
    }

    /// Brightness and both colours of a point.
    pub(crate) fn point(&self, [x, y]: [usize; 2]) -> [u8; 3] {
        let [brightness, first, second] = self.planes;
        let of_colour = |plane: Plane| self.points[plane.first + y / 2 * plane.line + x / 2];
        [self.points[y * brightness.line + x], of_colour(first), of_colour(second)]
    }
}

fn put(points: &mut [u8], at: usize, line: usize, block: &Block) -> Result<()> {
    put_with(points, at, line, SIDE, |x, y| block[y * SIDE + x])
}

/// Each point four times.
fn put_large(points: &mut [u8], at: usize, line: usize, block: &Block) -> Result<()> {
    put_with(points, at, line, 2 * SIDE, |x, y| block[y / 2 * SIDE + x / 2])
}

fn put_with(points: &mut [u8], at: usize, line: usize, side: usize, point: impl Fn(usize, usize) -> u8) -> Result<()> {
    if at + (side - 1) * line + side > points.len() {
        return Err(Error("a block of the film lies outside its picture"));
    }
    for (y, to) in points[at..].chunks_mut(line).take(side).enumerate() {
        to[..side].iter_mut().enumerate().for_each(|(x, to)| *to = point(x, y));
    }
    Ok(())
}

fn take(points: &[u8], at: Option<usize>, line: usize) -> Result<Block> {
    const OUTSIDE: Error = Error("a movement of the film comes from outside its picture");
    let from = at.and_then(|at| points.get(at..)).filter(|from| from.len() >= (SIDE - 1) * line + SIDE).ok_or(OUTSIDE)?;
    let mut block = [0; 64];
    for (to, from) in block.as_chunks_mut::<SIDE>().0.iter_mut().zip(from.chunks(line)) {
        to.copy_from_slice(&from[..SIDE]);
    }
    Ok(block)
}
