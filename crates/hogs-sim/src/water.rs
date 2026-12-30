//! Water is where the picture of the ground has a hole: the sea lies below it. A tile only says that there may be some.

use crate::ground::Tile;
use hogs_formats::texture::Texture;

/// Length of a tile, and what one point of its picture covers.
const TILE: i32 = 0x200;
const POINT: i32 = TILE / SIDE;
const SIDE: i32 = 32;

/// Where one picture of the ground lets the water through.
#[derive(Debug, Clone, PartialEq)]
enum Holes {
    None,
    All,
    /// A bit for every point, row by row.
    Some(Box<[u32; SIDE as usize]>),
}

/// The holes in all pictures of a map's ground.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Water {
    pictures: Vec<Holes>,
}

impl Water {
    pub fn of(textures: &[Texture]) -> Water {
        Water { pictures: textures.iter().map(holes).collect() }
    }

    /// For comparisons: every tile that may have water is full of it.
    pub fn everywhere() -> Water {
        Water { pictures: vec![Holes::All; 256] }
    }

    /// Whether there is nothing but water at a place and just around it.
    pub fn is_at(&self, tile: &Tile, x: i16, z: i16) -> bool {
        /// The point itself and eight around it.
        const LOOK: [[i32; 2]; 9] = [[0, 0], [0, -4], [3, -3], [4, 0], [3, 3], [0, 4], [-3, 3], [-4, 0], [-3, -3]];
        let holes = match self.pictures.get(usize::from(tile.picture >> 8)) {
            None | Some(Holes::None) => return false,
            Some(Holes::All) => return true,
            Some(Holes::Some(holes)) => holes,
        };
        let [u, v] = on_picture(tile.picture as u8, x, z);
        LOOK.iter().all(|[du, dv]| {
            let (u, v) = ((u / POINT + du).clamp(0, SIDE), (v / POINT + dv).clamp(0, SIDE));
            // The pictures lie side by side with a gap of one point, and the gap is empty.
            u == SIDE || v == SIDE || holes[v as usize] >> u & 1 != 0
        })
    }
}

fn holes(texture: &Texture) -> Holes {
    /// Bit of a colour that lets something through.
    const THROUGH: u16 = 0x8000;
    let real = || texture.colours.iter().filter(|&&c| c != 0);
    if real().all(|c| c & THROUGH != 0) {
        return Holes::All;
    }
    if real().all(|c| c & THROUGH == 0) {
        return Holes::None;
    }
    let mut rows = Box::new([0; SIDE as usize]);
    for (row, points) in rows.iter_mut().zip(texture.pixels.chunks(texture.width)) {
        for (u, &colour) in points.iter().enumerate().take(SIDE as usize) {
            let colour = texture.colours[usize::from(colour)];
            *row |= u32::from(colour == 0 || colour & THROUGH != 0) << u;
        }
    }
    Holes::Some(rows)
}

/// Where a place of the ground is on the picture of its tile, from the upper left corner, in the units of the ground.
/// The first bit of `turn` says whether the picture is mirrored, the next two how often it is turned by a quarter.
fn on_picture(turn: u8, x: i16, z: i16) -> [i32; 2] {
    const EDGE: i32 = 0x4000;
    let mut u = (i32::from(x) + EDGE) % TILE;
    let v = TILE - (i32::from(z) + EDGE) % TILE;
    let mut quarters = turn >> 1 & 3;
    if turn & 1 != 0 {
        u = TILE - u;
        quarters = quarters.wrapping_neg() & 3;
    }
    match quarters {
        0 => [u, v],
        1 => [v, TILE - u],
        2 => [TILE - u, TILE - v],
        _ => [TILE - v, u],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(colours: [u16; 3], pixel: impl Fn(usize, usize) -> u8) -> Texture {
        let pixels = (0..32 * 32).map(|i| pixel(i % 32, i / 32)).collect();
        Texture { width: 32, height: 32, place: (0, 0), colours_place: (0, 0), pixels, colours: colours.to_vec() }
    }

    #[test]
    fn water_is_where_the_picture_has_holes() {
        // Land to the left, a hole to the right.
        let shore = texture([0, 5, 0x8005], |u, _| if u < 16 { 1 } else { 2 });
        let land = texture([0, 5, 6], |_, _| 0);
        let sea = texture([0, 0x8001, 0x8005], |_, _| 1);
        let water = Water::of(&[shore, land, sea]);
        let at = |picture: u16, x: i16, z: i16| water.is_at(&Tile { picture, ..Tile::default() }, x, z);
        assert!(at(0, 0x180, 0x100) && !at(0, 0x80, 0x100));
        assert!(!at(0, 0x120, 0x100), "land is too near");
        assert!(at(1, 0x80, 0x100) && !at(1, 0x180, 0x100), "mirrored");
        assert!(at(4, 0x80, 0x100) && !at(4, 0x180, 0x100), "turned round");
        assert!(at(2, 0x100, 0x180) != at(2, 0x100, 0x80), "turned by a quarter");
        assert!(at(2, 0x100, 0x180) != at(6, 0x100, 0x180));
        assert!(!at(0x100, 0x180, 0x100) && at(0x200, 0x80, 0x100) && !at(0x300, 0x180, 0x100));
    }
}
