//! The small map in the lower left corner: the ground seen from above, lying on a tilted sheet that turns with the camera, with
//! signs for pigs and crates.

use hogs_sim::camera::way;
use hogs_sim::ground::{Ground, SIDE};
use hogs_sim::pickup::Sort;
use hogs_sim::thing::Kind;
use hogs_sim::world::{ThingId, World};

use crate::scene::how_far;
use super::art::{Picture, GROUND_SIDE};
use super::lens::{Lens, Tabletop};
use super::list::{opaque, Colour, Group, Layer, Mirror, Painter, Side, WHITE};
use super::moving::{Glide, Slide};

/// The middle of the sheet.
const MIDDLE: [f32; 2] = [110.0, 405.0];
/// Half of its side, usually, and while the instrument for the strength of a shot lies beside it.
const USUAL: f32 = 0.151_072;
const SMALL: f32 = 0.121_072;

#[derive(Debug, Clone)]
pub struct Map {
    /// Room is needed beside it.
    pub is_small: bool,
    slide: Slide,
    half: Glide,
}

impl Default for Map {
    fn default() -> Map {
        Map { is_small: false, slide: Slide::new(), half: Glide::at_rest(USUAL) }
    }
}

/// A sign on the map: which one, and where in the world the thing is.
struct Sign {
    picture: u8,
    place: [f32; 3],
    colour: Colour,
}

impl Map {
    pub fn step(&mut self) {
        const BY: f32 = 0.0015;
        let wanted = if self.is_small { SMALL } else { USUAL };
        let now = self.half.now();
        self.half.step(if wanted > now { (now + BY).min(wanted) } else { (now - BY).max(wanted) });
        self.slide.step(true);
    }

    pub fn draw(&self, painter: &mut Painter, world: &World, places: &dyn Fn(ThingId) -> [f32; 3], lens: &Lens, heading: f32, part: f32) {
        painter.side(Side::BOTTOM_LEFT);
        let half = self.half.at(part);
        let sheet = Tabletop::new(heading, half);
        // The small sheet lies a little to the left as well.
        let middle = [MIDDLE[0] - (USUAL - half) * 500.0, MIDDLE[1] + self.slide.at(part)];
        let see = |place: [f32; 2]| {
            let [x, y] = sheet.see(place);
            [middle[0] + x, middle[1] + y]
        };
        draw_ground(painter, &see);
        for Sign { picture, place, colour } in signs(world, places, lens) {
            const SIZE: [f32; 2] = [10.0, 11.0];
            let [x, y] = see(Tabletop::place([place[0], place[2]]));
            painter.picture(Group::Ground, Picture::Sign(picture), [x - 5.0, y - 5.0, SIZE[0], SIZE[1]], colour, Layer::Front, Mirror::NONE);
        }
    }
}

/// Four pieces, each with its own share of the picture. Rows of the picture go along x, columns along z.
fn draw_ground(painter: &mut Painter, see: &dyn Fn([f32; 2]) -> [f32; 2]) {
    /// The outermost half pixels stay out.
    const PARTS: [f32; 3] = [0.5, 32.0, 63.5];
    for (row, column) in [(0, 0), (0, 1), (1, 1), (1, 0)] {
        let part = [PARTS[column], PARTS[row], PARTS[column + 1], PARTS[row + 1]];
        let Some(mut quad) = painter.art().part(Picture::Ground, part, [0.0; 4], WHITE, Layer::Front, Mirror::NONE) else { return };
        for (corner, (right, down)) in quad.corners.iter_mut().zip([(0, 0), (1, 0), (1, 1), (0, 1)]) {
            let along = |at: usize| at as f32 - 1.0;
            corner.at = see([along(row + down), along(column + right)]);
        }
        painter.quad(Group::Ground, quad);
    }
}

fn signs(world: &World, places: &dyn Fn(ThingId) -> [f32; 3], lens: &Lens) -> Vec<Sign> {
    const PIG: u8 = 1;
    let mut signs = Vec::new();
    for &id in &world.order {
        let thing = world.thing(id);
        let (picture, colour) = match &thing.kind {
            Kind::Pig(_) => match pig_colour(world, id) {
                Some(colour) => (PIG, colour),
                None => continue,
            },
            Kind::Pickup(pickup) if thing.active => match pickup.sort {
                Sort::Weapons | Sort::MoreWeapons => (3, opaque([0xa9, 0x94, 0x3f])),
                Sort::Health => (2, opaque([0xff, 0x40, 0x79])),
                Sort::Medal => (4, opaque([0xdb, 0x88, 0x35])),
                Sort::Drum | Sort::GasDrum => continue,
            },
            _ => continue,
        };
        signs.push(Sign { picture, place: places(id), colour });
    }
    // The farthest first, and pigs count as farther away than they are. Of two that are equally far the one that came last.
    signs.reverse();
    signs.sort_by_key(|sign| std::cmp::Reverse(how_far(lens.distance(sign.place), sign.picture == PIG) as i32 >> 3));
    signs
}

/// The colour of a pig's sign, or nothing if it is not to be seen on the map.
fn pig_colour(world: &World, id: ThingId) -> Option<Colour> {
    /// Another colour than that of the names; the last side has the one of bare ground.
    const SIDES: [[u8; 3]; 7] = [[0, 255, 0], [96, 255, 255], [0, 0, 255], [200, 200, 200], [255, 0, 0], [255, 255, 0], [60, 50, 40]];
    let thing = world.thing(id);
    let Kind::Pig(pig) = &thing.kind else { return None };
    let stage = &world.stage;
    let is_at_play = stage.players.get(stage.at_play).is_some_and(|seat| seat.pig == Some(id));
    let is_there = (thing.active || pig.inside.is_some()) && pig.state != hogs_sim::pig::Pig::GONE;
    let is_shown = match world.camera.mode {
        way::ABOVE => is_at_play,
        way::SIGHT if is_at_play => false,
        _ => world.camera.looks_at() == Some(id) || !super::marks::is_hidden(world, pig),
    };
    if !is_there || !is_shown {
        return None;
    }
    let blinks = if world.camera.mode == way::ABOVE { is_at_play } else { world.camera.looks_at() == Some(id) };
    if blinks && world.battle.clock & 0x40 != 0 {
        return Some(WHITE);
    }
    Some(opaque(usize::try_from(pig.side).ok().and_then(|side| SIDES.get(side)).copied().unwrap_or([255; 3])))
}

/// The picture of the ground: what a tile is made of, and brighter the higher it lies. Tiles with mines are red.
pub fn ground_picture(ground: &Ground) -> Vec<u8> {
    const KINDS: [[i32; 3]; 12] = [
        [60, 50, 40], [40, 70, 40], [128, 128, 128], [153, 94, 34], [90, 90, 150], [50, 50, 50],
        [50, 50, 50], [100, 80, 30], [180, 240, 240], [100, 100, 100], [60, 50, 40], [240, 100, 53],
    ];
    /// How much brighter the highest place is than the lowest, and how bright that one is; 512 is the colour itself.
    const RISE: i32 = 130;
    const LOWEST: i32 = 64;
    const MOST: i32 = 31;
    let height = |x: usize, z: usize| i32::from(ground.heights[(SIDE - z) * SIDE + x]) * 2;
    let heights = || ground.heights.iter().map(|&half| i32::from(half) * 2);
    let lowest = heights().min().unwrap_or(0);
    // The original begins with 0 for the highest and goes on from map to map.
    let range = (heights().max().unwrap_or(0).max(0) - lowest).max(1);
    let mut picture = Vec::with_capacity(GROUND_SIDE * GROUND_SIDE * 4);
    for x in 0..GROUND_SIDE {
        for z in 0..GROUND_SIDE {
            // The first column has no heights and is a copy of the second.
            let z = z.max(1);
            let tile = ground.tiles[(SIDE - z) * SIDE + x];
            let light = (height(x, z) - lowest) * RISE / range + LOWEST;
            let kind = KINDS.get(usize::from(tile.kind)).copied().unwrap_or_default();
            let colour = if tile.mine.is_some() { [MOST, 0, 0] } else { kind.map(|part| ((part * light) >> 9).min(MOST)) };
            picture.extend(colour.map(|part| (part * 255 / MOST) as u8));
            picture.push(255);
        }
    }
    picture
}

#[cfg(test)]
mod tests {
    use hogs_sim::ground::Tile;

    use super::super::art::Art;
    use super::super::list::Layout;
    use super::*;

    #[test]
    fn the_ground_gets_brighter_with_its_height() {
        let mut heights = vec![0; SIDE * SIDE];
        heights[SIDE + 5] = 100;
        let mut tiles = vec![Tile { kind: 2, ..Tile::default() }; SIDE * SIDE];
        tiles[SIDE + 7] = Tile { mine: Some(false), ..Tile::default() };
        let picture = ground_picture(&Ground { heights, tiles });
        let pixel = |x: usize, z: usize| &picture[(x * GROUND_SIDE + z) * 4..][..4];
        assert_eq!(pixel(5, 63), [255, 255, 255, 255]);
        assert_eq!(pixel(7, 63), [255, 0, 0, 255]);
        assert_eq!(pixel(9, 9), [131, 131, 131, 255]);
    }

    #[test]
    fn the_map_lies_where_the_original_has_it() {
        let art = Art::for_tests(&[(Picture::Ground, 64, 64)]);
        let mut painter = Painter::new(&art, Layout::of((640, 480)));
        let sheet = Tabletop::new(3982.0, USUAL);
        draw_ground(&mut painter, &|place| {
            let [x, y] = sheet.see(place);
            [MIDDLE[0] + x, MIDDLE[1] + y]
        });
        // The corners of the sheet in a picture of the original with this heading.
        let quads = painter.finish();
        let close = |at: [f32; 2], x: f32, y: f32| assert!((at[0] - x).abs() < 1.5 && (at[1] - y).abs() < 1.5, "{at:?}");
        close(quads[0].corners[0].at, 204.0, 436.0);
        close(quads[2].corners[2].at, 34.0, 380.0);
        close(quads[1].corners[1].at, 40.0, 452.0);
        close(quads[3].corners[3].at, 161.0, 371.0);
    }
}
