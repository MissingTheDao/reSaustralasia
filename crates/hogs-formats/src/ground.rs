//! The ground of a map and the skies (`.PMG`): blocks of 4 x 4 tiles. A map has 16 x 16 blocks, a sky 16 x 4.

use crate::{Error, Reader, Result};

/// Tiles along one side of a block.
pub const BLOCK_TILES: usize = 4;
/// Corners along one side of a block. Neighbours have their common corners twice.
pub const BLOCK_CORNERS: usize = 5;
/// Length of a block's side in the units of the world.
pub const BLOCK_SIDE: i16 = 0x800;

const BLOCKS_WIDE: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ground {
    /// Row by row, 16 to a row, the row with the largest `z` first.
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub x: i16,
    pub z: i16,
    /// A height the file gives for the whole block. What the game does with it is not known yet.
    pub height: i16,
    /// The fourth number beside it, zero in nearly all blocks. Not known either.
    pub extra: i16,
    pub corners: [Corner; BLOCK_CORNERS * BLOCK_CORNERS],
    pub tiles: [Tile; BLOCK_TILES * BLOCK_TILES],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Corner {
    pub height: i16,
    pub light: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tile {
    /// What one walks on, 0 to 11.
    pub kind: u8,
    /// The three bits above the kind: 0x20, 0x40, 0x80.
    pub marks: u8,
    /// The byte above, 0 to 8.
    pub upper: u8,
    pub texture: u8,
    /// How the texture lies: 0 to 7, turned and mirrored.
    pub turn: u8,
}

/// Kinds of ground that appear in the files.
pub const KINDS: std::ops::RangeInclusive<u8> = 0..=11;

impl Ground {
    /// `rows` is 16 for a map and 4 for a sky.
    pub fn read(bytes: &[u8], rows: usize) -> Result<Self> {
        let mut r = Reader::new(bytes);
        let mut blocks = Vec::new();
        for i in 0..rows * BLOCKS_WIDE {
            blocks.push(Block::read(&mut r, i % BLOCKS_WIDE, rows as i32 / 2 - 1 - (i / BLOCKS_WIDE) as i32)?);
        }
        r.end()?;
        Ok(Ground { blocks })
    }
}

impl Block {
    fn read(r: &mut Reader, column: usize, row: i32) -> Result<Self> {
        let start = r.at();
        let (x, height, z, extra) = (r.i16()?, r.i16()?, r.i16()?, r.i16()?);
        let side = i32::from(BLOCK_SIDE);
        if (i32::from(x), i32::from(z)) != (column as i32 * side - 0x4000, row * side) {
            return Err(Error::new(start, format!("block of column {column}, row {row} at {x}, {z}")));
        }
        let mut corners = [Corner::default(); BLOCK_CORNERS * BLOCK_CORNERS];
        for corner in &mut corners {
            *corner = Corner { height: r.i16()?, light: r.u8()? };
            r.zeros(1)?;
        }
        r.zeros(4)?;
        let mut tiles = [Tile::default(); BLOCK_TILES * BLOCK_TILES];
        for tile in &mut tiles {
            r.zeros(6)?;
            let start = r.at();
            let (kind, upper) = (r.u8()?, r.u8()?);
            r.zeros(2)?;
            let (turn, texture) = (r.u8()?, r.u8()?);
            r.zeros(4)?;
            *tile = Tile { kind: kind & 0x1f, marks: kind & 0xe0, upper, texture, turn };
            if !KINDS.contains(&tile.kind) || upper > 8 || turn > 7 {
                return Err(Error::new(start, format!("unknown {tile:?}")));
            }
        }
        Ok(Block { x, z, height, extra, corners, tiles })
    }
}
