//! The ground of a map and the sea below it.
//!
//! The ground is a net of 64 x 64 tiles, each with a picture and with light at its corners. Where a picture has holes one sees the
//! sea, a flat sheet far below that sways and drifts. The light in the map's file is not used: the original works it out from the
//! slopes.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use hogs_formats::texture::{read_ground_textures, Texture};
use hogs_formats::Files;
use hogs_sim::ground::{Ground, SIDE, TILE};
use hogs_sim::water::Water;
use hogs_sim::world::World;
use retro_wgpu::{Op, BufferId, Draw, DrawParams, Fog, Gpu, Indices, LayoutId, RenderState, Renderer, Topology, VertexWriter, Vertices};
use std::f32::consts::TAU;
use std::sync::Arc;

use super::eye::{Eye, Window, SCREEN};
use super::exchange::Exchange;
use super::fine::{Fine, Fineness, Ongoing, Source, Wanted, Way};
use super::land::{solid, DARK, LIGHT};
use super::near;
use super::lamps::Lamps;
use super::textures::{in_bytes_of, read_texture, Holes, Points, Sheet, Wash};

/// A corner of something flat: where it is, its colour, and the point of its picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub place: [f32; 3],
    pub colour: [u8; 4],
    pub point: [f32; 2],
}

/// Bytes of a corner as the card gets it.
const CORNER: usize = 24;

pub fn write_corner(out: &mut VertexWriter, corner: &Corner) {
    out.f32s(&corner.place).u8x4(corner.colour).f32s(&corner.point);
}

/// Four corners that go round, as two triangles.
pub fn write_quad(out: &mut VertexWriter, quad: &[Corner; 4]) {
    for i in [0, 1, 2, 2, 3, 0] {
        write_corner(out, &quad[i]);
    }
}

/// Half of a map's width.
const HALF: f32 = 0x4000 as f32;
/// Tiles along a side, and the length of a tile's side.
const TILES: usize = SIDE;
const LENGTH: f32 = TILE as f32;

/// The heights of all corners of the net as they are drawn: by the number of their column and of their row, the row with the
/// smallest `z` first. The original has no numbers for the last row and column and repeats those beside them, and leaves the first
/// row at 0. The battle knows better, but nobody gets there.
pub struct Heights(Vec<f32>, Option<Vec<[u8; 4]>>);

impl Heights {
    const CORNERS: usize = TILES + 1;

    pub fn of(ground: &Ground) -> Heights {
        let mut heights = Heights(vec![0.0; Heights::CORNERS * Heights::CORNERS], None);
        for row in 1..TILES {
            for column in 0..TILES {
                heights.0[row * Heights::CORNERS + column] = 2.0 * f32::from(ground.heights[(TILES - row) * TILES + column]);
            }
        }
        for i in 0..Heights::CORNERS {
            heights.0[TILES * Heights::CORNERS + i] = heights.at(i, TILES - 1);
            heights.0[i * Heights::CORNERS + TILES] = heights.at(TILES - 1, i);
        }
        heights
    }

    pub fn at(&self, column: usize, row: usize) -> f32 {
        self.0[row * Heights::CORNERS + column]
    }

    /// Where a corner of the net is.
    pub fn place(&self, column: usize, row: usize) -> [f32; 3] {
        [column as f32 * LENGTH - HALF, self.at(column, row), row as f32 * LENGTH - HALF]
    }

    pub fn lowest(&self) -> f32 {
        let known = (1..TILES).flat_map(|row| (0..TILES).map(move |column| (column, row)));
        known.map(|(column, row)| self.at(column, row)).fold(f32::MAX, f32::min)
    }

    /// The light is that of these lamps. It can be twice as bright then: a colour of 128 leaves a picture as it is.
    fn light_by(&mut self, lamps: &Lamps) {
        self.1 = Some(lamps.on_ground(TILES, LENGTH, |column, row| self.at(column, row)));
    }

    /// The colour the light gives a corner.
    pub fn colour(&self, column: usize, row: usize) -> [u8; 4] {
        if let Some(colours) = &self.1 {
            return colours[row * Heights::CORNERS + column];
        }
        let here = self.at(column, row);
        let beside = |is_edge: bool, column: usize, row: usize| if is_edge { here } else { self.at(column, row) };
        let west = beside(column == 0, column.wrapping_sub(1), row);
        let east = beside(column == TILES, column + 1, row);
        let south = beside(row == 0, column, row.wrapping_sub(1));
        let north = beside(row == TILES, column, row + 1);
        lit([west - east, 2.0 * LENGTH, south - north])
    }
}

/// The light of the ground by the way a slope looks. It comes from high up and dies away quickly on slopes that turn from it.
fn lit(way: [f32; 3]) -> [u8; 4] {
    /// Where the light comes from: a little from one side, at an angle of 67.5 degrees.
    const FROM: [f32; 3] = [-0.382_683_43, 0.923_879_5, 0.0];
    const LEAST: f32 = 0.4;
    /// How quickly it dies away.
    const SHARPNESS: f32 = 15.875_017;
    let length = way.iter().map(|v| v * v).sum::<f32>().sqrt();
    let facing = (way.iter().zip(FROM).map(|(a, b)| a * b).sum::<f32>() / length).max(0.0);
    let level = ((facing.powf(SHARPNESS) * (1.0 - LEAST) + LEAST) * 255.0) as i32;
    let part = |i: usize| (DARK[i] + ((LIGHT[i] - DARK[i]) as f32 * (level as f32 / 255.0)) as i32) as u8;
    [part(0), part(1), part(2), 255]
}

/// Which corner of the picture lies at which corner of the tile. Both go round from the one with the smallest `x` and the largest
/// `z`, where the untouched picture has its upper left corner.
pub(super) fn turned(turn: u8) -> [usize; 4] {
    const MIRRORED: u8 = 1;
    let mut corners = [0, 1, 2, 3];
    if turn & MIRRORED != 0 {
        corners = [1, 0, 3, 2];
    }
    corners.rotate_right(usize::from(turn >> 1 & 3));
    corners
}

/// The heights and holes of the ground, for marks and shadows on it.
pub struct Shape {
    ground: Ground,
    water: Arc<Water>,
}

impl Shape {
    fn of(world: &World) -> Shape {
        Shape { ground: world.ground.clone(), water: world.water.clone() }
    }

    /// As the battle counts it, but without steps.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        const EDGE: f32 = 0x3dff as f32;
        let across = (x.clamp(-EDGE, EDGE) + HALF) / LENGTH;
        let down = (HALF - z.clamp(-EDGE, EDGE)) / LENGTH;
        let (column, row) = (across as usize, down as usize);
        let (across, down) = (across - column as f32, down - row as f32);
        let at = |i: usize| f32::from(self.ground.heights[row * TILES + column + i]);
        let (left, right, below, far) = (at(0), at(1), at(TILES), at(TILES + 1));
        // Two triangles, each with a corner where two of its sides meet at a right angle.
        2.0 * if across + down < 1.0 {
            left + (right - left) * across + (below - left) * down
        } else {
            far + (below - far) * (1.0 - across) + (right - far) * (1.0 - down)
        }
    }

    pub fn is_water(&self, x: i16, z: i16) -> bool {
        let tile = self.ground.tile(x, z);
        tile.water && self.water.is_at(&tile, x, z)
    }

    /// Whether the picture of the ground has nothing but a hole there, whatever the tile says.
    pub fn has_hole(&self, x: i16, z: i16) -> bool {
        self.water.is_at(&self.ground.tile(x, z), x, z)
    }

    #[cfg(test)]
    pub fn flat(height: i16) -> Shape {
        let ground = Ground { heights: vec![height / 2; SIDE * SIDE], tiles: vec![Default::default(); SIDE * SIDE] };
        Shape { ground, water: Arc::default() }
    }
}

pub struct Land {
    pub shape: Shape,
    heights: Heights,
    sheet: Sheet,
    holes: Vec<Holes>,
    /// What every tile shows.
    pictures: Vec<Way>,
    /// With finer pictures, which are made for every way they lie.
    fine: Option<Fine>,
    /// As long as not all of them are painted.
    exchange: Option<Exchange>,
    blocks: near::Blocks,
    buffer: BufferId,
    layout: LayoutId,
    sea: Option<Sea>,
}

/// Pictures of the sea stand before those of the map, the sign for a mine behind them.
const SEAS: usize = 2;
/// The one the sheet below the ground shows.
const SEA: usize = 1;

/// The pictures of a map's ground as they are in the files, between those of the sea and the sign for a mine.
pub fn read_pictures(files: &dyn Files, map: &str) -> Result<Vec<Texture>, String> {
    let name = format!("maps/{map}.ptg");
    let own = read_ground_textures(&files.read(&name)?).map_err(|e| format!("{name}: {e}"))?;
    let mut textures = vec![read_texture(files, "language/tims/wat01.tim")?, read_texture(files, "language/tims/wat02.tim")?];
    textures.extend(own);
    textures.push(read_texture(files, "language/tims/mine.tim")?);
    Ok(textures)
}

/// What every tile shows, and how it lies.
pub fn ways(ground: &Ground) -> Vec<Way> {
    ground.tiles.iter().take(TILES * TILES).map(|tile| picture_of(tile.picture)).collect()
}

/// What is to be made finer on this ground. `dyed`: the same pictures in the colours of the mission.
fn with_wanted<T>(textures: &[Texture], dyed: &[Texture], ground: &Ground, map: &str, fineness: Fineness, make: impl FnOnce(&Wanted) -> T) -> T {
    /// Nothing grows on metal, on wood, on what is built (walls, paving and planks), on ice and on slime.
    const BARE: [u8; 5] = [2, 3, 5, 8, 11];
    let source = |(plain, dyed): (&Texture, &Texture)| Source { points: Points::of_ground(dyed), plain: in_bytes_of(plain), is_hole: Holes::of(dyed) == Holes::All };
    let sources: Vec<Source> = textures.iter().zip(dyed).map(source).collect();
    let is_bare: Vec<bool> = ground.tiles.iter().take(TILES * TILES).map(|tile| BARE.contains(&tile.kind)).collect();
    make(&Wanted { sources: &sources, tiles: &ways(ground), wide: TILES, is_bare: &is_bare, seas: SEAS, fineness, map, turned })
}

/// All that this ground shows four times as fine, as it is to be in the end.
pub fn finer(textures: &[Texture], dyed: &[Texture], ground: &Ground, map: &str, fineness: Fineness) -> Fine {
    with_wanted(textures, dyed, ground, map, fineness, Fine::new)
}

/// The ground that is being painted for a battle that has not begun, by the sum of all it is made from.
static AHEAD: Mutex<Option<(u64, Ongoing)>> = Mutex::new(None);

fn sum(textures: &[Texture], dyed: &[Texture], ground: &Ground, map: &str, fineness: Fineness) -> u64 {
    let mut sum = DefaultHasher::new();
    (map, fineness == Fineness::Painted).hash(&mut sum);
    dyed.iter().chain(textures).for_each(|texture| (texture.width, &texture.pixels, &texture.colours).hash(&mut sum));
    ground.tiles.iter().for_each(|tile| (tile.picture, tile.kind).hash(&mut sum));
    sum.finish()
}

fn pictures_of(files: &dyn Files, map: &str, wash: &Wash) -> Result<[Vec<Texture>; 2], String> {
    let textures = read_pictures(files, map)?;
    let mut dyed = textures.clone();
    dyed.iter_mut().for_each(|texture| wash.on_ground(texture));
    Ok([textures, dyed])
}

/// Begins with the finer ground of a map that will be needed soon, and with no other any more.
pub fn prepare(files: &dyn Files, map: &str, ground: &Ground, wash: &Wash, fineness: Fineness, stops: &AtomicBool) {
    let Ok([textures, dyed]) = pictures_of(files, map, wash) else { return };
    let key = sum(&textures, &dyed, ground, map, fineness);
    let mut ahead = AHEAD.lock().unwrap_or_else(PoisonError::into_inner);
    // Whoever was told to stop while waiting for the lock leaves the one of the next battle alone.
    if !stops.load(Ordering::Relaxed) && ahead.as_ref().is_none_or(|(its, _)| *its != key) {
        *ahead = None;
        *ahead = Some((key, with_wanted(&textures, &dyed, ground, map, fineness, Ongoing::begin)));
    }
}

/// That ground as far as it is done. If nobody has begun with it, it begins now.
pub fn ongoing(textures: &[Texture], dyed: &[Texture], ground: &Ground, map: &str, fineness: Fineness) -> Ongoing {
    let key = sum(textures, dyed, ground, map, fineness);
    // Nobody else begins with one meanwhile.
    let mut ahead = AHEAD.lock().unwrap_or_else(PoisonError::into_inner);
    ahead.take_if(|(its, _)| *its == key).map_or_else(|| with_wanted(textures, dyed, ground, map, fineness, Ongoing::begin), |(_, ongoing)| ongoing)
}

impl Land {
    pub fn load(gpu: &Gpu, renderer: &mut Renderer, layout: LayoutId, files: &dyn Files, map: &str, world: &World, (wash, lamps, fineness): (&Wash, Option<&Lamps>, Option<Fineness>)) -> Result<Land, String> {
        let [textures, dyed] = pictures_of(files, map, wash)?;
        let holes: Vec<Holes> = dyed.iter().map(Holes::of).collect();
        let pictures = ways(&world.ground);
        let has_sea = pictures.iter().any(|&(picture, _)| holes.get(picture).is_some_and(|&holes| holes != Holes::None));
        let mut exchange = None;
        let (sheet, holes, pictures, fine) = if let Some(fineness) = fineness {
            let ongoing = ongoing(&textures, &dyed, &world.ground, map, fineness);
            let (mut fine, is_painted) = ongoing.sheet();
            let sheet = Sheet::of_fine(gpu, renderer, &fine)?;
            // They lie on the graphics card now.
            fine.levels.clear();
            if is_painted.contains(&false) {
                exchange = Some(Exchange::new(ongoing, sheet.texture, is_painted));
            }
            let holes = fine.plain().into_iter().map(|picture| holes[picture]).collect();
            (sheet, holes, pictures.iter().enumerate().map(|(at, &way)| in_fine(&fine, at, way)).collect(), Some(fine))
        } else {
            (Sheet::new(gpu, renderer, &dyed.iter().map(Points::of_ground).collect::<Vec<_>>())?, holes, pictures, None)
        };

        let mut heights = Heights::of(&world.ground);
        if let Some(lamps) = lamps {
            heights.light_by(lamps);
        }
        let mut corners = VertexWriter::new();
        for (at, &picture) in pictures.iter().enumerate() {
            let quad = tile(&heights, &sheet, &holes, at, picture);
            write_quad(&mut corners, &quad);
        }
        /// Slime in place of water.
        const SLIME: u8 = 11;
        let is_slime = world.ground.tiles.iter().any(|tile| tile.kind == SLIME);
        let sea = has_sea.then(|| Sea { height: heights.lowest(), is_slime });
        let buffer = renderer.create_vertex_buffer(gpu, &corners.bytes);
        Ok(Land { shape: Shape::of(world), heights, sheet, holes, pictures, fine, exchange, blocks: near::Blocks::load(files)?, buffer, layout, sea })
    }

    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        self.sheet.close(renderer);
        renderer.destroy_buffer(self.buffer);
    }

    pub fn sheet_mut(&mut self) -> &mut Sheet {
        &mut self.sheet
    }

    /// Before every picture: what was painted meanwhile comes onto the sheet. `place` and `heading`: those of the eye.
    pub fn go_on(&mut self, gpu: &Gpu, renderer: &mut Renderer, place: [f32; 3], heading: f32) {
        let Some(exchange) = &mut self.exchange else { return };
        let (pictures, count) = (&self.pictures, self.sheet.spots.len());
        let far = || {
            let mut far = vec![f32::MAX; count];
            for (at, &(cell, _)) in pictures.iter().enumerate() {
                let middle = |number: usize| (number as f32 + 0.5 - TILES as f32 / 2.0) * LENGTH;
                let [x, z] = [middle(at % TILES) - place[0], middle(TILES - 1 - at / TILES) - place[2]];
                if let Some(its) = far.get_mut(cell) {
                    *its = its.min(x * x + z * z);
                }
            }
            far
        };
        // If a piece cannot be written, the ground stays as it is.
        if exchange.go_on(gpu, renderer, heading, far).unwrap_or(true) {
            self.exchange = None;
        }
    }

    /// Waits until all of it is painted.
    pub fn finish(&mut self, gpu: &Gpu, renderer: &mut Renderer) -> Result<(), String> {
        self.exchange.take().map_or(Ok(()), |exchange| exchange.finish(gpu, renderer))
    }

    pub fn is_painted(&self) -> bool {
        self.exchange.is_none()
    }

    /// How many pieces are painted, and of how many, unless all are.
    pub fn painted(&self) -> Option<[usize; 2]> {
        self.exchange.as_ref().map(Exchange::begun)
    }

    /// Another picture for a tile, or the sign for a mine.
    pub fn show_tile(&mut self, gpu: &Gpu, renderer: &mut Renderer, [column, row]: [u8; 2], picture: Option<u16>) {
        let (column, row) = (usize::from(column), usize::from(row));
        if column >= TILES || row >= TILES {
            return;
        }
        let at = (TILES - 1 - row) * TILES + column;
        let picture = picture.map_or((self.sheet.spots.len() - 1, 0), |picture| match &self.fine {
            Some(fine) => in_fine(fine, at, picture_of(picture)),
            None => picture_of(picture),
        });
        self.pictures[at] = picture;
        let mut corners = VertexWriter::new();
        write_quad(&mut corners, &tile(&self.heights, &self.sheet, &self.holes, at, picture));
        renderer.update_vertex_buffer(gpu, self.buffer, (at * 6 * CORNER) as u64, &corners.bytes);
    }

    fn under_light(&self, mut state: RenderState) -> RenderState {
        if self.heights.1.is_some() {
            state.stages[0].color_op = Op::Modulate2x;
        }
        state
    }

    /// The sea first, then the ground with its holes. `clock` in hundredths of a second, `drift` how far the sea has gone.
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, fog: Fog, clock: f32, drift: f32, flattened: Option<Flattened>) {
        let state = solid(&self.sheet, fog);
        let mut draw = |layout: LayoutId, vertices: Vertices<'_>, range: Option<(u32, u32)>, state: &RenderState| {
            renderer.draw(gpu, &Draw {
                layout,
                topology: Topology::TriangleList,
                vertices,
                indices: Indices::None,
                range,
                base_vertex: 0,
                state,
                params: &DrawParams::default(),
                bones: None,
            });
        };
        if let Some(sea) = &self.sea {
            draw(self.layout, Vertices::Slice(&sea.corners(&self.sheet, clock, drift).bytes), None, &state);
        }
        let state = self.under_light(state);
        let Some(Flattened { eye, size, is_sight, is_lit, layout }) = flattened else {
            return draw(self.layout, Vertices::Buffer(self.buffer, 0), None, &state);
        };
        let window = Window::of(size);
        let wide = size.0 as f32 / size.1.max(1) as f32 * SCREEN[1] / SCREEN[0];
        let ways = near::ways(&eye, &self.heights, wide, is_sight, is_lit.then_some(&self.blocks));
        let mut corners = VertexWriter::new();
        let mut at = 0;
        for tiles in ways.chunk_by(|a, b| a == b) {
            match tiles[0] {
                near::Way::Usual => draw(self.layout, Vertices::Buffer(self.buffer, 0), Some((at as u32 * 6, tiles.len() as u32 * 6)), &state),
                near::Way::Flattened => for at in at..at + tiles.len() {
                    near::write(&mut corners, &eye, &window, &tile(&self.heights, &self.sheet, &self.holes, at, self.pictures[at]));
                },
                near::Way::Hidden => {}
            }
            at += tiles.len();
        }
        if !corners.bytes.is_empty() {
            // Haze begins farther away.
            draw(layout, Vertices::Slice(&corners.bytes), None, &self.under_light(solid(&self.sheet, Fog::OFF)));
        }
    }
}

/// What it takes to show near ground as the shipped game does.
pub struct Flattened {
    pub eye: Eye,
    pub size: (u32, u32),
    pub is_sight: bool,
    /// Nothing fades.
    pub is_lit: bool,
    /// Of corners on the screen.
    pub layout: LayoutId,
}

/// Number of a tile's picture on the sheet, and how it lies.
pub fn picture_of(picture: u16) -> Way {
    (usize::from(picture >> 8) + SEAS, picture as u8)
}

/// A finer picture already lies as the tile wants it.
fn in_fine(fine: &Fine, at: usize, way: Way) -> Way {
    (fine.number_at(at, way).unwrap_or(SEAS), 0)
}

/// The corners of a tile, from the one with the largest `x` and `z` on. A tile that is all hole has no size.
pub fn tile(heights: &Heights, sheet: &Sheet, holes: &[Holes], at: usize, (picture, turn): (usize, u8)) -> [Corner; 4] {
    let (column, row) = (at % TILES, TILES - 1 - at / TILES);
    // The original has the number of the sign for a mine behind the last picture of the map, and nothing behind that.
    let picture = if picture < sheet.spots.len() { picture } else { SEAS };
    let [[left, top], [right, bottom]] = sheet.ends(sheet.spots[picture]);
    let points = [[left, top], [right, top], [right, bottom], [left, bottom]];
    let turned = turned(turn);
    // Where the four corners of the picture's round are on the tile.
    const ROUND: [[usize; 2]; 4] = [[0, 1], [1, 1], [1, 0], [0, 0]];
    let corner = |i: usize| {
        let [x, z] = ROUND[i];
        let (column, row) = (column + x, row + z);
        Corner { place: heights.place(column, row), colour: heights.colour(column, row), point: points[turned[i]] }
    };
    if holes[picture] == Holes::All {
        return [corner(1); 4];
    }
    [corner(1), corner(2), corner(3), corner(0)]
}

/// The sheet of water below the ground.
pub struct Sea {
    /// Of the lowest corner of the ground: there the rim of the sheet is.
    pub height: f32,
    pub is_slime: bool,
}

impl Sea {
    /// Squares along a side, and how long theirs is.
    const SQUARES: usize = 32;
    const SQUARE: f32 = 1024.0;
    /// All but the rim lies so much deeper.
    const DEEPER: f32 = 256.0;

    pub fn corners(&self, sheet: &Sheet, clock: f32, drift: f32) -> VertexWriter {
        // Half to be seen through.
        let colour = if self.is_slime { [0, 255, 0, 128] } else { [132, 132, 255, 128] };
        let [[left, top], [right, bottom]] = sheet.ends(sheet.spots[SEA]);
        let place = |column: usize, row: usize| {
            let is_rim = [column, row].iter().any(|&i| i == 0 || i == Sea::SQUARES);
            /// The original begins the rows a little beside those of the ground.
            const ASIDE: f32 = 4.0;
            let x = column as f32 * Sea::SQUARE - HALF;
            let z = row as f32 * Sea::SQUARE - HALF + ASIDE + if is_rim { 0.0 } else { drift };
            let [sway_x, sway_z] = sway(x, clock);
            [x + sway_x, if is_rim { self.height } else { self.height - Sea::DEEPER }, z + sway_z]
        };
        let mut out = VertexWriter::new();
        for column in 0..Sea::SQUARES {
            for row in 0..Sea::SQUARES {
                let corner = |x: usize, z: usize, point| Corner { place: place(column + x, row + z), colour, point };
                let quad = [corner(0, 0, [right, top]), corner(0, 1, [right, bottom]), corner(1, 1, [left, bottom]), corner(1, 0, [left, top])];
                write_quad(&mut out, &quad);
            }
        }
        out
    }
}

/// How far the sea goes to and fro along both axes. It depends on one of them only, and is quicker along it.
fn sway(x: f32, clock: f32) -> [f32; 2] {
    /// The waves begin anew after so many steps of an angle, one before the turn is full.
    const ROUND: f32 = 4095.0;
    const FAR: [f32; 2] = [128.0, 100.0];
    const QUICK: [f32; 2] = [4.0, 2.0];
    let angle = |quick: f32| ((clock * quick).rem_euclid(ROUND) + x + HALF) / 4096.0 * TAU;
    [FAR[0] * angle(QUICK[0]).cos(), FAR[1] * angle(QUICK[1]).sin()]
}

/// How far the sea goes in a step, and after which way it looks as before.
pub const DRIFT: f32 = 4.0;
pub const DRIFT_ROUND: f32 = Sea::SQUARE;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_dies_away_on_slopes() {
        assert_eq!(lit([0.0, 1024.0, 0.0]), [163, 163, 168, 255]);
        // Straight into the light, and away from it.
        assert!(lit([-0.382_683_43, 0.923_879_5, 0.0])[0] >= 254);
        assert_eq!(lit([1000.0, 1000.0, 0.0]), [127, 142, 168, 255]);
    }

    #[test]
    fn pictures_turn_and_mirror() {
        assert_eq!(turned(0), [0, 1, 2, 3]);
        assert_eq!(turned(1), [1, 0, 3, 2]);
        assert_eq!(turned(2), [3, 0, 1, 2]);
        assert_eq!(turned(4), [2, 3, 0, 1]);
        assert_eq!(turned(6), [1, 2, 3, 0]);
    }

    #[test]
    fn the_net_has_its_rim() {
        let mut ground = Ground { heights: vec![100; SIDE * SIDE], tiles: vec![Default::default(); SIDE * SIDE] };
        ground.heights[0] = 7; // smallest x, largest z
        ground.heights[SIDE] = 9; // the row before it
        let heights = Heights::of(&ground);
        assert_eq!((heights.at(0, 64), heights.at(0, 63), heights.at(5, 0), heights.at(64, 9)), (18.0, 18.0, 0.0, 200.0));
        assert_eq!(heights.lowest(), 18.0);
    }

    #[test]
    fn heights_agree_with_the_battle() {
        let mut ground = Ground { heights: vec![0; SIDE * SIDE], tiles: vec![Default::default(); SIDE * SIDE] };
        for (i, height) in ground.heights.iter_mut().enumerate() {
            *height = (i * 37 % 300) as i16;
        }
        let shape = Shape { ground: ground.clone(), water: Arc::default() };
        for (x, z) in [(0, 0), (-16000, 15000), (333, -4711), (9999, 1), (15871, -15871), (-511, 511)] {
            let (ours, theirs) = (shape.height(f32::from(x), f32::from(z)), ground.height(x, z) as f32);
            assert!((ours - theirs).abs() <= 6.0, "{x} {z}: {ours} {theirs}");
        }
    }
}
