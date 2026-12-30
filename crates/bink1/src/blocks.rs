//! Blocks of eight by eight points, and how they are made out of the rows of values.

use crate::bits::Bits;
use crate::frequencies;
use crate::tables::Tables;
use crate::values::Values;
use crate::{Error, Result};

pub type Block = [u8; 64];

/// The numbers the film has for the kinds of blocks.
pub mod kind {
    pub const SAME: i16 = 0;
    pub const LARGE: i16 = 1;
    pub const MOVED: i16 = 2;
    pub const RUNS: i16 = 3;
    pub const MOVED_WITH_CHANGES: i16 = 4;
    pub const FREQUENCIES: i16 = 5;
    pub const ONE_COLOUR: i16 = 6;
    pub const MOVED_WITH_FREQUENCIES: i16 = 7;
    pub const TWO_COLOURS: i16 = 8;
    pub const POINT_BY_POINT: i16 = 9;
}

/// A block that needs nothing of the picture before. `None` for a number that means no such block.
pub fn make(kind: i16, values: &mut Values, bits: &mut Bits, tables: &Tables) -> Result<Option<Block>> {
    Ok(Some(match kind {
        kind::RUNS => runs(values, bits, tables)?,
        kind::FREQUENCIES => {
            let mean = values.means.next()?;
            from_frequencies(mean, bits, tables, &tables.whole)
        }
        kind::ONE_COLOUR => [values.colours.next()? as u8; 64],
        kind::TWO_COLOURS => two_colours(values)?,
        kind::POINT_BY_POINT => {
            let mut block = [0; 64];
            for point in &mut block {
                *point = values.colours.next()? as u8;
            }
            block
        }
        _ => return Ok(None),
    }))
}

/// What the block that was there gets on top, if the kind asks for it. Sums go round at 256.
pub fn change(block: &mut Block, kind: i16, values: &mut Values, bits: &mut Bits, tables: &Tables) -> Result<()> {
    match kind {
        kind::MOVED_WITH_CHANGES => {
            for (&place, change) in tables.order.iter().zip(frequencies::read_changes(bits)) {
                let point = &mut block[usize::from(place)];
                *point = point.wrapping_add_signed(change);
            }
        }
        kind::MOVED_WITH_FREQUENCIES => {
            let mean = values.changed_means.next()?;
            let changes = from_frequencies(mean, bits, tables, &tables.changes);
            block.iter_mut().zip(changes).for_each(|(point, change)| *point = point.wrapping_add(change));
        }
        _ => {}
    }
    Ok(())
}

fn from_frequencies(mean: i16, bits: &mut Bits, tables: &Tables, degrees: &[[i32; 64]]) -> Block {
    let sizes = frequencies::read(bits);
    let mut in_place = [0; 64];
    for (&place, size) in tables.order.iter().zip(sizes) {
        in_place[usize::from(place)] = size;
    }
    in_place[0] = mean.into();
    frequencies::to_points(&in_place, &degrees[bits.take(4) as usize])
}

/// Along one of the ways through the block: runs of one colour, or of points that each have their own.
fn runs(values: &mut Values, bits: &mut Bits, tables: &Tables) -> Result<Block> {
    let mut block = [0; 64];
    let mut way = &tables.ways[bits.take(4) as usize][..];
    while way.len() > 1 {
        // The colour comes before the length, but only if there is one for all.
        let colour = if bits.is_set() { Some(values.colours.next()?) } else { None };
        let length = values.runs.next()? as usize + 1;
        let run = way.split_off(..length).ok_or(Error("a run of colour in the film leaves its block"))?;
        for &place in run {
            block[usize::from(place)] = colour.map_or_else(|| values.colours.next(), Ok)? as u8;
        }
    }
    if let &[last] = way {
        block[usize::from(last)] = values.colours.next()? as u8;
    }
    Ok(block)
}

fn two_colours(values: &mut Values) -> Result<Block> {
    let colours = [values.colours.next()? as u8, values.colours.next()? as u8];
    let mut block = [0; 64];
    for line in block.as_chunks_mut::<8>().0 {
        let pattern = values.patterns.next()?;
        line.iter_mut().enumerate().for_each(|(x, point)| *point = colours[usize::from(pattern >> x & 1 != 0)]);
    }
    Ok(block)
}
