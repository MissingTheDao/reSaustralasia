//! Pigs and crates on a map made by chance. It has no posts: every pig stands on a dry and flat tile that is drawn for it.

use crate::computer_plan::is_free;
use crate::ground::Ground;
use crate::makers;
use crate::math::Vector;
use crate::pickup::{self, Plan, Sort, NEVER};
use crate::pig::pig_mut;
use crate::random::Random;
use crate::room::standing_height;
use crate::setup::{join, Class, Recruit, Rules, Start};
use crate::thing::{enter_cell, leave_cell, Kind};
use crate::use_weapon::turn;
use crate::world::{ThingId, World};

use super::land::tile_corners;

/// What is settled about it before the battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landing {
    /// The battle goes on with this row. The original takes it from the clock: the word of a map does not say where its pigs stand.
    pub seed: u32,
    pub is_mirrored: bool,
    pub crates: usize,
}

const TILES: usize = 64;
const EDGE: usize = 10;
const LONGEST_SEARCH: usize = 1000;

type Tile = [usize; 2];

/// The middle of a tile.
fn middle(tile: Tile) -> [i16; 2] {
    tile.map(|v| (v as i32 * 0x200 - 0x3f00) as i16)
}

struct Taken(Vec<bool>);

impl Taken {
    fn is(&self, [x, z]: Tile) -> bool {
        self.0[x * TILES + z]
    }

    fn take(&mut self, [x, z]: Tile) {
        self.0[x * TILES + z] = true;
    }

    /// Water, mines, what lies beside them, steep ground, the edge of the map, and where a thing stands already.
    fn on(world: &World) -> Taken {
        const LOOKED_AT: std::ops::Range<usize> = 4..59;
        const STEEPEST: i32 = 700;
        let mut taken = Taken(vec![false; TILES * TILES]);
        for x in LOOKED_AT {
            for z in LOOKED_AT {
                if !is_free(&world.ground, [x as i32, z as i32]) {
                    (x - 1..=x + 1).for_each(|x| (z - 1..=z + 1).for_each(|z| taken.take([x, z])));
                }
                if slope(&world.ground, [x, z]) > STEEPEST {
                    taken.take([x, z]);
                }
            }
        }
        for (i, taken) in taken.0.iter_mut().enumerate() {
            *taken |= ![i / TILES, i % TILES].iter().all(|v| (EDGE..TILES - EDGE).contains(v));
        }
        for &id in &world.order {
            let thing = world.thing(id);
            let [x, _, z] = thing.place();
            let [x, z] = [x, z].map(|v| (i32::from(v) + 0x4000) >> 9);
            // Large things stand where four tiles meet.
            let tiles: &[[i32; 2]] = match thing.kind {
                Kind::Vehicle(_) | Kind::Building(_) | Kind::Scenery(_) => &[[0, 0], [-1, 0], [0, -1], [-1, -1]],
                Kind::Pickup(_) => &[[0, 0]],
                _ => &[],
            };
            for [dx, dz] in tiles {
                if let [Ok(x), Ok(z)] = [x + dx, z + dz].map(usize::try_from) {
                    if x < TILES && z < TILES {
                        taken.take([x, z]);
                    }
                }
            }
        }
        taken
    }

    fn draw(random: &mut Random) -> Tile {
        [0; 2].map(|_| random.below((TILES - 2 * EDGE) as i32) as usize + EDGE)
    }

    /// A free tile by lot, or if there is hardly any the next one.
    fn find(&self, random: &mut Random) -> Tile {
        let mut tile = [0; 2];
        for _ in 0..=LONGEST_SEARCH {
            tile = Taken::draw(random);
            if !self.is(tile) {
                return tile;
            }
        }
        for _ in 1..TILES * TILES {
            tile[0] += 1;
            if tile[0] == TILES {
                tile = [0, (tile[1] + 1) % TILES];
            }
            if !self.is(tile) {
                break;
            }
        }
        tile
    }
}

/// From the lowest to the highest corner of a tile.
fn slope(ground: &Ground, tile: Tile) -> i32 {
    let mut corners = tile_corners(tile).map(|corner| {
        let [x, z] = corner.map(|v| ((v as i32 - 32) * 0x200) as i16);
        ground.height(x, z)
    });
    corners.sort_unstable();
    corners[3] - corners[0]
}

/// Every side gets its pigs, then the crates come.
pub fn land_squads(world: &mut World, rules: &Rules, landing: &Landing) {
    for side in 0..rules.sides.len() {
        for _ in 0..rules.squad {
            join(world, rules, Recruit {
                side,
                class: Class::OfSquad,
                place: [0; 3],
                angle: 0,
                from_the_air: true,
                energy: None,
                sheltered: false,
                waits_in_air: false,
            });
        }
    }
    // Without pigs no crates come either.
    if rules.squad > 0 {
        settle(world, landing);
    }
}

/// Finds a tile for every pig that is there, and for the crates.
pub fn settle(world: &mut World, landing: &Landing) {
    world.random = Random(landing.seed);
    let mut taken = Taken::on(world);
    place_pigs(world, &mut taken, landing.is_mirrored);
    strew_crates(world, &taken, landing.crates);
}

/// On a mirrored map only the first side draws its tiles. The others stand opposite. Sides are known by their nation.
fn place_pigs(world: &mut World, taken: &mut Taken, is_mirrored: bool) {
    let pigs = world.pigs.clone();
    let mut nation = pigs.first().map(|&id| pig_mut(world, id).side);
    let (mut before, mut like) = (0, None);
    for &id in &pigs {
        let its = Some(pig_mut(world, id).side);
        if is_mirrored && its != nation {
            like = Some(0);
            before += 1;
        }
        nation = its;
        let tile = match like.and_then(|like: usize| pigs.get(like)) {
            Some(&other) => opposite(world, other, before),
            None => taken.find(&mut world.random),
        };
        put_down(world, id, tile);
        taken.take(tile);
        like = like.map(|like| like + 1);
    }
}

/// The tile opposite a pig of the first side, for a side with so many `before` it.
fn opposite(world: &World, id: ThingId, before: usize) -> Tile {
    const TURNED: [[bool; 2]; 3] = [[true, false], [false, true], [true, true]];
    // Two sides stand only along: the land is turned half round for them, and so this does not fit. A fault of the original.
    let turned = if world.battle.sides == 2 { TURNED[1] } else { TURNED[(before - 1).min(2)] };
    let [x, _, z] = world.thing(id).place();
    let tile = [x, z].map(|v| (i32::from(v) - 0x100) / 0x200 + 0x20);
    std::array::from_fn(|i| if turned[i] { TILES as i32 - 1 - tile[i] } else { tile[i] }).map(|v: i32| v as usize)
}

/// In a slaughter others can come down there later.
fn put_down(world: &mut World, id: ThingId, tile: Tile) {
    let [x, z] = middle(tile);
    let place = [x, standing_height(world, id, x, z), z];
    world.thing_mut(id).body.place = Vector::of(place);
    let angle = world.random.below(0xfff);
    turn(world, id, angle);
    leave_cell(world, id);
    makers::look_at_tiles(world, id);
    world.thing_mut(id).last_seen = [x, z];
    enter_cell(world, id);
    if let Some(side) = pig_mut(world, id).owner {
        world.starts.push(Start { side, place, angle, is_taken: false });
    }
}

/// Weapon, how many, and how many chances of thirty.
const CONTENTS: [[i32; 3]; 19] = [
    [50, 2, 3], [16, 1, 2], [31, 3, 1], [28, 5, 1], [11, 4, 2], [26, 1, 2], [25, 1, 2], [24, 1, 2], [32, 1, 2], [34, 1, 2], [15, 2, 2], [18, 2, 2],
    [54, 3, 1], [21, 2, 1], [13, 2, 1], [10, 2, 1], [38, 1, 1], [59, 1, 1], [58, 1, 1],
];

/// The first one comes a little too often and the last one never: a fault of the original.
fn contents(random: &mut Random) -> [i32; 2] {
    let mut left = random.below(30);
    let chosen = CONTENTS.into_iter().find(|[.., chances]| {
        left -= chances;
        left <= 0
    });
    let [weapon, count, _] = chosen.unwrap_or_default();
    [weapon, count]
}

/// Crates may stand on each other.
fn strew_crates(world: &mut World, taken: &Taken, amount: usize) {
    const EACH: usize = 5;
    const CRATE: i32 = 0x14;
    const ABOVE: i16 = 0x40;
    let Some(sort) = Sort::of_number(CRATE) else { return };
    // The tiles that were drawn in vain are counted for all crates together.
    let mut in_vain = 0;
    for _ in 0..amount * EACH {
        let mut tile = Taken::draw(&mut world.random);
        while taken.is(tile) && in_vain < LONGEST_SEARCH {
            in_vain += 1;
            tile = Taken::draw(&mut world.random);
        }
        if in_vain >= LONGEST_SEARCH {
            continue;
        }
        let [x, z] = middle(tile);
        let place = [x, (world.ground.height(x, z) as i16).wrapping_add(ABOVE), z];
        let [contents, count] = contents(&mut world.random);
        pickup::create(world, Plan { number: CRATE, sort, floats: false, contents, count, returns_in: NEVER, comes_in: 0, waits: false, place, angle: 0 });
    }
}
