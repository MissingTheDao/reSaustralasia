//! The painted ground: one tile of the original, drawn anew with grass, sand, stones, boards and mud. Nothing here is a finished picture;
//! everything comes from the player's own tiles, by plain arithmetic per point and small windows.
//!
//! In: the 48 x 48 points around a tile as it lies. Out: the tile with a rim of 4 points, `s` times as fine. All lengths are in points of the
//! original. Slopes are counted in eighths of a point, whatever `s` is. Chance comes from a counter, so the same input always gives the same
//! output, on any number of threads. Light comes from the left above. The reference in Python is `tools/cell.py`; the names are the same.

#![allow(clippy::too_many_arguments, clippy::chunks_exact_to_as_chunks, clippy::needless_range_loop, clippy::useless_vec, reason = "it stays close to its reference in Python")]

mod chance;
mod fields;
mod ground;
mod small;
mod strokes;

pub use ground::{Around, Style};

/// Points of a tile, of what is taken into account beside it, and of both together.
pub const N: usize = 32;
pub const PD: usize = 8;
pub const M: usize = N + 2 * PD;
/// What goes on around a painted tile, in points.
pub const RIM: usize = 4;

/// A colour; the fourth number is not used and keeps them in step with the processor.
pub(crate) type Colour = [f32; 4];

/// Paints tiles at one size. It keeps the fields that all tiles share; it can be used by many threads at once.
pub struct Painter {
    /// How many points of ours one of the original becomes, 4 or 8.
    pub(crate) s: usize,
    pub(crate) fields: fields::Fields,
    pub(crate) enlarge: small::Enlarge,
}

impl Painter {
    pub fn new(s: usize) -> Painter {
        assert!(s == 4 || s == 8);
        Painter { s, fields: fields::Fields::new(s), enlarge: small::Enlarge::new(s) }
    }

    /// The side of a painted tile with its rim.
    pub fn cell(&self) -> usize {
        (N + 2 * RIM) * self.s
    }

    /// The side of everything that is drawn, rim and neighbours.
    pub(crate) fn c(&self) -> usize {
        M * self.s
    }
}
