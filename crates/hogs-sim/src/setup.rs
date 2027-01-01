//! Before the first step: ground, things and pigs of a map come into the world.

use hogs_formats::{ground as file, objects as record};

use crate::body::Shape;
use crate::ground::{Corner, Ground, Tile, Wall, SIDE};
use crate::arrivals;
use crate::chance::landing::{self, Landing};
use crate::makers::{self, Newcomer, Person};
use crate::math::{whole, Matrix, Vector};
use crate::mission::{Order, HEALTH};
use crate::pickup::{self, Plan, Sort, ANY, NEVER};
use crate::pig::{Guard, Pig};
use crate::random::Random;
use crate::scenery;
use crate::thing::{enter_cell, leave_cell, Kind, Thing};
use crate::waves::Waves;
use crate::world::{ThingId, World};

/// The players of a battle and what they bring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    /// Everybody with pigs: first those who bring a squad, then the computer with the pigs of the map, where it has any.
    pub sides: Vec<Side>,
    /// How many of them bring a squad. One alone plays against the pigs of the map.
    pub squads_in_play: usize,
    /// Pigs each side has when more than one person plays.
    pub squad: usize,
    /// The game shows itself, nobody plays.
    pub demo: bool,
    /// Pigs and crates come to places drawn by lot, the map has none for them.
    pub own_places: Option<Landing>,
    /// Trees and rocks stay as the map has them.
    pub plain_scenery: bool,
    /// The squad of every side.
    pub squads: Vec<Squad>,
}

/// The pigs a player brings, in the order in which they come.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Squad {
    /// The nation all of them fight for. Those that a map gives to the computer have one of their own each.
    pub nation: i32,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Member {
    pub rank: i32,
    pub nation: i32,
    pub person: Person,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    pub by_computer: bool,
}

/// A pig that joins a side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recruit {
    pub side: usize,
    pub class: Class,
    pub place: [i16; 3],
    pub angle: i32,
    pub from_the_air: bool,
    /// `None`: the usual one.
    pub energy: Option<i16>,
    /// Begins the battle inside the nearest building.
    pub sheltered: bool,
    pub waits_in_air: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// By the map's number for rank and calling.
    OfMap(u16),
    /// The next one of the side's own squad.
    OfSquad,
}

/// Numbers in the list of all things.
mod number {
    use std::ops::RangeInclusive;
    pub const BUILDINGS: RangeInclusive<i32> = 1..=6;
    pub const PICKUPS: RangeInclusive<i32> = 0x14..=0x19;
    pub const MEDAL: i32 = 0x17;
    pub const SCENERY: RangeInclusive<i32> = 0x1c..=0x17b;
    /// Two pieces that only exist as part of something else.
    pub const PARTS: RangeInclusive<i32> = 0x4b..=0x4c;
    pub const FISH: RangeInclusive<i32> = 0x17e..=0x181;
    pub const VEHICLES: RangeInclusive<i32> = 0x1bd..=0x1c3;
    pub const PIGS: RangeInclusive<i32> = 0x1c6..=0x1cf;
}

/// The weapons' own numbers for those the maps use.
const WEAPONS: [i32; 72] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 28, 29, 31, 32, 33, 34, 35, 36,
    37, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 68, 69, 70, 71, 72, 50, 51, 52, 53, 54, 56, 57, 58, 59, 60, 61, 62, 63, 64,
    65, 66, 38, 55, 13, 27, 30,
];

fn weapon(of_map: u8) -> i32 {
    WEAPONS[usize::from(of_map)]
}

pub fn ground(file: &file::Ground) -> Ground {
    let mut heights = vec![0; SIDE * SIDE];
    let mut tiles = vec![Tile::default(); SIDE * SIDE];
    for (i, block) in file.blocks.iter().enumerate() {
        for row in 0..file::BLOCK_TILES {
            for column in 0..file::BLOCK_TILES {
                let at = (i / 16 * 4 + row) * SIDE + i % 16 * 4 + column;
                heights[at] = block.corners[row * file::BLOCK_CORNERS + column].height / 2;
                tiles[at] = tile(&block.tiles[row * file::BLOCK_TILES + column]);
            }
        }
    }
    Ground { heights, tiles }
}

fn tile(tile: &file::Tile) -> Tile {
    use Corner::*;
    let is = |mark: u8| tile.marks & mark != 0;
    let wall = match tile.upper & 0xf {
        0 => Wall::All,
        1 => Wall::LowZ,
        2 => Wall::LowX,
        3 => Wall::HighZ,
        4 => Wall::HighX,
        5 => Wall::Corner(HighXLowZ),
        6 => Wall::Corner(LowXLowZ),
        7 => Wall::Corner(LowXHighZ),
        8 => Wall::Corner(HighXHighZ),
        other => panic!("unknown part of a wall: {other}"),
    };
    Tile { kind: tile.kind, water: is(0x20), mine: is(0x40).then_some(tile.upper & 0x80 != 0), wall: is(0x80).then_some(wall), picture: u16::from(tile.texture) << 8 | u16::from(tile.turn) }
}

/// Where pigs of a side may come down later in the battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Start {
    /// Place of the player in the row.
    pub side: usize,
    pub place: [i16; 3],
    pub angle: i32,
    pub is_taken: bool,
}

/// A place of the map where a pig of the first side can start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Post {
    place: [i16; 3],
    angle: i32,
    /// The calling it is meant for or the number of the side; `None` when it is taken.
    wanted: Option<i32>,
    sheltered: bool,
    from_the_air: bool,
}

/// Puts everything the map lists into the world. `number_of` gives a name's place in the list of all things.
pub fn place_things(world: &mut World, objects: &[record::Object], rules: &Rules, number_of: impl Fn(&str) -> i32) {
    let mut posts = Vec::new();
    let mut fish = 0;
    let players_bit = rules.squads_in_play.min(4) - 1;
    for object in objects {
        /// Bit of a thing that is there at all.
        const THERE: u8 = 0x20;
        if object.players & THERE == 0 || object.players >> players_bit & 1 == 0 {
            continue;
        }
        let number = number_of(&object.name);
        let [x, y, z] = object.place;
        let angle = i32::from(object.angle);
        let made = match number {
            n if number::PIGS.contains(&n) => place_pig(world, object, rules, &mut posts),
            n if number::PICKUPS.contains(&n) => Some(place_pickup(world, object, n)),
            n if number::PARTS.contains(&n) => None,
            n if number::SCENERY.contains(&n) => {
                let (n, lift) = dressed(&mut world.random, n, rules.plain_scenery || world.battle.simple_weapons);
                Some(scenery::create(world, n, [x, y.wrapping_add(lift), z], angle))
            }
            n if number::BUILDINGS.contains(&n) => Some(makers::building(world, n, object.place, angle)),
            n if number::VEHICLES.contains(&n) => Some(makers::vehicle(world, n, object.place, angle, None)),
            n if number::FISH.contains(&n) => {
                // Only the first two of the common sort are things, the next thirty swim along with them.
                let is_common = n == *number::FISH.start();
                fish += i32::from(is_common);
                match fish {
                    3..=0x20 if is_common => makers::more_fish(world, object.place),
                    _ => {}
                }
                (!is_common || fish <= 2).then(|| makers::fish(world, n, object.place, angle))
            }
            _ => None,
        };
        if let Some(id) = made {
            finish(world, id, object);
        }
    }
    if let Some(landing) = &rules.own_places {
        landing::land_squads(world, rules, landing);
    } else if rules.squads_in_play == 1 {
        take_posts(world, &mut posts);
    } else {
        draw_posts(world, rules, &mut posts);
    }
    arrivals::disguise_pigs(world);
    arrivals::shelter_pigs(world);
}

/// What the record says about every thing alike.
fn finish(world: &mut World, id: ThingId, object: &record::Object) {
    let record::Order { code, group, argument, count, target: [x, _, z] } = object.order;
    let training = world.battle.training;
    let thing = world.thing_mut(id);
    if let Kind::Pig(pig) = &mut thing.kind {
        thing.fixed = false;
        if object.pig_number != 0 {
            pig.number = object.pig_number;
        }
        /// The pig stays near its target.
        const GUARDS: u16 = 0x10;
        if !matches!(code, 1 | 7..=13) && object.flags & GUARDS != 0 {
            let tile = |v: i16| ((i32::from(v) + 0x4000) >> 9) as u8;
            pig.guards = Some(Guard { tile: [tile(x), tile(z)] });
            // An argument of a group is the turn from which it goes home.
            if group != 0 {
                pig.goes_home_from = argument.into();
            }
        }
    } else {
        thing.fixed = object.from_the_air;
        if object.energy != 0xff && !matches!(thing.kind, Kind::Pickup(_)) {
            thing.health = i32::from(object.energy as i16) << 7;
            if let Kind::Scenery(scenery) = &mut thing.kind {
                scenery.whole = thing.health;
            }
        }
        let [depth, height, width] = object.body.size.map(|size| i32::from(size as i16) << 6);
        shape(thing, object.body.shape, [width, height, depth]);
    }
    /// Crates and medals: what is in them, no order.
    const CONTENTS: u16 = 19;
    thing.order = match code {
        0 => None,
        CONTENTS => (training && group != 0).then(|| Order::new(21, group, 0, 0, [0, 0])),
        1 | 7 | 13 if argument != HEALTH => Some(Order::new(code, group, weapon(argument) as u8, count as u8, [x, z])),
        _ => Some(Order::new(code, group, argument, count as u8, [x, z])),
    };
    if matches!(code, 21 | 23) {
        hide(thing);
    }
}

/// Not there until something in the mission happens.
fn hide(thing: &mut Thing) {
    thing.active = false;
    thing.body.hollow = true;
}

/// The shape the map gives a thing: 0 a box, 1 a ramp for the pieces of bridges.
pub fn shape(thing: &mut Thing, sort: u16, sides @ [x, y, z]: [i32; 3]) {
    match sort {
        0 => thing.body.resize(sides),
        1 => {
            /// Number of the first scenery, and those that can be ramps.
            const FIRST: i32 = 0x1c;
            let sort = thing.number - FIRST;
            let Kind::Scenery(scenery) = &mut thing.kind else { panic!("a ramp that is no scenery: {}", thing.number) };
            if sort < 0x6e && sort != 9 {
                thing.body.shape = Shape::of_sides(Vector::new(x as f32, y as f32, z as f32));
                return;
            }
            scenery.ramp = true;
            /// The original's number of steps in a radian, here once more a different one.
            const STEPS: f64 = 651.941_481_732_599_6;
            let slope = whole((f64::from(y).angle_over(f64::from(x)) * STEPS) as f32) as i32;
            let length = whole(f64::from(x.wrapping_mul(x).wrapping_add(y.wrapping_mul(y))).sqrt() as f32) as i32;
            // And back with the full factor, not with the short one that is used while the battle runs.
            let slope = (f64::from(slope) * 0.001_533_980_787_841_797) as f32;
            thing.body.set_rotation(thing.body.rotation * Matrix::about_z(slope));
            thing.body.shape = Shape::of_sides(Vector::new(z as f32, 16.0, length as f32));
        }
        other => panic!("unknown shape {other}"),
    }
}

fn place_pickup(world: &mut World, object: &record::Object, number: i32) -> ThingId {
    const CONTENTS: u16 = 19;
    let record::Order { code, group, argument, count, .. } = object.order;
    let training = world.battle.training;
    let (contents, count) = match argument {
        _ if code != CONTENTS => (ANY, ANY),
        HEALTH => (i32::from(HEALTH), i32::from(count as u8)),
        _ if number == number::MEDAL => (0, i32::from(count as u8)),
        _ => (weapon(argument), i32::from(count as u8)),
    };
    let id = pickup::create(world, Plan {
        number,
        sort: Sort::of_number(number).expect("no pickup"),
        floats: false,
        contents,
        count,
        returns_in: if object.energy == 0 || training { NEVER } else { object.energy as i16 },
        comes_in: 0,
        waits: false,
        place: object.place,
        angle: i32::from(object.angle),
    });
    if training && group != 0 {
        hide(world.thing_mut(id));
    }
    id
}

/// A pig of the map belongs to the computer or marks a post for the players' pigs.
fn place_pig(world: &mut World, object: &record::Object, rules: &Rules, posts: &mut Vec<Post>) -> Option<ThingId> {
    /// One of the players' own pigs, not an enemy.
    const OWN: u16 = 1;
    let sheltered = object.flags & 0x20 != 0;
    let mut recruit = Recruit {
        side: 0,
        class: Class::OfMap(object.number_of_kind),
        place: object.place,
        angle: turned_to_game(object.angle),
        from_the_air: object.from_the_air,
        energy: (!matches!(object.energy, 0 | 0xff)).then_some(object.energy as i16),
        sheltered,
        waits_in_air: object.flags & 0x40 != 0,
    };
    if object.flags & OWN == 0 {
        recruit.side = rules.sides.iter().position(|side| side.by_computer)?;
        return Some(join(world, rules, recruit));
    }
    let mut post = Post { place: object.place, angle: i32::from(object.angle), wanted: None, sheltered, from_the_air: object.from_the_air };
    if rules.squads_in_play > 1 {
        post.wanted = Some(i32::from(object.side >> 1).min(3));
        posts.push(post);
        let side = i32::from(object.side >> 1).min(3) as usize;
        let side = if rules.squads_in_play == 2 { side % 2 } else { side };
        if side < rules.squads_in_play {
            world.starts.push(Start { side, place: object.place, angle: i32::from(object.angle), is_taken: false });
        }
        return None;
    }
    recruit.side = usize::from(rules.demo);
    recruit.class = Class::OfSquad;
    recruit.from_the_air = false;
    recruit.sheltered = false;
    let id = join(world, rules, recruit);
    if !rules.demo {
        post.place = world.thing(id).place();
        post.wanted = Some(i32::from(object.number_of_kind));
        posts.push(post);
    }
    Some(id)
}

/// The maps count angles the other way round and from another side.
fn turned_to_game(angle: i16) -> i32 {
    (-i32::from(angle) - 0x401) & 0xfff
}

pub(crate) fn join(world: &mut World, rules: &Rules, recruit: Recruit) -> ThingId {
    let already = world.pigs.iter().filter(|&&id| pig(world, id).owner == Some(recruit.side)).count();
    let squad = rules.squads.get(recruit.side);
    // A squad that is too small goes on with nameless pigs of the lowest rank.
    let member = squad.and_then(|squad| squad.members.get(already)).copied().unwrap_or_default();
    let (rank, nation) = match recruit.class {
        Class::OfMap(rank) => (i32::from(rank), member.nation),
        Class::OfSquad => (member.rank, squad.map_or(0, |squad| squad.nation)),
    };
    let Recruit { place, angle, energy, sheltered, waits_in_air, from_the_air, .. } = recruit;
    makers::enlist(world, recruit.side, rules.sides[recruit.side].by_computer, Newcomer {
        person: Some(member.person), rank, nation, place, angle, energy, sheltered, waits_in_air, from_the_air,
    })
}

/// Ranks in the order in which they are asked for an ordinary post, the first of all first.
const BY_RANK: [i32; 17] = [0, 11, 5, 8, 1, 12, 9, 6, 2, 13, 7, 10, 3, 4, 14, 15, 16];

/// The callings of posts in the order in which they are filled.
const BY_POST: [i32; 14] = [13, 12, 11, 10, 9, 8, 3, 2, 1, 7, 6, 5, 16, 0];

/// Gives every pig of the first side the post that suits it best.
fn take_posts(world: &mut World, posts: &mut [Post]) {
    for post in posts.iter_mut() {
        post.wanted = post.wanted.map(|calling| match calling {
            1..=3 => 3,
            4 | 14..=16 => 16,
            5..=7 => 7,
            8..=10 => 10,
            11..=13 => 13,
            other => other,
        });
    }
    let pigs: Vec<_> = world.pigs.iter().copied().filter(|&id| pig(world, id).owner == Some(0)).take(posts.len()).collect();
    assert_eq!(pigs.len(), posts.len(), "posts and pigs of the first side");
    let ranks: Vec<_> = pigs.iter().map(|&id| pig(world, id).rank).collect();
    let mut taken: Vec<Option<usize>> = vec![None; pigs.len()];
    for calling in BY_POST {
        for (i, post) in posts.iter_mut().enumerate() {
            if post.wanted != Some(calling) {
                continue;
            }
            let asked: Vec<i32> = match calling {
                0 => BY_RANK.to_vec(),
                3 | 7 | 10 | 13 => (calling..calling + 3).collect(),
                16 => BY_RANK.iter().rev().copied().collect(),
                _ => continue,
            };
            let first = asked.iter().find_map(|&rank| (0..pigs.len()).find(|&p| taken[p].is_none() && ranks[p] == rank));
            if let Some(p) = first {
                taken[p] = Some(i);
                post.wanted = None;
            }
        }
    }
    for of_pig in &mut taken {
        if of_pig.is_none() {
            let free = posts.iter().position(|post| post.wanted.is_some()).expect("as many posts as pigs");
            posts[free].wanted = None;
            *of_pig = Some(free);
        }
    }
    for (&id, post) in pigs.iter().zip(taken.into_iter().flatten()) {
        let post = posts[post];
        let thing = world.thing_mut(id);
        thing.body.place = Vector::of(post.place);
        let Kind::Pig(pig) = &mut thing.kind else { unreachable!() };
        pig.sheltered = post.sheltered;
        if post.from_the_air {
            let height = (world.random.draw() & 0x1ff) as i16 + 0xc00;
            world.thing_mut(id).raise(height);
            crate::motion::float(world, id, false);
        }
        leave_cell(world, id);
        makers::look_at_tiles(world, id);
        let thing = world.thing_mut(id);
        let [x, _, z] = thing.place();
        thing.last_seen = [x, z];
        enter_cell(world, id);
    }
}

fn pig(world: &World, id: ThingId) -> &Pig {
    match &world.thing(id).kind {
        Kind::Pig(pig) => pig,
        other => panic!("not a pig: {other:?}"),
    }
}

/// Several people play: every side's pigs come down at posts of theirs, drawn by lot.
fn draw_posts(world: &mut World, rules: &Rules, posts: &mut [Post]) {
    for side in 0..rules.squads_in_play {
        for member in 0..rules.squad {
            // With two sides on a map for four, each side has two groups of posts and uses them in turn.
            let has_two = rules.squads_in_play == 2 && posts.len() != 10;
            let wanted = Some((side + if has_two { member % 2 * 2 } else { 0 }) as i32);
            assert!(posts.iter().any(|post| post.wanted == wanted), "no post left for side {side}");
            let post = loop {
                let i = world.random.below(posts.len() as i32) as usize;
                if posts[i].wanted == wanted {
                    break &mut posts[i];
                }
            };
            post.wanted = None;
            let recruit = Recruit {
                side,
                class: Class::OfSquad,
                place: post.place,
                angle: turned_to_game(post.angle as i16),
                from_the_air: true,
                energy: None,
                sheltered: false,
                waits_in_air: false,
            };
            let id = join(world, rules, recruit);
            world.thing_mut(id).fixed = false;
        }
    }
}

/// Trees and rocks of a map come in several looks, drawn by lot. Gives the number and how much higher the piece stands.
pub fn dressed(random: &mut Random, number: i32, plain: bool) -> (i32, i16) {
    if plain {
        return match number {
            0x74..=0x76 => (number - 12, 0),
            0x77 | 0x78 => (0x6d, 0),
            0x79 => (0x6e, -30),
            0x7a => (0x6e, -140),
            0x7b => (0x6e, 40),
            0x7c => (0x6f, 130),
            0x7d => (0x6f, 125),
            0x7e => (0x6f, 145),
            0x7f => (0x70, 0),
            0x80 | 0x81 => (0x70, 145),
            0x82 => (0x71, 0),
            0x83 => (0x71, -75),
            other => (other, 0),
        };
    }
    let looks = match number {
        0x68..=0x6a => number + 12,
        0x6d => 0x77 + (random.draw() & 1),
        0x6e => 0x79 + random.below(3),
        0x6f => 0x7c + random.below(3),
        0x70 => 0x7f + random.below(3),
        0x71 => 0x82 + (random.draw() & 1),
        0x6b | 0x6c => number,
        0x77 => return (number, -20),
        0x78 => return (number, -150),
        other => return (other, 0),
    };
    let lift = match looks {
        0x74..=0x78 => 0,
        0x7a => 80,
        0x7b => -100,
        0x7c => -130,
        0x7d => -125,
        0x7e | 0x80 | 0x81 => -145,
        0x83 => 75,
        _ => 1,
    };
    (looks, lift)
}
