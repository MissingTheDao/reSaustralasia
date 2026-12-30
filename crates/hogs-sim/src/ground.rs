//! The ground as the battle asks for it: heights, and what a tile is made of.

/// Tiles along one side of a map.
pub const SIDE: usize = 64;
/// Length of a tile's side.
pub const TILE: i32 = 0x200;
/// How far things get from the middle.
const EDGE: i16 = 0x3dff;

#[derive(Debug, Clone, PartialEq)]
pub struct Ground {
    /// The corner of every tile with the smallest `x` and the largest `z`, in half units, the row with the largest `z` first.
    pub heights: Vec<i16>,
    pub tiles: Vec<Tile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tile {
    /// What one walks on, 0 to 11.
    pub kind: u8,
    /// There may be water: then the picture of the tile decides.
    pub water: bool,
    /// A mine is buried there, and whether it is a big one.
    pub mine: Option<bool>,
    /// Part of the tile is a wall one cannot stand on.
    pub wall: Option<Wall>,
    /// What it looks like: the number of its picture in the upper byte, how that lies in the lower one.
    pub picture: u16,
}

/// Which part of a tile is wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wall {
    All,
    LowZ,
    LowX,
    HighZ,
    HighX,
    Corner(Corner),
}

/// The triangle that is wall, by the corner it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    HighXLowZ,
    LowXLowZ,
    LowXHighZ,
    HighXHighZ,
}

/// Grip and bounce of the kinds of ground, in 4096ths.
const SURFACES: [[u16; 2]; 12] = [
    [1638, 1638], [2048, 1638], [2457, 1802], [2048, 1802], [3686, 409], [2457, 1802],
    [2457, 1802], [2457, 409], [409, 819], [819, 819], [2457, 409], [3686, 409],
];

fn tile_index(x: i16, z: i16) -> usize {
    let along = |v: i16| ((i32::from(v) + 0x4000) >> 9 & 0x3f) as usize;
    (SIDE - 1 - along(z)) * SIDE + along(x)
}

impl Ground {
    /// Height of the ground. Outside of the map the edge counts.
    pub fn height(&self, x: i16, z: i16) -> i32 {
        let (x, z) = (x.clamp(-EDGE, EDGE), z.clamp(-EDGE, EDGE));
        // Rows run against `z`.
        let (x, down) = (i32::from(x) + 0x4000, -i32::from(z) + 0x4000);
        let corner = (down >> 9) as usize * SIDE + (x >> 9) as usize;
        let at = |i: usize| i32::from(self.heights[corner + i]);
        let (x, down) = (x & 0x1ff, down & 0x1ff);
        // Two triangles, each with a corner where two of its sides meet at a right angle.
        let half = if down < TILE - x {
            (((at(1) - at(0)) * x) >> 9) + at(0) + (((at(SIDE) - at(0)) * down) >> 9)
        } else {
            let far = at(SIDE + 1);
            (((at(SIDE) - far) * (TILE - x)) >> 9) + far + (((at(1) - far) * (TILE - down)) >> 9)
        };
        half * 2
    }

    pub fn tile(&self, x: i16, z: i16) -> Tile {
        self.tiles[tile_index(x, z)]
    }

    pub fn tile_mut(&mut self, x: i16, z: i16) -> &mut Tile {
        &mut self.tiles[tile_index(x, z)]
    }

    pub fn is_wall(&self, x: i16, z: i16) -> bool {
        if !(-0x4000..0x4000).contains(&x) || !(-0x4000..0x4000).contains(&z) {
            return false;
        }
        let Some(wall) = self.tile(x, z).wall else { return false };
        let (z, from_right) = (i32::from(z) & 0x1ff, TILE - (i32::from(x) & 0x1ff));
        match wall {
            Wall::All => true,
            Wall::LowZ => z < 0x100,
            Wall::LowX => from_right > 0x100,
            Wall::HighZ => z > 0x100,
            Wall::HighX => from_right < 0x100,
            Wall::Corner(Corner::HighXLowZ) => z + from_right < TILE,
            Wall::Corner(Corner::LowXLowZ) => z < from_right,
            Wall::Corner(Corner::LowXHighZ) => z + from_right > TILE,
            Wall::Corner(Corner::HighXHighZ) => from_right < z,
        }
    }

    /// Grip and bounce a body gets from the ground at a place. `on_foot`: walls count, and hold nothing.
    pub fn surface(&self, x: i16, z: i16, on_foot: bool) -> [f32; 2] {
        if on_foot && self.is_wall(x, z) {
            return [0.01, 0.99];
        }
        SURFACES[usize::from(self.tile(x, z).kind)].map(|v| f32::from(v) * (1.0 / 4096.0))
    }
}
