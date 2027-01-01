//! What effects are made of: little pictures that move, grow and fade, and sparks around them. They belong to the battle and not
//! to the drawing, because they draw from the same row of random numbers as everything else, in every step.
//!
//! There are places for fifty effects and one room for all their pictures. When either is full the oldest effect has to go.

use crate::body::{Body, Shape};
use crate::effects;
use crate::faults::Fault;
use crate::math::{whole, Vector};
use crate::thing::{enter_cell, Effect, Kind, Thing};
use crate::waves::Waves;
use crate::world::{ThingId, World};
use std::collections::BTreeMap;
use Part::{Puffs, Ring, Smoke, Sparks, Trails};

const PLACES: usize = 50;
/// A picture of this age is not seen any more.
pub const GONE: u16 = 100;
/// The colour of most pictures: they are shown as they are.
const PLAIN: u16 = 0x4210;

/// One little picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Piece {
    pub place: [i16; 3],
    /// How far it goes in a step.
    pub way: [i16; 3],
    /// 0 to 99, then it is gone.
    pub age: u16,
    /// Five bits each of red, green and blue.
    pub colour: u16,
    pub size: u8,
    /// Added to the size on the way to its end.
    pub grows: i8,
    /// The number of the picture.
    pub picture: u8,
    pub density: u8,
    pub ages_by: i16,
    /// What of the following happens to it at all, and whether it has a colour of its own.
    pub marks: u16,
    /// Goes up to so far to every side by lot.
    pub trembles: u8,
    /// The way down gets longer by so much.
    pub sinks: i8,
    pub turn: u8,
    pub turns_by: i8,
    pub sort: u8,
}

impl Piece {
    const TREMBLES: u16 = 1;
    const SINKS: u16 = 2;
    const COLOURED: u16 = 0x4000;
    pub const BYTES: u32 = 0x28;

    fn look(&mut self, look: Look) {
        let Look { picture, size, grows, ages_by, trembles, sinks, colour, density } = look;
        self.marks = u16::from(trembles as u8 != 0) * Self::TREMBLES
            | u16::from(sinks as u8 != 0) * Self::SINKS
            | u16::from(colour != PLAIN) * Self::COLOURED;
        (self.picture, self.size, self.grows, self.density) = (picture, size as u8, grows as i8, density as u8);
        (self.ages_by, self.colour) = (ages_by as i16, colour);
        (self.trembles, self.sinks) = (trembles as u8, sinks as i8);
        (self.turn, self.turns_by) = (0, 0);
    }

    pub fn read(bytes: &[u8]) -> Piece {
        let half = |at: usize| i16::from_le_bytes([bytes[at], bytes[at + 1]]);
        Piece {
            place: [half(0), half(2), half(4)],
            way: [half(8), half(10), half(12)],
            age: half(0x10) as u16,
            colour: half(0x12) as u16,
            size: bytes[0x14],
            grows: bytes[0x15] as i8,
            picture: bytes[0x16],
            density: bytes[0x17],
            ages_by: half(0x18),
            marks: half(0x1a) as u16,
            trembles: bytes[0x1c],
            sinks: bytes[0x1d] as i8,
            turn: bytes[0x1e],
            turns_by: bytes[0x1f] as i8,
            sort: bytes[0x20],
        }
    }

    fn write(&self, bytes: &mut [u8]) {
        let mut half = |at: usize, v: i16| bytes[at..at + 2].copy_from_slice(&v.to_le_bytes());
        for i in 0..3 {
            half(2 * i, self.place[i]);
            half(8 + 2 * i, self.way[i]);
        }
        half(0x10, self.age as i16);
        half(0x12, self.colour as i16);
        half(0x18, self.ages_by);
        half(0x1a, self.marks as i16);
        (bytes[0x14], bytes[0x15], bytes[0x16], bytes[0x17]) = (self.size, self.grows as u8, self.picture, self.density);
        (bytes[0x1c], bytes[0x1d], bytes[0x1e], bytes[0x1f]) = (self.trembles, self.sinks as u8, self.turn, self.turns_by as u8);
        bytes[0x20] = self.sort;
    }
}

/// A spark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    pub place: [i16; 3],
    pub way: [i16; 3],
    pub colour: u16,
    /// The way down gets longer by so much.
    pub sinks: i8,
}

impl Point {
    pub const BYTES: u32 = 0x14;

    pub fn read(bytes: &[u8]) -> Point {
        let half = |at: usize| i16::from_le_bytes([bytes[at], bytes[at + 1]]);
        Point { place: [half(0), half(2), half(4)], way: [half(8), half(10), half(12)], colour: half(0x10) as u16, sinks: bytes[0x12] as i8 }
    }

    fn write(&self, bytes: &mut [u8]) {
        let mut half = |at: usize, v: i16| bytes[at..at + 2].copy_from_slice(&v.to_le_bytes());
        for i in 0..3 {
            half(2 * i, self.place[i]);
            half(8 + 2 * i, self.way[i]);
        }
        half(0x10, self.colour as i16);
        bytes[0x12] = self.sinks as u8;
    }
}

struct Look {
    picture: u8,
    size: i32,
    grows: i32,
    ages_by: i32,
    trembles: i32,
    sinks: i32,
    colour: u16,
    density: i32,
}

/// The room for all pictures. It is kept as bytes: an effect that comes to the place of one that was over at once finds the
/// pictures of others, in the original and so here.
#[derive(Clone, PartialEq, Eq)]
pub struct Room {
    pub bytes: Vec<u8>,
    /// Begin and length; both 0 where there is none.
    pub blocks: Vec<(u32, u16)>,
}

impl std::fmt::Debug for Room {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.blocks.iter().enumerate().filter(|(_, block)| **block != (0, 0)).collect::<Vec<_>>())
    }
}

impl Room {
    pub const BYTES: u32 = 0x1_4000;
    pub const BLOCKS: usize = 200;

    fn new() -> Room {
        Room { bytes: vec![0; Self::BYTES as usize], blocks: vec![(0, 0); Self::BLOCKS] }
    }

    fn give_back(&mut self, at: Option<u32>) {
        if let Some(block) = self.blocks.iter_mut().find(|block| block.1 != 0 && Some(block.0) == at) {
            *block = (0, 0);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Free,
    Used,
    /// Used, and not to be taken away for a newer one.
    Kept,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Lives,
    /// Has nothing of its own, and goes in its next step.
    Over,
    /// The shot it hung on is gone. What is there fades.
    Alone,
}

/// A ring that gets wider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Circle {
    pub is_on: bool,
    pub parts: i16,
    pub radius: i16,
    pub grows: i16,
    pub slows: i16,
    pub width: i16,
    pub narrows: i16,
    pub age: i16,
    pub ages_by: i16,
    pub colour: u16,
}

/// All there is to an effect but its number and what it does to others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cloud {
    /// Its place among the fifty.
    pub at: u8,
    pub number: i32,
    /// Where its pictures lie, and for how many there is room.
    pub pieces: Option<u32>,
    pub most: i32,
    pub count: i16,
    pub state: State,
    pub steps: i32,
    pub place: [i16; 3],
    pub before: [i16; 3],
    /// The direction it goes in, 128 long.
    pub way: [i16; 3],
    /// What it hangs on, and where it is from there.
    pub on: Option<ThingId>,
    pub offset: [i16; 3],
    /// Turns with what it hangs on.
    pub turns_along: bool,
    pub fades: bool,
    pub colour: u16,
    pub recipe: Option<usize>,
    pub points: Option<u32>,
    pub point_count: i16,
    pub points_age: u16,
    pub points_age_by: i16,
    pub point_size: u8,
    pub circle: Circle,
    /// The ring lies on the ground.
    pub is_flat: bool,
    /// Shows this number, in the colour of a side, or in green for what is gained.
    pub shows: i32,
    pub is_gain: bool,
}

/// What the last effect leaves at its place for the next one. After one that was over at once its count goes on, and whether the
/// last one turned along is asked before the new one says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Left {
    pub state: State,
    pub count: i16,
    pub turns_along: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clouds {
    /// The fifty places, the next one to be taken first, and how many of them can be taken.
    pub queue: [(u8, Use); PLACES],
    pub open: usize,
    pub room: Room,
    /// All that are there, the oldest first.
    pub row: Vec<ThingId>,
    pub of: BTreeMap<ThingId, Cloud>,
    pub left: [Left; PLACES],
    /// The colour of the smoke behind something that flies.
    pub smoke: u16,
    /// While the computer tries out shots, effects have no pictures.
    pub are_off: bool,
    /// Steps since there was no effect, from [`Clouds::FIRST_STEP`] on. The original counts them and has no use for them; but see
    /// `without_recipe`.
    pub steps: i32,
}

impl Clouds {
    pub const FIRST_STEP: i32 = 1000;
}

impl Default for Clouds {
    fn default() -> Self {
        Clouds {
            queue: std::array::from_fn(|i| (i as u8, Use::Free)),
            open: PLACES,
            room: Room::new(),
            row: Vec::new(),
            of: BTreeMap::new(),
            left: [Left::default(); PLACES],
            smoke: 0,
            are_off: false,
            steps: Clouds::FIRST_STEP,
        }
    }
}

/// Something an explosion is made of, begun at a certain step.
#[derive(Debug, Clone, Copy)]
enum Part {
    Sparks { count: i32, colour: [i32; 3], up: i32, out: i32, sinks: i32, size: i32 },
    /// Pieces that fly away with smoke behind them.
    Trails { count: i32, up: i32, out: i32, sinks: i32, colour: [i32; 3], size: i32, size_by_lot: i32, fades: bool },
    Ring { radius: i32, grows: i32, slows: i32, width: i32, narrows: i32, ages_by: i32, colour: [i32; 3], height: i32, is_flat: bool },
    Smoke { count: i32, up: i32, out: i32, trembles: i32, sinks: i32, ages_by: i32, size: i32, grows: i32, density: i32 },
    Puffs { count: i32, up: i32, out: i32, trembles: i32, sinks: i32, ages_by: i32, colour: [i32; 3], size: i32, grows: i32, density: i32, fades: bool },
}

/// What the nineteen explosions are made of: the step in which a part begins, and the part.
const RECIPES: [&[(i32, Part)]; 19] = [
    &[
        (1, Sparks { count: 70, colour: [4, 3, 0], up: 5, out: 4, sinks: 20, size: 4 }),
        (0, Sparks { count: 70, colour: [16, 0, 0], up: 4, out: 3, sinks: 20, size: 4 }),
        (1, Smoke { count: 4, up: 0, out: 10, trembles: 25, sinks: 0, ages_by: 10, size: 12, grows: 15, density: 10 }),
        (2, Smoke { count: 4, up: 20, out: 10, trembles: 25, sinks: 0, ages_by: 6, size: 10, grows: 15, density: 10 }),
        (2, Puffs { count: 6, up: 10, out: 10, trembles: 0, sinks: 0, ages_by: 3, colour: [16, 16, 16], size: 10, grows: 15, density: 8, fades: false }),
    ],
    &[
        (0, Sparks { count: 70, colour: [3, 2, 0], up: 3, out: 7, sinks: 10, size: 4 }),
        (2, Trails { count: 5, up: 200, out: 200, sinks: 20, colour: [8, 8, 8], size: 3, size_by_lot: 2, fades: false }),
        (2, Smoke { count: 4, up: 10, out: 10, trembles: 45, sinks: 0, ages_by: 3, size: 13, grows: 13, density: 15 }),
        (0, Puffs { count: 10, up: 10, out: 10, trembles: 35, sinks: 0, ages_by: 3, colour: [16, 16, 16], size: 8, grows: 16, density: 16, fades: false }),
    ],
    &[
        (2, Sparks { count: 60, colour: [15, 15, 15], up: 3, out: 1, sinks: 30, size: 4 }),
        (1, Ring { radius: 0, grows: 100, slows: 5, width: 20, narrows: 0, ages_by: 9, colour: [14, 14, 15], height: -500, is_flat: false }),
        (2, Ring { radius: 0, grows: 50, slows: 5, width: 20, narrows: 0, ages_by: 6, colour: [14, 14, 15], height: -500, is_flat: false }),
        (4, Ring { radius: 20, grows: 100, slows: 10, width: 20, narrows: 0, ages_by: 6, colour: [14, 14, 15], height: -500, is_flat: false }),
        (2, Puffs { count: 10, up: 90, out: 20, trembles: 25, sinks: 26, ages_by: 3, colour: [8, 8, 8], size: 0, grows: 2, density: 20, fades: true }),
    ],
    &[
        (0, Smoke { count: 7, up: 20, out: 20, trembles: 20, sinks: 0, ages_by: 4, size: 15, grows: 20, density: 16 }),
        (0, Smoke { count: 7, up: 0, out: 20, trembles: 20, sinks: 4, ages_by: 4, size: 15, grows: 20, density: 16 }),
        (4, Puffs { count: 5, up: 20, out: 20, trembles: 20, sinks: 0, ages_by: 4, colour: [16, 16, 16], size: 15, grows: 20, density: 16, fades: false }),
        (4, Puffs { count: 5, up: 20, out: 20, trembles: 20, sinks: 4, ages_by: 4, colour: [16, 16, 16], size: 15, grows: 20, density: 16, fades: false }),
    ],
    &[
        (0, Ring { radius: 20, grows: 75, slows: 0, width: 20, narrows: 60, ages_by: 1, colour: [4, 2, 10], height: 100, is_flat: false }),
        (0, Puffs { count: 10, up: 10, out: 10, trembles: 15, sinks: 2, ages_by: 1, colour: [4, 1, 16], size: 9, grows: 30, density: 31, fades: true }),
        (0, Puffs { count: 10, up: 20, out: 10, trembles: 10, sinks: 2, ages_by: 1, colour: [4, 1, 9], size: 8, grows: 19, density: 16, fades: true }),
    ],
    &[
        (0, Ring { radius: 40, grows: 50, slows: 1, width: 20, narrows: 10, ages_by: 20, colour: [7, 7, 7], height: 0, is_flat: false }),
    ],
    &[
        (1, Smoke { count: 6, up: 10, out: 10, trembles: 25, sinks: 0, ages_by: 7, size: 10, grows: 15, density: 15 }),
        (2, Puffs { count: 6, up: 10, out: 10, trembles: 0, sinks: 0, ages_by: 3, colour: [20, 16, 16], size: 10, grows: 15, density: 8, fades: false }),
    ],
    &[
        (0, Sparks { count: 100, colour: [6, 2, 0], up: 1, out: 2, sinks: 6, size: 5 }),
        (0, Sparks { count: 100, colour: [6, 2, 0], up: 2, out: 1, sinks: 7, size: 4 }),
        (0, Puffs { count: 8, up: 20, out: 10, trembles: 25, sinks: 2, ages_by: 7, colour: [10, 12, 14], size: 16, grows: -8, density: 16, fades: false }),
        (0, Puffs { count: 4, up: 10, out: 10, trembles: 25, sinks: 4, ages_by: 7, colour: [17, 6, 0], size: 16, grows: -7, density: 16, fades: true }),
    ],
    &[
        (4, Sparks { count: 100, colour: [16, 16, 16], up: 4, out: 2, sinks: 0, size: 4 }),
        (12, Ring { radius: 0, grows: 200, slows: 0, width: 20, narrows: 10, ages_by: 9, colour: [14, 14, 15], height: 600, is_flat: false }),
        (13, Ring { radius: 0, grows: 150, slows: 0, width: 20, narrows: 10, ages_by: 9, colour: [14, 14, 15], height: 600, is_flat: false }),
        (0, Puffs { count: 20, up: 0, out: 10, trembles: 30, sinks: -10, ages_by: 6, colour: [12, 12, 12], size: 18, grows: -10, density: 20, fades: true }),
        (0, Puffs { count: 8, up: 0, out: 10, trembles: 25, sinks: 0, ages_by: 7, colour: [16, 16, 16], size: 13, grows: 0, density: 16, fades: true }),
    ],
    &[
        (0, Ring { radius: 0, grows: 50, slows: 0, width: 0, narrows: 20, ages_by: 3, colour: [7, 7, 15], height: 0, is_flat: true }),
        (3, Ring { radius: 0, grows: 50, slows: 0, width: 0, narrows: 20, ages_by: 3, colour: [11, 6, 15], height: 0, is_flat: true }),
        (5, Ring { radius: 0, grows: 50, slows: 0, width: 0, narrows: 10, ages_by: 3, colour: [15, 6, 15], height: 0, is_flat: true }),
        (0, Puffs { count: 15, up: 0, out: 0, trembles: 50, sinks: 0, ages_by: 6, colour: [11, 7, 15], size: 3, grows: -3, density: 15, fades: true }),
    ],
    &[
        (0, Ring { radius: 0, grows: 25, slows: 0, width: 0, narrows: 5, ages_by: 14, colour: [10, 7, 15], height: 0, is_flat: true }),
        (3, Ring { radius: 0, grows: 25, slows: 0, width: 0, narrows: 5, ages_by: 14, colour: [11, 6, 15], height: 0, is_flat: true }),
    ],
    &[
        (0, Ring { radius: 0, grows: 50, slows: 0, width: 0, narrows: 10, ages_by: 10, colour: [10, 7, 15], height: 0, is_flat: true }),
        (3, Ring { radius: 0, grows: 50, slows: 0, width: 0, narrows: 10, ages_by: 7, colour: [11, 6, 15], height: 0, is_flat: true }),
    ],
    &[
        (0, Ring { radius: 0, grows: 50, slows: -2, width: 0, narrows: 20, ages_by: 4, colour: [10, 7, 15], height: 0, is_flat: true }),
        (3, Ring { radius: 0, grows: 50, slows: -6, width: 0, narrows: 20, ages_by: 2, colour: [11, 6, 15], height: 0, is_flat: true }),
        (5, Ring { radius: 0, grows: 15, slows: 0, width: 0, narrows: 6, ages_by: 7, colour: [11, 6, 15], height: 0, is_flat: true }),
    ],
    &[
        (2, Ring { radius: 2, grows: 75, slows: -2, width: 6, narrows: 25, ages_by: 4, colour: [15, 7, 0], height: 0, is_flat: true }),
        (0, Ring { radius: 8, grows: 85, slows: -3, width: 0, narrows: 21, ages_by: 4, colour: [15, 2, 0], height: 0, is_flat: true }),
        (5, Ring { radius: 2, grows: 70, slows: -2, width: 0, narrows: 30, ages_by: 4, colour: [15, 10, 5], height: 0, is_flat: true }),
        (0, Smoke { count: 6, up: 0, out: 0, trembles: 25, sinks: 0, ages_by: 5, size: 4, grows: 10, density: 13 }),
        (0, Puffs { count: 4, up: 0, out: 0, trembles: 30, sinks: 0, ages_by: 7, colour: [12, 9, 0], size: 7, grows: -4, density: 20, fades: true }),
        (0, Puffs { count: 3, up: 0, out: 0, trembles: 15, sinks: 0, ages_by: 10, colour: [16, 16, 16], size: 5, grows: -4, density: 16, fades: true }),
    ],
    &[
        (0, Sparks { count: 70, colour: [5, 2, 0], up: 3, out: 2, sinks: 30, size: 4 }),
        (0, Ring { radius: 0, grows: 95, slows: -2, width: 0, narrows: 41, ages_by: 8, colour: [13, 10, 4], height: 100, is_flat: false }),
        (0, Smoke { count: 10, up: 60, out: 0, trembles: 30, sinks: 18, ages_by: 6, size: 2, grows: 14, density: 15 }),
        (0, Puffs { count: 8, up: 60, out: 0, trembles: 30, sinks: 18, ages_by: 6, colour: [16, 16, 16], size: 2, grows: 14, density: 10, fades: false }),
    ],
    &[
        (0, Sparks { count: 70, colour: [5, 2, 0], up: 5, out: 3, sinks: 30, size: 4 }),
        (0, Ring { radius: 0, grows: 140, slows: -3, width: 0, narrows: 55, ages_by: 10, colour: [15, 13, 7], height: 100, is_flat: false }),
        (4, Ring { radius: 0, grows: 140, slows: -3, width: 0, narrows: 55, ages_by: 12, colour: [15, 13, 7], height: 300, is_flat: false }),
        (8, Ring { radius: 0, grows: 140, slows: -3, width: 0, narrows: 55, ages_by: 15, colour: [15, 13, 7], height: 600, is_flat: false }),
        (0, Smoke { count: 5, up: 90, out: 0, trembles: 45, sinks: 32, ages_by: 13, size: 10, grows: -8, density: 15 }),
        (3, Smoke { count: 4, up: 90, out: 0, trembles: 45, sinks: 32, ages_by: 12, size: 10, grows: -8, density: 16 }),
        (2, Puffs { count: 2, up: 90, out: 0, trembles: 45, sinks: 32, ages_by: 12, colour: [13, 13, 6], size: 10, grows: 10, density: 8, fades: false }),
    ],
    &[
        (0, Trails { count: 7, up: 200, out: 200, sinks: 20, colour: [17, 8, 3], size: 3, size_by_lot: 2, fades: true }),
        (2, Smoke { count: 6, up: 20, out: 20, trembles: 45, sinks: 18, ages_by: 11, size: 13, grows: 13, density: 15 }),
        (8, Puffs { count: 6, up: 30, out: 10, trembles: 35, sinks: 4, ages_by: 2, colour: [5, 5, 5], size: 6, grows: 23, density: 12, fades: false }),
    ],
    &[
        (0, Ring { radius: 0, grows: 25, slows: 0, width: 0, narrows: 7, ages_by: 16, colour: [16, 22, 15], height: 0, is_flat: true }),
    ],
    &[
        (0, Ring { radius: 0, grows: 40, slows: 0, width: 0, narrows: 10, ages_by: 8, colour: [16, 0, 0], height: 0, is_flat: true }),
        (2, Ring { radius: 0, grows: 40, slows: 0, width: 0, narrows: 10, ages_by: 8, colour: [17, 8, 0], height: 0, is_flat: true }),
        (3, Ring { radius: 0, grows: 40, slows: 0, width: 0, narrows: 10, ages_by: 8, colour: [21, 20, 6], height: 0, is_flat: true }),
    ],
];

/// Room for how many pictures an effect of this number has.
fn most_pieces(number: i32) -> i32 {
    match number {
        5 | 6 | 0xf => 5,
        9 => 4,
        10 | 0x1c => 3,
        0x10 | 0x12 | 0x17 | 0x24..=0x26 => 6,
        0x11 | 0x35 | 0x3d => 10,
        7 | 0xc | 0x16 => 15,
        0xd => 20,
        2 | 0x13..=0x15 | 0x3c | 0x5d..=0x5f => 30,
        8 => 35,
        4 | 0xb | 0x23 | 0x3b => 40,
        0xe => 50,
        0x1b | 0x3a => 60,
        0x22 => 90,
        0x21 => 120,
        _ => 1,
    }
}

/// Which explosion an effect of this number is.
fn recipe_of(number: i32) -> Option<usize> {
    Some(match number {
        0x3e | 0x42 | 0x43 | 0x46 | 0x4f | 0x54 | 0x57 | 0x62 => 0,
        0x44 | 0x45 | 0x4d | 0x4e | 0x50..=0x53 => 1,
        0xe => 2,
        0x58 | 0x5a => 3,
        0x60 => 4,
        0x1e | 0x1f => 5,
        0x47 | 0x4a => 6,
        0x56 => 7,
        0x5b => 8,
        0x39 => 9,
        0x36 => 10,
        0x37 => 11,
        0x38 => 12,
        0x4b => 13,
        0x4c | 0x55 => 14,
        0x59 => 15,
        0x48 | 0x49 => 16,
        0x3f => 17,
        0x40 => 18,
        _ => return None,
    })
}

/// A little picture of a sort when it is new.
fn new_piece(world: &mut World, piece: &mut Piece, sort: i32, place: [i16; 3], way: [i16; 3]) {
    (piece.place, piece.way, piece.sort, piece.picture, piece.age) = (place, way, sort as u8, 0, 0);
    let mut look = |picture, size, grows, ages_by, trembles, sinks, colour, density| {
        piece.look(Look { picture, size, grows, ages_by, trembles, sinks, colour, density });
    };
    let mut turns_by = None;
    match sort {
        0 => {
            look(0, 0, 0, 1, 0, 0, PLAIN, 0x10);
            piece.age = 0xff;
            return;
        }
        1 => look(0, 0, 0, 1, 0, 0, PLAIN, 0x10),
        2 => look(0, 0x10, 100, 0xf, 0, 0, PLAIN, 0x10),
        3 => look(1, 10, 0x1e, 5, -0x6a, -0x1e, 0x294f, 0x10),
        4 => { look(1, 4, 4, 7, 0x28, 0, 0x1cea, 0xc); turns_by = Some(10) }
        5 => look(3, 0, 2, 5, 3, -1, 0x6405, 0x1f),
        6 => look(0, 4, 0, 2, 10, 0x1e, PLAIN, 0x10),
        7 => look(1, 4, 0, 1, 0, 2, PLAIN, 0x10),
        8 => { look(1, 3, 4, 5, 0x14, -5, 0x14a5, 0x10); turns_by = Some(10) }
        9 => look(0, 1, -1, 0x13, 3, 0, PLAIN, 0x10),
        10 => { look(0, 1, -1, 9, 3, 0, PLAIN, 0x10); piece.age = 0x32 }
        0xb => look(1, 2, 0, 0x14, 10, -5, PLAIN, 0x10),
        0xc => look(0, 1, -1, 10, 1, 6, 0x5294, 0x1f),
        0xd => look(1, 1, 1, 0x12, 3, 0, 0x6405, 0x10),
        0xe => look(0, 4, -4, 0x13, 10, 0, PLAIN, 0x10),
        0xf => look(1, 1, 0, 0x14, 5, 10, PLAIN, 0x10),
        0x10 => look(1, 1, 2, 2, 0x32, 10, PLAIN, 0x10),
        0x11 => look(1, 4, 2, 0x19, 0x14, -5, PLAIN, 0x10),
        0x12 => look(1, 0, 2, 0xf, 5, -2, PLAIN, 8),
        0x13 => look(1, 0x18, 0x24, 7, 0x28, -0x14, PLAIN, 0x10),
        0x14 => { look(1, 2, 6, 8, 0x1e, 0, PLAIN, 0x10); turns_by = Some(2) }
        0x15 => { look(1, 1, 2, 0x1e, 0x14, 0, PLAIN, 0x10); turns_by = Some(2) }
        0x16 | 0x19 => look(1, 1, -1, 0x14, 0, 0, PLAIN, 8),
        0x17 => { look(0, 2, -2, 10, 10, 0, PLAIN, 0x10); turns_by = Some(world.random.below(0x14) - 10) }
        0x18 => { look(1, 2, 4, 5, 0x14, 0, 0x14a5, 0x10); turns_by = Some(world.random.below(0x14) - 10) }
        0x1a => { look(0, 0, 3, 9, 10, 0, PLAIN, 0x16); turns_by = Some(world.random.below(10) - 5) }
        0x1b => look(0, 1, -1, 10, 10, 5, PLAIN, 0x20),
        0x1c => {
            let ages_by = world.random.below(0x14) + 8;
            look(0, 0, 0xc, ages_by, 0x1e, 0, PLAIN, 0x16);
            turns_by = Some(world.random.below(10) - 5);
        }
        0x1d => look(0, 1, 0, 5, 0, 0, PLAIN, 0x1f),
        0x1e => look(1, 4, 4, 7, 0x28, 0, world.clouds.smoke, 0xc),
        // Red, yellow and green clouds of gas.
        0x1f => look(1, 4, 10, 8, 0x28, 0, rgb([0, 0xf, 0x14]), 0xf),
        0x20 => look(1, 4, 10, 8, 0x28, 0, rgb([2, 0x16, 0]), 0xf),
        0x21 => look(1, 4, 10, 8, 0x28, 0, rgb([0x16, 3, 0]), 0xf),
        0x23 => look(4, 1, 1, 1, 10, 0, 0x6739, 0x40),
        0x24 => { look(1, 2, -1, 10, 5, 2, 0x3def, 8); turns_by = Some(2) }
        0x2c => { look(1, 2, 10, 1, 10, 0, 0x6739, 8); turns_by = Some(10) }
        0x2d => { look(1, 1, 4, 3, 5, 0, 0x294a, 0x10); turns_by = Some(10) }
        0x2e => { look(1, 1, 4, 3, 5, 0, 0x14a5, 0x10); turns_by = Some(10) }
        0x2f => look(1, 1, 1, 2, 5, 10, PLAIN, 0x10),
        // Others keep the look of what was there.
        _ => {}
    }
    if let Some(by) = turns_by {
        piece.turns_by = by as i8;
    }
}

fn rgb([red, green, blue]: [i32; 3]) -> u16 {
    ((red * 32 + green) * 32 + blue) as u16
}

/// Cosine and sine of an angle, 4096 for a whole.
fn wave(angle: i32) -> [i32; 2] {
    const WHOLE: f64 = 4096.0;
    const TURN: f64 = std::f32::consts::TAU as f64;
    const STEP: f64 = 0.000_766_990_405_273_437_5;
    [(f64::from(angle) / WHOLE * TURN).cosine(), (f64::from(angle * 2) * STEP).sine()].map(|part| (part * WHOLE) as i32)
}

/// The same with 256 for a whole, for an angle of which 1608 are half a turn.
fn small_wave(angle: i32) -> [i32; 2] {
    wave(i32::from(angle as i16) * 5 >> 1).map(|part| i32::from((part >> 4) as i16))
}

fn plus(a: [i16; 3], b: [i32; 3]) -> [i16; 3] {
    [0, 1, 2].map(|i| (i32::from(a[i]) + b[i]) as i16)
}

fn half_way(a: [i16; 3], b: [i16; 3]) -> [i16; 3] {
    [0, 1, 2].map(|i| ((i32::from(a[i]) + i32::from(b[i])) / 2) as i16)
}

/// One of `count` by lot; nothing is drawn for one of none.
fn lot(world: &mut World, count: i32) -> i32 {
    if count == 0 { 0 } else { world.random.below(count) }
}

/// What is known when an effect is made.
#[derive(Clone, Copy)]
struct Plan {
    number: i32,
    place: [i16; 3],
    way: [i16; 3],
    reach: i32,
    force: i32,
    damage: i32,
    on: Option<ThingId>,
    offset: [i16; 3],
}

const HARMLESS: Plan = Plan { number: 0, place: [0; 3], way: [0; 3], reach: 1000, force: 1, damage: 2, on: None, offset: [0; 3] };

/// Something bursts. `None` when all places are kept by others.
pub fn burst(world: &mut World, number: i32, place: [i16; 3], reach: i32, force: i32, damage: i32) -> Option<ThingId> {
    make(world, Plan { number, place, reach, force, damage, ..HARMLESS })
}

fn picture(world: &mut World, number: i32, place: [i16; 3]) -> Option<ThingId> {
    make(world, Plan { number, place, ..HARMLESS })
}

/// 128 in a direction.
fn towards(rise: i32, heading: i32) -> [i16; 3] {
    let ([cos, up], [x, z]) = (wave(rise), wave(heading));
    let way = [x * cos / 4096, up, z * cos / 4096];
    let length = f64::from(way.iter().map(|v| v * v).sum::<i32>()).sqrt() as i32;
    if length == 0 { [128, 0, 0] } else { way.map(|v| (v * 128 / length) as i16) }
}

/// A cloud at a place, or on something and going along with it.
pub fn puff(world: &mut World, number: i32, on: Option<ThingId>, offset: [i16; 3], rise: i16, heading: i16, turns_along: bool) -> Option<ThingId> {
    let at = take_place(world)?;
    let turned = world.clouds.left[usize::from(at)].turns_along;
    let place = on.map_or(offset, |on| spot_on(world, on, offset, turned));
    let id = make_at(world, at, Plan { number, place, way: towards(rise.into(), heading.into()), on, offset, ..HARMLESS }, most_pieces(number));
    if let Some(cloud) = world.clouds.of.get_mut(&id) {
        cloud.turns_along = turns_along;
    }
    Some(id)
}

/// Smoke from a place, in a direction that is counted the other way round.
pub fn smoke(world: &mut World, number: i32, place: [i16; 3], rise: i16, heading: i16) -> Option<ThingId> {
    make(world, Plan { number, place, way: towards(rise.into(), -i32::from(heading)), ..HARMLESS })
}

/// A number that rises: what somebody has lost or gained.
pub fn number(world: &mut World, place: [i16; 3], side: i32, shows: i32, is_gain: bool) {
    const NUMBER: i32 = 0x35;
    const GREEN: u16 = 0x6405;
    /// Red, green and blue of 256 for every side.
    const SIDES: [[i32; 3]; 7] = [[70, 240, 70], [70, 240, 240], [70, 70, 240], [255, 255, 255], [240, 70, 70], [240, 240, 70], [255, 32, 255]];
    let Some(id) = picture(world, NUMBER, place) else { return };
    let Some(cloud) = world.clouds.of.get_mut(&id) else { return };
    if cloud.pieces.is_none() {
        return;
    }
    (cloud.shows, cloud.is_gain) = (shows, is_gain);
    let colour = if is_gain { GREEN } else { rgb(SIDES[side as usize % SIDES.len()].map(|part| part / 8)) };
    change(world, id, 0, |piece| piece.colour = colour);
}

/// The first effect that hangs on this ends.
pub fn end_trail(world: &mut World, on: ThingId) {
    if let Some(&id) = world.clouds.row.iter().find(|id| world.clouds.of[id].on == Some(on)) {
        world.thing_mut(id).gone = true;
    }
}

fn spot_on(world: &World, on: ThingId, offset: [i16; 3], turns_along: bool) -> [i16; 3] {
    let body = &world.thing(on).body;
    let mut from = Vector::of(offset);
    if turns_along {
        from = body.rotation * from;
    }
    (Vector::of(body.place.whole()) + from).whole()
}

/// Takes the next of the fifty places, whoever is there.
fn take_place(world: &mut World) -> Option<u8> {
    if world.clouds.open == 0 {
        return None;
    }
    let (place, used) = world.clouds.queue[0];
    if used != Use::Free {
        if let Some(id) = at_place(world, place) {
            crate::round::take_out(world, id);
        }
    }
    let clouds = &mut world.clouds;
    let open = clouds.open;
    clouds.queue[..open].rotate_left(1);
    clouds.queue[open - 1] = (place, Use::Used);
    Some(place)
}

/// Which of the fifty places an effect has.
pub fn place_of(world: &World, id: ThingId) -> Option<u8> {
    world.clouds.of.get(&id).map(|cloud| cloud.at)
}

pub fn at_place(world: &World, place: u8) -> Option<ThingId> {
    world.clouds.row.iter().copied().find(|id| world.clouds.of[id].at == place)
}

/// A thing that is asked for again after something has happened. With many effects at once one of them may have lost its place to a
/// newer one by then, and that one is meant from then on.
#[derive(Debug, Clone, Copy)]
pub struct Known {
    id: ThingId,
    place: Option<u8>,
}

impl Known {
    pub fn new(world: &World, id: ThingId) -> Known {
        Known { id, place: place_of(world, id) }
    }

    pub fn now(self, world: &World) -> Option<ThingId> {
        if world.exists(self.id) { Some(self.id) } else { at_place(world, self.place?) }
    }
}

/// Is not taken away for a newer one.
fn keep(world: &mut World, id: ThingId) {
    let at = world.clouds.of[&id].at;
    let clouds = &mut world.clouds;
    let Some(i) = clouds.queue.iter().position(|(place, _)| *place == at) else { return };
    let open = clouds.open;
    if open == 0 {
        return;
    }
    if i < open {
        clouds.queue[i..open].rotate_left(1);
    }
    clouds.queue[open - 1] = (at, Use::Kept);
    clouds.open -= 1;
}

/// An effect leaves the world: its place is the next to be taken.
pub(crate) fn ended(world: &mut World, id: ThingId) {
    let clouds = &mut world.clouds;
    let Some(cloud) = clouds.of.remove(&id) else { return };
    clouds.row.retain(|&other| other != id);
    if clouds.row.is_empty() {
        clouds.steps = Clouds::FIRST_STEP;
    }
    clouds.room.give_back(cloud.pieces);
    clouds.room.give_back(cloud.points);
    clouds.left[usize::from(cloud.at)] = Left { state: cloud.state, count: cloud.count, turns_along: cloud.turns_along };
    let Some(i) = clouds.queue.iter().position(|(place, _)| *place == cloud.at) else { return };
    if clouds.queue[i].1 != Use::Free {
        clouds.queue[..=i].rotate_right(1);
        clouds.queue[0] = (cloud.at, Use::Free);
        if clouds.open <= i {
            clouds.open += 1;
        }
    }
}

/// Room for pictures: behind the blocks that are in the way. When the end is reached the oldest effect loses its own, but this one
/// gets none any more.
fn room_for(world: &mut World, bytes: u32) -> Option<u32> {
    const TRIES: i32 = 4;
    let none = (0, 0);
    let free = world.clouds.room.blocks.iter().position(|block| *block == none)?;
    let (mut at, mut tries) = (0, 0);
    while tries < TRIES {
        let in_the_way = world.clouds.room.blocks.iter().find(|block| **block != none && (at..=at + bytes).contains(&block.0));
        let mut goes_on = false;
        if let Some(&(start, length)) = in_the_way {
            at = start + u32::from(length);
            goes_on = true;
        }
        if at + bytes >= Room::BYTES {
            drop_oldest(world);
            tries += 1;
            goes_on = true;
        }
        if !goes_on {
            world.clouds.room.blocks[free] = (at, bytes as u16);
            return Some(at);
        }
    }
    None
}

/// The oldest effect that is not kept loses its pictures. It stays the oldest until its next step.
fn drop_oldest(world: &mut World) {
    let clouds = &world.clouds;
    let Some(&(place, _)) = clouds.queue[..clouds.open].iter().find(|(_, used)| *used == Use::Used) else { return };
    let Some(id) = at_place(world, place) else { return };
    let clouds = &mut world.clouds;
    let cloud = clouds.of.get_mut(&id).expect("an effect in the row");
    clouds.room.give_back(cloud.pieces.take());
    clouds.room.give_back(cloud.points.take());
    cloud.point_count = 0;
    world.thing_mut(id).gone = true;
}

pub fn piece(world: &World, id: ThingId, i: i32) -> Option<Piece> {
    let at = world.clouds.of.get(&id)?.pieces? + i as u32 * Piece::BYTES;
    Some(Piece::read(world.clouds.room.bytes.get(at as usize..(at + Piece::BYTES) as usize)?))
}

fn change(world: &mut World, id: ThingId, i: i32, with: impl FnOnce(&mut Piece)) {
    let Some(mut now) = piece(world, id, i) else { return };
    with(&mut now);
    let at = world.clouds.of[&id].pieces.expect("just read") + i as u32 * Piece::BYTES;
    now.write(&mut world.clouds.room.bytes[at as usize..(at + Piece::BYTES) as usize]);
}

pub fn point(world: &World, id: ThingId, i: i32) -> Option<Point> {
    let at = world.clouds.of.get(&id)?.points? + i as u32 * Point::BYTES;
    Some(Point::read(world.clouds.room.bytes.get(at as usize..(at + Point::BYTES) as usize)?))
}

fn put_point(world: &mut World, id: ThingId, i: i32, point: Point) {
    let Some(at) = world.clouds.of.get(&id).and_then(|cloud| cloud.points) else { return };
    let at = (at + i as u32 * Point::BYTES) as usize;
    point.write(&mut world.clouds.room.bytes[at..at + Point::BYTES as usize]);
}

/// More pictures of a sort, as long as there is room.
fn add(world: &mut World, id: ThingId, count: i32, sort: i32, place: [i16; 3], way: [i32; 3]) {
    for _ in 0..count {
        let Some(cloud) = world.clouds.of.get(&id) else { return };
        if cloud.pieces.is_none() || cloud.most <= i32::from(cloud.count) {
            return;
        }
        // Where none of its own ones is free it looks on behind them, to the end of the room. The original goes on even there and
        // writes over other things; here such a picture is lost, but counted.
        let free = (0..).map_while(|i| piece(world, id, i).map(|piece| (i, piece))).find(|(_, piece)| piece.age >= GONE);
        let mut new = free.map(|(_, piece)| piece).unwrap_or_default();
        new_piece(world, &mut new, sort, place, way.map(|v| v as i16));
        if let Some((free, _)) = free {
            change(world, id, free, |piece| *piece = new);
        }
        cloud_mut(world, id).count += 1;
    }
}

fn remove(world: &mut World, id: ThingId, i: i32) {
    if world.clouds.of[&id].pieces.is_some() {
        change(world, id, i, |piece| piece.age = GONE);
        cloud_mut(world, id).count -= 1;
    }
}

fn cloud_mut(world: &mut World, id: ThingId) -> &mut Cloud {
    world.clouds.of.get_mut(&id).expect("an effect")
}

fn make(world: &mut World, plan: Plan) -> Option<ThingId> {
    let most = most_pieces(plan.number);
    make_with(world, plan, most)
}

fn make_with(world: &mut World, plan: Plan, most: i32) -> Option<ThingId> {
    let at = take_place(world)?;
    Some(make_at(world, at, plan, most))
}

fn make_at(world: &mut World, at: u8, plan: Plan, most: i32) -> ThingId {
    /// They have no number in the list of all things.
    const NAMELESS: i32 = -1;
    /// An effect that is only there to make others.
    const SEVERAL: i32 = 3;
    let Plan { number, place, way, reach, force, damage, on, offset } = plan;
    let reaches = effects::REACHING.contains(&number);
    let mut body = Body::stiff(0.0, if reaches { Shape::Ball { radius: reach as f32 } } else { Shape::Ball { radius: 0.0 } });
    (body.settles, body.hollow) = (false, reaches);
    let (reach, force, damage) = if reaches { (reach, force, damage) } else { (0, 0, 0) };
    let mut thing = Thing::new(NAMELESS, Kind::Effect(Effect { number, reach, force, damage, age: 0 }), body);
    thing.health = 100;
    thing.last_seen = [place[0], place[2]];
    let id = world.add(thing);
    if world.clouds.row.is_empty() {
        world.clouds.room.blocks.fill((0, 0));
    }
    world.clouds.row.push(id);
    let Left { state: left, count, .. } = world.clouds.left[usize::from(at)];
    let cloud = Cloud {
        at, number, pieces: None, most, count, state: State::Lives, steps: 0, place, before: place, way, on, offset, turns_along: false, fades: false,
        colour: 0, recipe: None, points: None, point_count: 0, points_age: 0, points_age_by: 0, point_size: 0, circle: Circle::default(), is_flat: false,
        shows: 0, is_gain: false,
    };
    world.clouds.of.insert(id, cloud);
    if number != 0 {
        let pieces = room_for(world, most as u32 * Piece::BYTES);
        cloud_mut(world, id).pieces = pieces;
    }
    if world.clouds.of[&id].pieces.is_none() || world.clouds.are_off {
        let cloud = cloud_mut(world, id);
        (cloud.most, cloud.count) = (0, 0);
    } else if left != State::Over {
        cloud_mut(world, id).count = 0;
        for i in 0..most {
            let mut blank = piece(world, id, i).expect("room for it");
            new_piece(world, &mut blank, 0, [0; 3], [0; 3]);
            change(world, id, i, |piece| *piece = blank);
        }
    }
    begin(world, id);
    // Those it began may have taken its own place, if nearly all others are kept. From here on that one is meant.
    let id = at_place(world, at).unwrap_or(id);
    if number == SEVERAL {
        return id;
    }
    light(world, id);
    let place = world.clouds.of[&id].place;
    let thing = world.thing_mut(id);
    thing.active = true;
    thing.body.place = Vector::of(place);
    thing.last_seen = [place[0], place[2]];
    enter_cell(world, id);
    id
}

/// Its first pictures.
fn begin(world: &mut World, id: ThingId) {
    let Cloud { at, number, most, place, way: [x, y, z], on, offset, .. } = world.clouds.of[&id];
    let way = [x, y, z].map(i32::from);
    let none = [0; 3];
    match number {
        1 => {
            for i in 0.min(most - 5)..most {
                // The last five are smoke.
                if i < most - 5 {
                    let z = lot(world, 500) - 250;
                    let y = lot(world, 200);
                    let x = lot(world, 500) - 250;
                    add(world, id, 1, 2, place, [x, y, z]);
                } else {
                    let z = lot(world, 40) - 20;
                    let y = lot(world, 30) + 10;
                    let x = lot(world, 40) - 20;
                    add(world, id, 1, 3, place, [x, y, z]);
                }
            }
        }
        2 => {
            let x = lot(world, 800) - 400;
            let y = lot(world, 200) + 200;
            let z = lot(world, 800) - 400;
            add(world, id, 3, 6, place, [x, y, z]);
            cloud_mut(world, id).colour = PLAIN;
        }
        3 => {
            for _ in 0..lot(world, 5) + 3 {
                picture(world, 2, place);
            }
            let id = at_place(world, at).unwrap_or(id);
            add(world, id, 1, 1, place, none);
            cloud_mut(world, id).state = State::Over;
        }
        4 => {
            let up = lot(world, 40) + 15;
            let colour = dark(world);
            for i in 0..most {
                let [cos, sin] = small_wave(i * 0x648 / most);
                let on_ring = plus(place, [cos * 200 / 256, 0, sin * 200 / 256]);
                add(world, id, 1, 7, on_ring, [0, up, 0]);
                change(world, id, i, |piece| {
                    piece.colour = colour;
                    piece.marks |= Piece::COLOURED;
                });
            }
            cloud_mut(world, id).fades = true;
        }
        5 => {
            add(world, id, most, 1, place, none);
            for i in 0..most {
                picture(world, 4, place);
                // Has it lost its place to one of them?
                if !world.clouds.of.contains_key(&id) {
                    return world.stops_here(Fault::EffectLost);
                }
                // It lasts as long as the first of them.
                let row = &world.clouds.row;
                let next = row.iter().position(|&other| other == id).and_then(|at| row.get(at + 1)).copied();
                match next.and_then(|next| piece(world, next, 0)) {
                    Some(first) if world.clouds.of[&id].pieces.is_some() => change(world, id, i, |piece| piece.ages_by = first.ages_by),
                    _ => world.stops_here(Fault::EffectLost),
                }
            }
        }
        6 => add(world, id, most, 8, place, none),
        7 | 8 | 0xb | 0xc => {
            jet(world, id, number, 6);
            if number == 0xb {
                cloud_mut(world, id).fades = true;
            }
        }
        9 => add(world, id, most, 0xb, place, none),
        10 => add(world, id, most, 0xc, place, way),
        0xd | 0x3d => {
            for _ in 0..most {
                let along = way.map(|v| v * 40 / 1024);
                let z = lot(world, 20) + along[2] - 10;
                let y = lot(world, 30) + 20 + along[1];
                let x = lot(world, 20) + along[0] - 10;
                add(world, id, 1, if number == 0xd { 0xf } else { 0x2f }, place, [x, y, z]);
            }
            cloud_mut(world, id).fades = true;
        }
        0xe => {
            let ground = world.ground.height(place[0], place[2]) as i16;
            cloud_mut(world, id).place[1] = ground;
        }
        0xf => {
            add(world, id, most, 0x11, place, none);
            cloud_mut(world, id).fades = true;
        }
        0x10..=0x12 | 0x24..=0x26 => {
            add(world, id, 1, 0x12, place, way.map(|v| v * 20 / 256));
            cloud_mut(world, id).fades = true;
        }
        0x13 => add(world, id, 2, 0x13, place, none),
        0x14..=0x17 | 0x22 => {
            let sort = match number {
                0x15 => 0x16,
                0x16 => 0x19,
                0x17 => 0x15,
                _ => 0x14,
            };
            add(world, id, 1, sort, place, none);
            cloud_mut(world, id).fades = true;
        }
        0x18 => {
            add(world, id, 1, 1, place, none);
            cloud_mut(world, id).circle = Circle { is_on: true, parts: 32, radius: 100, grows: 300, slows: -25, width: 200, narrows: -20, age: 0, ages_by: 6, colour: PLAIN };
            change(world, id, 0, |piece| piece.ages_by = 6);
        }
        0x19 | 0x1a | 0x1d => add(world, id, 1, 1, place, none),
        0x1b => {
            for i in 0..5 {
                add(world, id, 1, 0x1a, plus(place, way.map(|v| v * i / 5)), none);
            }
            keep(world, id);
        }
        0x1c => {
            add(world, id, 1, 2, place, none);
            change(world, id, 0, |piece| piece.look(Look { picture: 0, size: 1, grows: 0, ages_by: 0, trembles: 0, sinks: 0, colour: PLAIN, density: 0x10 }));
        }
        0x21 => {
            add(world, id, 1, 0x17, place, none);
            keep(world, id);
            puff(world, 0x22, on, offset, 0, 0, false);
        }
        0x23 => {
            add(world, id, 1, 0x1c, place, none);
            keep(world, id);
        }
        0x27..=0x34 => {
            add(world, id, 1, 1, place, none);
            change(world, id, 0, |piece| piece.ages_by = 20);
        }
        0x35 => {
            add(world, id, 1, 0x23, place, [0, 10, 0]);
            cloud_mut(world, id).fades = true;
            keep(world, id);
        }
        0x36..=0x38 => cloud_mut(world, id).is_flat = true,
        0x3a => {
            add(world, id, 1, 0x2c, place, [0, 100, 0]);
            keep(world, id);
        }
        0x3b | 0x3c => {
            add(world, id, 1, 0x2d, place, [0, 40, 0]);
            if number == 0x3b {
                keep(world, id);
            }
        }
        0x5d..=0x5f => {
            add(world, id, 5, number - 0x3e, place, none);
            cloud_mut(world, id).fades = true;
        }
        _ => {}
    }
    if let Some(recipe) = recipe_of(number) {
        let cloud = cloud_mut(world, id);
        cloud.recipe = Some(recipe);
        let place = cloud.place;
        add(world, id, 1, 1, place, none);
    }
}

fn dark(world: &mut World) -> u16 {
    let [red, green, blue] = [(); 3].map(|_| lot(world, 5) + 2);
    rgb([red, green, blue])
}

/// Three pictures along its way, for the flames before a barrel; some with more around them.
fn jet(world: &mut World, id: ThingId, number: i32, parts: i32) {
    let Cloud { place, way, .. } = world.clouds.of[&id];
    let way = way.map(i32::from);
    let sort = match number {
        0xb => 0xd,
        0xc => 0xe,
        _ => 9,
    };
    for i in 0..3 {
        add(world, id, 1, sort, plus(place, way.map(|v| v * i / parts)), way.map(|v| v / 3));
    }
    match number {
        8 => {
            for up in [16, -16] {
                let [x, y, z] = way.map(|v| v / 12);
                add(world, id, 1, 10, place, [x, up + y, z]);
            }
        }
        0xb => add(world, id, 1, sort, place, [0; 3]),
        _ => {}
    }
}

/// The sparks of balls of light and signal rockets.
fn light(world: &mut World, id: ThingId) {
    let Cloud { number, .. } = world.clouds.of[&id];
    let count = match number {
        0x1d => 10,
        0x27..=0x2b => 20,
        0x2e..=0x34 => 40,
        _ => 0,
    };
    // Written down first: who looks for room when there is none may be cleared out itself.
    cloud_mut(world, id).point_count = count;
    let points = if count == 0 { None } else { room_for(world, count as u32 * Point::BYTES) };
    let cloud = cloud_mut(world, id);
    cloud.points = points;
    if points.is_none() {
        cloud.points_age = GONE;
        return;
    }
    cloud.points_age_by = 5;
    if number == 0x1d {
        return scatter(world, id, 0, 0, 2, BY_LOT);
    }
    const COLOURS: [u16; 7] = [0x35b0, 0x80, 0x1ca0, 0x2903, 0x3def, 0x3d44, 0xc40];
    /// Where the ground is bright only the first of the colours is seen.
    const BRIGHT: std::ops::RangeInclusive<i32> = 2..=4;
    let is_large = number >= 0x2e;
    let which = number - if is_large { 0x2e } else { 0x27 };
    if which != 6 && (!BRIGHT.contains(&world.battle.landscape) || which == 0) {
        let speed = if is_large { 2 } else { 1 };
        scatter(world, id, speed, speed, 10, COLOURS[which as usize]);
        let cloud = cloud_mut(world, id);
        (cloud.points_age_by, cloud.point_size) = (20, 2);
    }
}

/// Every spark has a yellow of its own.
const BY_LOT: u16 = 0x4000;

/// All sparks fly off to all sides.
fn scatter(world: &mut World, id: ThingId, up: i32, out: i32, sinks: i32, colour: u16) {
    cloud_mut(world, id).point_size = 4;
    let Cloud { place, point_count, .. } = world.clouds.of[&id];
    for i in 0..i32::from(point_count) {
        let way = fling(world, out, up);
        let colour = if colour == BY_LOT {
            lot(world, 5);
            ((lot(world, 15) + 480) * 32) as u16
        } else {
            colour
        };
        put_point(world, id, i, Point { place, way, colour, sinks: sinks as i8 });
    }
}

fn fling(world: &mut World, out: i32, up: i32) -> [i16; 3] {
    let heading = lot(world, 0x648);
    let rise = lot(world, 0xc9);
    let speed = lot(world, 0x80) + 0x80;
    let ([cos, sin], [high, wide]) = (small_wave(heading), small_wave(rise));
    let flat = |part: i32| ((part * wide >> 11) * (out & 0xffff) * speed / 128) as i16;
    [flat(cos), ((high >> 3) * (up & 0xffff) * speed / 128) as i16, flat(sin)]
}

/// One step of an effect.
pub fn step(world: &mut World, id: ThingId) {
    let Kind::Effect(effect) = &mut world.thing_mut(id).kind else { panic!("not an effect") };
    if effects::REACHING.contains(&effect.number) && effect.age == 0 {
        effect.age = 1;
        effects::reach_out(world, id);
    }
    let Some(&cloud) = world.clouds.of.get(&id) else { return };
    if world.clouds.row.first() == Some(&id) {
        world.clouds.steps += 1;
    }
    if cloud.pieces.is_none() || cloud.count == 0 || cloud.state == State::Over {
        world.thing_mut(id).gone = true;
        return;
    }
    cloud_mut(world, id).steps += 1;
    if let Some(on) = cloud.on {
        if world.exists(on) && matches!(world.thing(on).kind, Kind::Ammunition(_)) {
            let place = spot_on(world, on, cloud.offset, cloud.turns_along);
            let cloud = cloud_mut(world, id);
            (cloud.before, cloud.place) = (cloud.place, place);
        } else {
            let cloud = cloud_mut(world, id);
            cloud.on = None;
            if cloud.state == State::Lives {
                cloud.state = State::Alone;
            }
        }
    }
    move_points(world, id);
    let circle = &mut cloud_mut(world, id).circle;
    if circle.is_on {
        circle.age = circle.age.wrapping_add(circle.ages_by);
        circle.is_on = circle.age < GONE as i16;
        circle.width = circle.width.wrapping_add(circle.narrows);
        circle.radius = circle.radius.wrapping_add(circle.grows);
        circle.grows = circle.grows.wrapping_add(circle.slows);
    }
    if cloud_mut(world, id).state != State::Alone {
        go_on(world, id);
        play(world, id);
    }
    // If a part of the explosion got the explosion's own place, it is that one whose pieces move now.
    if let Some(id) = at_place(world, cloud.at) {
        move_pieces(world, id);
    }
}

fn move_points(world: &mut World, id: ThingId) {
    let Cloud { points, point_count, points_age, .. } = world.clouds.of[&id];
    if points.is_none() || point_count == 0 || points_age >= GONE {
        return;
    }
    for i in 0..i32::from(point_count) {
        let Some(mut spark) = point(world, id, i) else { break };
        spark.way[1] = spark.way[1].wrapping_sub(spark.sinks.into());
        for (place, way) in spark.place.iter_mut().zip(spark.way) {
            *place = place.wrapping_add(way);
        }
        put_point(world, id, i, spark);
    }
    let cloud = cloud_mut(world, id);
    cloud.points_age = cloud.points_age.wrapping_add_signed(cloud.points_age_by);
}

fn move_pieces(world: &mut World, id: ThingId) {
    /// So far down nobody sees them.
    const DEEP: i16 = -5000;
    let mut i = 0;
    while let Some(cloud) = world.clouds.of.get(&id).filter(|cloud| i < cloud.most) {
        if cloud.pieces.is_none() {
            return world.stops_here(Fault::EffectLost);
        }
        let Some(mut now) = piece(world, id, i).filter(|piece| piece.age < GONE) else {
            i += 1;
            continue;
        };
        if now.marks & Piece::TREMBLES != 0 {
            let far = i32::from(now.trembles);
            for place in &mut now.place {
                *place = place.wrapping_add((world.random.below(0x400) * far >> 9) as i16).wrapping_sub(far as i16);
            }
        }
        if now.marks & Piece::SINKS != 0 {
            now.way[1] = now.way[1].wrapping_sub(now.sinks.into());
        }
        for (place, way) in now.place.iter_mut().zip(now.way) {
            *place = place.wrapping_add(way);
        }
        if now.place[1] < DEEP {
            now.age = GONE;
        }
        now.turn = now.turn.wrapping_add_signed(now.turns_by);
        now.age = now.age.wrapping_add_signed(now.ages_by);
        change(world, id, i, |piece| *piece = now);
        if now.age >= GONE {
            remove(world, id, i);
            if world.clouds.of[&id].count == 0 {
                world.thing_mut(id).gone = true;
                return;
            }
        }
        i += 1;
    }
}

/// What some of them do in every step.
fn go_on(world: &mut World, id: ThingId) {
    let cloud = world.clouds.of[&id];
    let Cloud { number, most, count, steps, place, before, on, .. } = cloud;
    let way = cloud.way.map(i32::from);
    let none = [0; 3];
    match number {
        2 => {
            let Some(first) = piece(world, id, 0).filter(|first| first.age < 90) else { return };
            let cloud = cloud_mut(world, id);
            (cloud.before, cloud.place) = (place, first.place);
            world.clouds.smoke = cloud.colour;
            add(world, id, 1, 0x1e, half_way(place, first.place), none);
            add(world, id, 1, 0x1e, first.place, none);
        }
        // It hops: from the ground it goes up again, in another colour.
        4 if piece(world, id, 0).is_some_and(|first| first.place[1] < place[1]) => {
            let up = lot(world, 40) + 15;
            let colour = dark(world);
            for i in 0..i32::from(count) {
                change(world, id, i, |piece| (piece.way[1], piece.colour) = (up as i16, colour));
            }
        }
        7 | 8 | 0xb | 0xc if steps < 6 => jet(world, id, number, 6),
        0x10..=0x12 | 0x24..=0x26 => {
            if steps < 5 {
                add(world, id, 1, 0x12, place, way.map(|v| v * 20 / 256));
            }
            let colour = match number {
                0x11 => 0x3c03,
                0x12 => 0x3c00,
                0x24 => 0x1e0,
                0x25 => 0xaf,
                _ => return,
            };
            for i in 0..most {
                change(world, id, i, |piece| {
                    piece.colour = colour;
                    if number == 0x11 {
                        piece.ages_by = 5;
                    }
                });
            }
        }
        0x13 => {
            if lot(world, 3) == 0 {
                add(world, id, 2, 0x13, place, none);
            }
        }
        0x14 | 0x17 => {
            let sort = if number == 0x14 { 0x14 } else { 0x15 };
            add(world, id, 1, sort, half_way(place, before), none);
            add(world, id, 1, sort, place, none);
        }
        0x15 => trail(world, id, 6, 0x16),
        0x16 => trail(world, id, 3, 0x19),
        0x22 => trail(world, id, 4, 0x18),
        0x1b => {
            if i32::from(count) < most {
                for i in 0..5 {
                    add(world, id, 1, 0x1a, plus(place, way.map(|v| v * i / 5)), none);
                }
            }
            if world.random.draw() % 3 == 0 {
                let which = world.random.draw() % i32::from(world.clouds.of[&id].count);
                let speed = on.map_or(Vector::ZERO, |on| world.thing(on).body.speed);
                let from = piece(world, id, which).expect("a flame").place;
                add(world, id, 2, 0x1b, from, [speed.x, speed.y, speed.z].map(|v| whole(v / 512.0) as i32));
            }
        }
        0x1c if count < 2 => {
            let way = if way == none { [0, 1, 0] } else { way };
            let length = f64::from(way.iter().map(|v| v * v).sum::<i32>()).sqrt() as i32;
            add(world, id, 1, 0x1d, place, way.map(|v| v * 20 / length));
        }
        0x1d if cloud.state == State::Lives => {
            let points = i32::from(cloud.point_count);
            let which = if points <= steps { steps - points } else { steps };
            cloud_mut(world, id).steps = which;
            let way = fling(world, 1, 2).map(|v| v / 4);
            let spark = point(world, id, which).unwrap_or_default();
            put_point(world, id, which, Point { place, way, ..spark });
            let cloud = cloud_mut(world, id);
            (cloud.point_size, cloud.points_age) = (4, 90);
            change(world, id, 0, |piece| piece.age = 90);
        }
        0x21 => {
            // Backwards out of the rocket.
            let speed = on.map_or(Vector::ZERO, |on| world.thing(on).body.speed);
            let [x, y, z] = [speed.x, speed.y, speed.z].map(|v| (f64::from(v) / 256.0) as i32);
            let far = [0, 1, 2].map(|i| i32::from(place[i]) - i32::from(before[i]));
            let by = [(far[0] - x) / 6, (far[1] - y + 100) / 6, (far[2] - z) / 6];
            let mut at = before;
            for _ in 0..6 {
                at = plus(at, by);
                add(world, id, 1, 0x17, at, [x, y - 100, z]);
            }
        }
        0x23 => add(world, id, 2, 0x1c, place, none),
        0x35 => {
            if steps < 61 && cloud.is_gain && steps % 6 == 0 {
                let at = piece(world, id, 0).expect("a number").place;
                let x = world.random.draw() % 100 - 50;
                let z = world.random.draw() % 100 - 50;
                add(world, id, 1, 5, plus(at, [x, 100, z]), [0, 5, 0]);
            }
        }
        0x3a..=0x3c => {
            if number != 0x3c || steps < 150 {
                let is_even = world.random.draw() & 1 == 0;
                if is_even || count < 3 {
                    let (sort, up) = match number {
                        0x3a => (0x2c, 70),
                        0x3b => (0x2d, 40),
                        _ => (0x2e, 40),
                    };
                    add(world, id, 1, sort, place, [0, up, 0]);
                }
            }
            if number != 0x3c {
                cloud_mut(world, id).steps = 0;
            }
            // The wind takes it along.
            let part = if number == 0x3a { 30 } else { 40 };
            for i in 0..most {
                change(world, id, i, |piece| {
                    let slower = |v: i16| i32::from(v) * 15 / 16;
                    piece.way = [slower(piece.way[0]) + way[0] / part, slower(piece.way[1]), slower(piece.way[2]) + way[2] / part].map(|v| v as i16);
                });
            }
        }
        0x3d => {
            let ground = world.ground.height(place[0], place[2]) as i16;
            for i in 0..most {
                change(world, id, i, |piece| {
                    if piece.place[1] < ground {
                        (piece.place[1], piece.way[1], piece.ages_by) = (ground, 0, 8);
                    }
                });
            }
        }
        0x5d..=0x5f if steps < 20 => add(world, id, 1, number - 0x3e, place, none),
        _ => {}
    }
}

/// Pictures on the way since the last step.
fn trail(world: &mut World, id: ThingId, count: i32, sort: i32) {
    let Cloud { place, before, .. } = world.clouds.of[&id];
    let by = [0, 1, 2].map(|i| (i32::from(place[i]) - i32::from(before[i])) / count);
    let mut at = before;
    for _ in 0..count {
        at = plus(at, by);
        add(world, id, 1, sort, at, [0; 3]);
    }
}

/// The parts of an explosion that begin now.
fn play(world: &mut World, id: ThingId) {
    let Cloud { recipe: Some(recipe), steps, .. } = world.clouds.of[&id] else { return };
    let mut before = Vec::new();
    for &(when, part) in RECIPES[recipe] {
        let kind = std::mem::discriminant(&part);
        // Which of its kind this one is. The eighth explosion has only the second sparks.
        let which = before.iter().filter(|&&other| other == kind).count() + usize::from(recipe == 8 && matches!(part, Sparks { .. }));
        before.push(kind);
        if steps - 1 == when && world.clouds.of.contains_key(&id) {
            begin_part(world, id, part, which);
        }
    }
    if steps == 100 {
        change(world, id, 0, |piece| piece.ages_by = 100);
    }
}

/// What a part is made of whose explosion has just gone, because every place was taken and the new effect got its own. The original
/// goes on reading, but the numbers now come from in front of the table, where there is something else: a fault that is kept, for
/// the row of random numbers hangs on it. `which`: the first, second or third of its kind.
fn without_recipe(world: &World, part: Part, which: usize) -> Part {
    const SPARKS: [Part; 2] = [
        Sparks { count: 1140, colour: [115, 92, 115], up: 117, out: 110, sinks: 114, size: 105 },
        Sparks { count: 460, colour: [109, 97, 100], up: 0, out: 0, sinks: 0, size: 99 },
    ];
    const TRAILS: Part = Trails { count: 100, up: 1010, out: 1150, sinks: 101, colour: [114, 116, 46], size: 109, size_by_lot: 97, fades: true };
    const RINGS: [Part; 3] = [
        Ring { radius: 228, grows: 575, slows: 92, width: 230, narrows: 117, ages_by: 110, colour: [110, 121, 46], height: 10_900, is_flat: true },
        Ring { radius: 198, grows: 520, slows: 97, width: 228, narrows: 115, ages_by: 92, colour: [111, 109, 105], height: 11_000, is_flat: true },
        Ring { radius: 92, grows: 545, slows: 97, width: 200, narrows: 0, ages_by: 0, colour: [0, 99, 104], height: 9700, is_flat: true },
    ];
    const SMOKE: [Part; 2] = [
        Smoke { count: 0, up: 0, out: 990, trembles: 520, sinks: 194, ages_by: 114, size: 115, grows: 92, density: 110 },
        Smoke { count: 104, up: 1160, out: 490, trembles: 230, sinks: 218, ages_by: 97, size: 100, grows: 0, density: 0 },
    ];
    // Two counters stand there, too: of the places that can still be given away, and of the steps.
    let open = world.clouds.open as i32;
    let is_counted = world.clouds.steps & 0xff != 0;
    let puffs = [
        Puffs { count: 0, up: 0, out: 0, trembles: 0, sinks: 128, ages_by: 17, colour: [82, 0, open], size: 0, grows: 0, density: 0, fades: is_counted },
        Puffs { count: 0, up: 1000, out: 0, trembles: 0, sinks: 0, ages_by: 100, colour: [0; 3], size: 0, grows: 0, density: 0, fades: false },
    ];
    match part {
        Sparks { .. } => SPARKS[which],
        Trails { .. } => TRAILS,
        Ring { .. } => RINGS[which],
        Smoke { .. } => SMOKE[which],
        Puffs { .. } => puffs[which],
    }
}

fn begin_part(world: &mut World, id: ThingId, part: Part, which: usize) {
    /// An effect that only carries what is put into it.
    const EMPTY: i32 = 0x1a;
    const RING: i32 = 0x18;
    let place = world.clouds.of[&id].place;
    let carrier = |world: &mut World, most| make_with(world, Plan { number: EMPTY, place, ..HARMLESS }, most);
    let has_pieces = |world: &World, id: &ThingId| world.clouds.of.get(id).is_some_and(|cloud| cloud.pieces.is_some());
    match part {
        Trails { count, .. } => {
            for i in 0..count {
                let Some(new) = picture(world, 2, place).filter(|new| has_pieces(world, new)) else { return };
                let part = if world.clouds.of.contains_key(&id) { part } else { without_recipe(world, part, which) };
                begin_trail(world, new, part, i * 0x648 / count);
            }
        }
        _ => {
            let new = match part {
                Ring { height, .. } => picture(world, RING, plus(place, [0, height, 0])),
                Smoke { count, .. } | Puffs { count, .. } => carrier(world, count),
                Sparks { .. } | Trails { .. } => carrier(world, 1),
            };
            let Some(new) = new.filter(|new| has_pieces(world, new)) else { return };
            let part = if world.clouds.of.contains_key(&id) { part } else { without_recipe(world, part, which) };
            fill(world, new, part);
        }
    }
}

/// Three pieces that fly in one direction.
fn begin_trail(world: &mut World, new: ThingId, part: Part, heading: i32) {
    let Trails { up, out, sinks, colour, size, size_by_lot, fades, .. } = part else { return };
    let place = world.clouds.of[&new].place;
    let cloud = cloud_mut(world, new);
    (cloud.colour, cloud.fades) = (rgb(colour), fades);
    (0..3).for_each(|i| remove(world, new, i));
    let [cos, sin] = small_wave(heading);
    let y = (lot(world, 64) + 64) * up / 128;
    for i in 0..3 {
        add(world, new, 1, 2, place, [out * cos / 256, y, out * sin / 256]);
        let size = lot(world, size_by_lot) + size;
        change(world, new, i, |piece| piece.look(Look { picture: 0, size, grows: 0, ages_by: 2, trembles: 10, sinks, colour: PLAIN, density: 0x10 }));
    }
}

/// Puts into a new effect what this part of an explosion consists of.
fn fill(world: &mut World, new: ThingId, part: Part) {
    match part {
        Trails { .. } => {}
        Sparks { count, colour, up, out, sinks, size } => {
            (cloud_mut(world, new).point_count, cloud_mut(world, new).points_age) = (count as i16, 0);
            let points = room_for(world, count as u32 * Point::BYTES);
            let cloud = cloud_mut(world, new);
            cloud.points = points;
            if points.is_none() || cloud.point_count == 0 {
                cloud.points_age = GONE;
                world.thing_mut(new).gone = true;
                return;
            }
            scatter(world, new, up, out, sinks, rgb(colour));
            let cloud = cloud_mut(world, new);
            (cloud.points_age_by, cloud.point_size) = (5, size as u8);
            change(world, new, 0, |piece| piece.ages_by = 5);
        }
        Ring { radius, grows, slows, width, narrows, ages_by, colour, is_flat, .. } => {
            let cloud = cloud_mut(world, new);
            cloud.circle = Circle {
                radius: radius as i16, grows: grows as i16, slows: slows as i16, width: width as i16, narrows: narrows as i16, ages_by: ages_by as i16,
                colour: rgb(colour), ..cloud.circle
            };
            cloud.is_flat = is_flat;
            change(world, new, 0, |piece| piece.ages_by = ages_by.max(1) as i16);
        }
        Smoke { up, out, trembles, sinks, ages_by, size, grows, density, .. } => {
            billow(world, new, up, out, |_| Look { picture: 0, size, grows, ages_by, trembles, sinks, colour: PLAIN, density });
        }
        Puffs { up, out, trembles, sinks, ages_by, colour, size, grows, density, fades, .. } => {
            billow(world, new, up, out, |_| Look { picture: 1, size, grows, ages_by, trembles, sinks, colour: rgb(colour), density });
            cloud_mut(world, new).fades = fades;
        }
    }
}

/// Fills it with pictures that go up and out to all sides.
fn billow(world: &mut World, id: ThingId, up: i32, out: i32, look: impl Fn(i32) -> Look) {
    remove(world, id, 0);
    let Cloud { most, place, .. } = world.clouds.of[&id];
    for i in 0..most {
        let angle = i * 0x648 / most;
        // One side is moved by lot, the other one is not.
        let [cos, _] = small_wave(lot(world, 30) + angle);
        let [_, sin] = small_wave(angle);
        let y = lot(world, 100) * up * 3 / 100;
        add(world, id, 1, 3, place, [cos * out * 3 / 256, y, sin * out * 3 / 256]);
        change(world, id, i, |piece| piece.look(look(i)));
        let turns_by = lot(world, 10) - 5;
        change(world, id, i, |piece| piece.turns_by = turns_by as i8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_stops_when_far_too_much_explodes() {
        assert_eq!(explode_far_too_much(true), None);
        assert_eq!(explode_far_too_much(false), Some(Fault::EffectLost));
    }

    /// Far more than there are places, on things and alone, with many that have to stay.
    fn explode_far_too_much(is_repaired: bool) -> Option<Fault> {
        let mut world = World::new(crate::ground::Ground { heights: vec![0; 64 * 64], tiles: vec![Default::default(); 64 * 64] });
        let anchor = world.add(Thing::new(1, Kind::Passive, Body::stiff(0.0, Shape::Ball { radius: 0.0 })));
        world.faults.repairs.nothing_stops = is_repaired;
        for seed in 0..20 {
            world.random = crate::random::Random(seed);
            for _ in 0..150 {
                for _ in 0..world.random.below(9) {
                    let place = [0; 3].map(|_: i32| (world.random.below(4000) - 1000) as i16);
                    let number = 1 + world.random.below(0x62);
                    if !matches!(number, 0x19 | 0x1a | 0x35) {
                        burst(&mut world, number, place, 1000, 1, 2);
                    }
                    let side = world.random.below(4);
                    super::number(&mut world, place, side, 5, true);
                    let trail = [0x14, 0x15, 0x21, 0x23, 0x1d, 0x1b][world.random.below(6) as usize];
                    puff(&mut world, trail, Some(anchor), [0; 3], 0, 0, true);
                }
                for id in world.clouds.row.clone() {
                    let Some(at) = place_of(&world, id) else { continue };
                    step(&mut world, id);
                    let id = at_place(&world, at).unwrap_or(id);
                    if world.exists(id) && world.thing(id).gone {
                        crate::round::end(&mut world, id);
                    }
                }
                assert!(world.clouds.row.len() <= PLACES);
            }
        }
        world.faults.stopped_by
    }
}
