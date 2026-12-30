//! What makes a pig suffer: gas that takes its senses, water, slopes, and its way back to dry land.

use crate::angles::heading_and_rise;
use crate::blows::turn_between;
use crate::body::Shape;
use crate::hurt::{self, By, End};
use crate::makers::set_firmness;
use crate::math::Vector;
use crate::motion::{self, movement, puff, Cloud, Spot};
use crate::pig::{pig_mut, Ailments, Pig};
use crate::jumping::be_firm;
use crate::pig_meets::{tire, SLIPPERY};
use crate::pig_step::{count_blown_up, is_at_play, sinks_into, FIELD, SWAMP, WATER};
use crate::room::has_room;
use crate::stage::State;
use crate::thing::set_resting;
use crate::use_weapon::turn;
use crate::walking::{jump, walk};
use crate::world::{ThingId, Wish, World};

/// As fast as a pig runs.
const FULL: i32 = 0x40;
/// It turns by this much in one step, and is content when it looks nearly where it wants to.
const TURN: i32 = 0x20;
const NEARLY: i32 = 0x40;

/// What gas does to a pig that breathed it, as long as it shows: it reels, bleeds from the ears, and in the end runs about.
pub(crate) fn show(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    let ailments = &mut pig.ailments;
    if ailments.shows_for <= 0 {
        return;
    }
    if ailments.ends {
        ailments.shows_for -= 1;
        if ailments.shows_for == 0 {
            // Also if it was not mad before: then it is from now on.
            ailments.sorts ^= Ailments::MAD;
            ailments.ends = false;
        }
    }
    let still_shows = ailments.shows_for > 0;
    let is_busy = pig.keeps_firing || pig.charges || matches!(pig.state, Pig::FALLS | Pig::DIES | Pig::LEAVES);
    world.busy = true;
    if !still_shows || is_busy || world.thing(id).body.moving {
        return;
    }
    let by = (world.random.draw() & 0x3f) - 0x20;
    turn(world, id, by);
    let looks = world.thing(id).angles()[1];
    if world.random.draw() & 0xf == 0 {
        gasp(world, id, looks);
    }
    puff(world, id, Spot::Ears, [true, true], Cloud::Blood);
    if pig_mut(world, id).ailments.ends {
        walk(world, id, FULL);
        if world.random.draw() & 0xf == 0 {
            leap_about(world, id);
        }
    }
}

fn gasp(world: &mut World, id: ThingId, looks: i32) {
    const MOANS: [i32; 2] = [0x4b, 0x4c];
    const HEAD: usize = 2;
    const MOUTH: [i16; 3] = [150, 0, 0];
    if pig_mut(world, id).sound.is_none() {
        let number = MOANS[(world.random.draw() & 1) as usize];
        let pitch = (world.random.draw() & 0xf) as u8 + 90;
        world.wish(Wish::SoundFrom { number, volume: 40, pitch, thing: id });
    }
    let offset = pig_mut(world, id).stance.bones[HEAD].point(MOUTH);
    world.wish(Wish::Puff { number: 0x12, on: None, offset, rise: 0, heading: looks as i16, mark: true });
}

fn leap_about(world: &mut World, id: ThingId) {
    let [place, _] = puff(world, id, Spot::Behind, [true, false], Cloud::Gas);
    let number = match world.random.draw() & 3 {
        0 => 0x3e,
        1 => 0x3f,
        _ => 0x40,
    };
    let pitch = (world.random.draw() & 0xf) as u8 + 100;
    let volume = (world.random.draw() & 0xf) as i16 + 50;
    world.sound_at(number, volume, pitch, place);
    jump(world, id);
}

/// Counts how long the pig has been in the water or on a slope. Its feet hold less there, and the water takes its health.
pub fn feel_water_and_slope(world: &mut World, id: ThingId) {
    let [x, _, z] = world.thing(id).place();
    let pig = pig_mut(world, id);
    if !pig.on_ground || pig.is_firing {
        (pig.swims_for, pig.slides_for) = (0, 0);
        return;
    }
    let (tumbles, is_slippery) = (pig.tumbles, pig.firmness.map(|v| v as i16) == SLIPPERY);
    if pig.state == Pig::FLEES {
        pig.slides_for = 0;
    } else if !world.ground.is_wall(x, z) {
        pig_mut(world, id).slides_for = 0;
        if !tumbles {
            be_firm(world, id);
        }
    } else {
        world.busy = true;
        pig_mut(world, id).slides_for += 1;
        if tumbles {
            tire(world, id, true);
        } else if !is_slippery {
            set_firmness(world, id, SLIPPERY.map(|v| v as u16));
        }
    }
    match sinks_into(world, id) {
        Some(kind) => swim_on(world, id, kind),
        None => pig_mut(world, id).swims_for = 0,
    }
}

fn swim_on(world: &mut World, id: ThingId, kind: u8) {
    /// Steps before it tries to get out by itself.
    const PATIENCE: i32 = 5;
    /// In 128ths of health for one step.
    const MOST: i32 = 0x40;
    const JUST_ALIVE: i32 = 0x80;
    let is_left_alone = !is_at_play(world, id) || world.stage.state == State::Settles;
    world.busy = true;
    let pig = pig_mut(world, id);
    pig.swims_for += 1;
    if (3..=Pig::LEAVES).contains(&pig.state) {
        return;
    }
    if pig.state != Pig::FLEES && pig.swims_for > PATIENCE && pig.ailments.shows_for == 0 && is_left_alone {
        run_to_safety(world, id);
    }
    let sides = world.battle.sides;
    let health = world.thing(id).health;
    let pig = pig_mut(world, id);
    if kind == SWAMP {
        pig.ailments.sorts |= Ailments::POISONED;
    } else if matches!(pig.rank, 4 | 14..=16) && sides < 2 {
        // These can swim, when the game is played alone.
        if health < JUST_ALIVE {
            hurt::pig(world, id, 1, By::Water);
        }
        return;
    }
    let drown = |world: &mut World| {
        let damage = pig_mut(world, id).swims_for.min(MOST);
        hurt::pig(world, id, damage, By::Water);
    };
    drown(world);
    // It costs the pig at play twice as much.
    if is_at_play(world, id) && world.stage.state != State::Settles {
        drown(world);
    }
}

/// The eight directions in which a pig looks for dry land, in tiles.
const AROUND: [[i32; 2]; 8] = [[0, 1], [1, 1], [1, 0], [1, -1], [0, -1], [-1, -1], [-1, 0], [-1, 1]];

/// The middle of a tile, by its number along one side.
fn middle(tile: i32) -> i16 {
    (tile * 0x200 - 0x3f00) as i16
}

/// Looks for the nearest dry place and lets the pig run there. Without one the pig is lost.
pub fn run_to_safety(world: &mut World, id: ThingId) {
    let [x, _, z] = world.thing(id).place();
    let start = [x, z].map(|v| (i32::from(v) + 0x4000) >> 9);
    let found = AROUND.map(|way| dry_land(world, id, start, way));
    if found == [None; 8] {
        return lose(world, id);
    }
    // For a direction without dry land the original compares its own tile's numbers as if they were a distance. Near the
    // corner of the map with the smallest numbers they win, and the pig runs somewhere else.
    let ways = found.map(|way| way.unwrap_or(start));
    let square = |way: &[i32; 2]| way[0] * way[0] + way[1] * way[1];
    let Some(nearest) = ways.iter().min_by_key(|way| square(way)) else { return };
    let target = [middle(start[0] + nearest[0]), 0, middle(start[1] + nearest[1])];
    pig_mut(world, id).target = target;
    world.thing_mut(id).body.stop();
    set_resting(world, id);
    let pig = pig_mut(world, id);
    if pig.state_after != Pig::FLEES {
        pig.state_after = pig.state;
    }
    (pig.state, pig.has_turned) = (Pig::FLEES, false);
}

/// How many tiles away the first dry tile with room for the pig is in one direction. Walls end the search.
fn dry_land(world: &mut World, id: ThingId, start: [i32; 2], way: [i32; 2]) -> Option<[i32; 2]> {
    const FAR: i32 = 16;
    /// The part of the map pigs play on.
    const INSIDE: std::ops::RangeInclusive<i32> = 8..=0x37;
    for steps in 1..=FAR {
        let offset = way.map(|v| v * steps);
        let [x, z] = [start[0] + offset[0], start[1] + offset[1]];
        if !(0..0x40).contains(&x) || !(0..0x40).contains(&z) {
            return None;
        }
        if !INSIDE.contains(&x) || !INSIDE.contains(&z) {
            continue;
        }
        let place = [middle(x), middle(z)];
        let tile = world.ground.tile(place[0], place[1]);
        // In the camp walls do not count for one that does not swim yet.
        let is_wall = tile.wall.is_some();
        let swims = matches!(pig_mut(world, id).act.movement, Some(movement::SWIM | movement::SWIM_ALONE | movement::DROWN));
        if is_wall && (!world.battle.training || swims) {
            return None;
        }
        if matches!(tile.kind, WATER | SWAMP) && tile.water {
            if is_wall {
                return None;
            }
            continue;
        }
        if fits_a_tile(world, id, place) {
            return Some(offset);
        }
    }
    None
}

/// Whether a pig with the width of half a tile has room at a place.
fn fits_a_tile(world: &mut World, id: ThingId, [x, z]: [i16; 2]) -> bool {
    const WIDTH: f32 = 256.0;
    let Shape::Box { half, .. } = world.thing(id).body.shape else { panic!("a pig without a box") };
    world.thing_mut(id).body.shape = Shape::of_sides(Vector::new(WIDTH, half.y + half.y, WIDTH));
    let has_room = has_room(world, id, x, z);
    world.thing_mut(id).body.shape = Shape::of_sides(half + half);
    has_room
}

/// There is no way out: the pig is gone at once.
fn lose(world: &mut World, id: ThingId) {
    count_blown_up(world, id);
    let [x, _, z] = world.thing(id).place();
    // The original forgot to make tiles out of the place, so it asks about water somewhere else.
    let [column, row] = [x, z].map(|v| middle(i32::from(v) & 0x3f));
    let end = if world.ground.tile(column, row).water {
        End::Drowns
    } else if world.ground.tile(x, z).kind == SWAMP {
        End::Sinks
    } else {
        End::Dies
    };
    hurt::leave(world, id, end);
    if is_at_play(world, id) {
        world.end_turn();
    }
}

/// A pig on its way to dry land: it turns there, then runs until it has arrived or is somewhere it can stay.
pub(crate) fn flee(world: &mut World, id: ThingId) {
    const NEAR: i32 = 0x4c;
    if world.thing(id).body.moving {
        return motion::fall(world, id);
    }
    world.busy = true;
    let place = world.thing(id).place();
    let target = pig_mut(world, id).target;
    if [0, 2].iter().all(|&i| (i32::from(place[i]) - i32::from(target[i])).abs() < NEAR) {
        pig_mut(world, id).has_turned = false;
        walk(world, id, FULL);
        return stop_fleeing(world, id);
    }
    let [heading, _] = heading_and_rise(place, target);
    if !pig_mut(world, id).has_turned {
        let turn_left = turn_between(world.thing(id).angles()[1], heading);
        if turn_left.abs() <= NEARLY {
            pig_mut(world, id).has_turned = true;
        } else {
            turn(world, id, if turn_left < 1 { -TURN } else { TURN });
        }
        return;
    }
    let [x, _, z] = place;
    let inside = |v: i16| -FIELD < v && v < FIELD;
    if sinks_into(world, id).is_none() && !world.ground.is_wall(x, z) && inside(x) && inside(z) {
        pig_mut(world, id).has_turned = false;
        return stop_fleeing(world, id);
    }
    world.thing_mut(id).set_angles([0, heading, 0]);
    walk(world, id, FULL);
}

/// Back to what it did before.
fn stop_fleeing(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    pig.state = if pig.state_after == Pig::FLEES { 0 } else { pig.state_after };
}
