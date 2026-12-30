//! The end of a shot: it bursts with fire or gas, throws pieces about that burst themselves, and leaves a mark on the ground.

use crate::ammunition::{self, blast, frighten, Launch, State, Trigger};
use crate::body::Shape;
use crate::makers::marker;
use crate::math::whole;
use crate::mission;
use crate::motion;
use crate::pig::pig_mut;
use crate::thing::Kind;
use crate::world::{ThingId, View, Wish, World};

mod sort {
    pub const BOMB: usize = 0;
    pub const TWO_BOMBS: usize = 1;
    pub const GUIDED: usize = 0x23;
    pub const MADDENING: usize = 0x1b;
    pub const RIDDEN: usize = 0x2f;
}

/// What is seen.
#[derive(Clone, Copy)]
enum Fire {
    /// As large and strong as the numbers of its kind say.
    Of(i32),
    /// A spark where a bullet ended.
    Spark(i32),
    None,
}

/// What is heard. `lot`: a bit of the pitch that is drawn.
#[derive(Clone, Copy)]
struct Bang {
    number: i32,
    volume: i16,
    pitch: u8,
    lot: i32,
    sort: u8,
}

const fn bang(number: i32) -> Bang {
    Bang { number, volume: 100, pitch: 100, lot: 0, sort: 2 }
}

/// One of two pitches.
const fn either(number: i32, pitch: u8) -> Bang {
    Bang { pitch, lot: 0x20, ..bang(number) }
}

const fn hiss(number: i32, volume: i16) -> Bang {
    Bang { volume, sort: 0, ..bang(number) }
}

/// The pieces it comes to. All fly off to the sides, one after the other all around, but often the last one straight up.
#[derive(Clone, Copy)]
struct Pieces {
    sort: usize,
    count: i32,
    /// From one to the next, in the game's steps.
    apart: i32,
    /// So much higher than the one before each begins.
    above: i32,
    rise: i32,
    strength: i32,
    last_goes_up: bool,
    /// The strength of the one that goes straight up.
    strength_up: i32,
    /// Whoever fired the shot has fired the pieces, too.
    are_owned: bool,
    /// Smoke or fire behind each.
    trail: Option<i32>,
    /// The camera goes with the last one.
    view: Option<View>,
    /// The one who fired has nothing in the air any more: what the pieces do is not waited for.
    let_go: bool,
}

const FULL: i32 = 0xfff;
const PIECES: Pieces = Pieces {
    sort: 0, count: 0, apart: 0, above: 40, rise: 1000, strength: FULL, strength_up: FULL, last_goes_up: true, are_owned: true, trail: None, view: None, let_go: true,
};

struct End {
    fire: Fire,
    bangs: &'static [Bang],
    pieces: Option<Pieces>,
}

const NOTHING: End = End { fire: Fire::None, bangs: &[], pieces: None };
const USUAL: &[Bang] = &[bang(0xc)];
const DEEP: &[Bang] = &[bang(0xd)];
const LOUD: &[Bang] = &[either(0xc, 84)];
const LOUD_AND_HIGH: &[Bang] = &[either(0xc, 100)];
const DEEP_AND_LOUD: &[Bang] = &[either(0xd, 84)];
const DEEP_AND_HOARSE: &[Bang] = &[either(0xd, 94)];
const DOUBLE: &[Bang] = &[bang(0x2e), bang(0xd)];
const FIZZLE: &[Bang] = &[hiss(0xe, 100)];
const GAS: &[Bang] = &[hiss(0x1c, 50)];

fn end_of(sort: usize) -> End {
    use Fire::{Of, Spark};
    const BULLETS: Option<View> = Some(View::Bullet);
    const THROWN: Option<View> = Some(View::Throw);
    let plain = |fire, bangs| End { fire, bangs, pieces: None };
    let with = |fire, bangs, pieces| End { fire, bangs, pieces: Some(pieces) };
    match sort {
        0 => with(Of(0x5a), LOUD, Pieces { sort: 0xb, count: 5, apart: 0x400, above: 200, rise: 0x3b6, view: THROWN, ..PIECES }),
        1 => with(Of(0x5a), LOUD, Pieces { sort: 0, count: 2, apart: -0x800, strength: 0x9c4, last_goes_up: false, view: THROWN, let_go: false, ..PIECES }),
        2 => plain(Of(0x57), DEEP_AND_HOARSE),
        3 => with(Fire::None, DEEP_AND_LOUD, Pieces { sort: 0x15, count: 4, apart: 0x555, view: BULLETS, ..PIECES }),
        4 => plain(Of(0x5e), DEEP),
        5 => with(Of(0x4d), DEEP_AND_LOUD, Pieces { sort: 0x15, count: 8, apart: 0x200, rise: 0x3b6, view: BULLETS, ..PIECES }),
        6 => plain(Of(0x4e), DEEP),
        7 => with(Of(0x4f), DEEP, Pieces { sort: 0x26, count: 5, apart: 0x400, above: 0x80, rise: 0x226, strength: 0x200, strength_up: 0x80, are_owned: false, trail: Some(0x14), view: BULLETS, ..PIECES }),
        8 => plain(Of(0x50), DOUBLE),
        9 => plain(Of(0x51), DEEP),
        0xa | 0x31 => plain(Of(0x53), USUAL),
        0xb | 0x32 => plain(Of(0x4a), USUAL),
        0xc..=0xe | 0x10 | 0x12 | 0x24 | 0x2c | 0x36 => plain(Spark(0x3f), &[]),
        0xf => plain(Spark(0x40), &[]),
        0x17 | 0x2d => plain(Fire::None, FIZZLE),
        0x18 | 0x1d..=0x1f => plain(Of(0x54), USUAL),
        0x19 => with(Of(0x46), LOUD, Pieces { sort: 0x21, count: 5, apart: 0x400, view: THROWN, let_go: false, ..PIECES }),
        0x1a => plain(Of(0x5d), GAS),
        0x1b => plain(Of(0x5f), GAS),
        0x1c => plain(Of(0x5e), GAS),
        // Splinters, flat over the ground.
        0x20 => with(Of(0x46), LOUD, Pieces { sort: 0xc, count: 10, apart: 0x199, above: 0, rise: 0, last_goes_up: false, ..PIECES }),
        0x21 => plain(Of(0x47), USUAL),
        0x22 => plain(Of(0x48), USUAL),
        0x23 => plain(Of(0x49), USUAL),
        0x25 => plain(Of(0x60), USUAL),
        0x26 | 0x28 => plain(Of(0x55), USUAL),
        0x27 | 0x29 => with(Of(0x4c), USUAL, Pieces { sort: 0xb, count: 4, apart: 0x555, rise: 0x3b6, strength: 0x800, strength_up: 0x800, are_owned: false, trail: Some(0x17), view: BULLETS, ..PIECES }),
        0x2a => with(Of(0x58), LOUD_AND_HIGH, Pieces { sort: 0xb, count: 3, apart: 0x555, rise: 0x3b6, last_goes_up: false, view: THROWN, ..PIECES }),
        0x2e => plain(Of(0x4b), USUAL),
        0x30 => with(Of(0x5a), LOUD, Pieces { sort: 0x32, count: 5, apart: 0x400, view: THROWN, ..PIECES }),
        0x33 => with(Of(0x58), LOUD_AND_HIGH, Pieces { sort: 0x32, count: 3, apart: 0x555, rise: 0x3b6, last_goes_up: false, view: THROWN, ..PIECES }),
        0x34 | 0x35 => plain(Of(0x59), USUAL),
        _ => NOTHING,
    }
}

/// Bullets, and what comes in rows of them. They leave no mark on the ground.
fn is_bullet(sort: usize) -> bool {
    matches!(sort, 0xc..=0x13 | 0x2c | 0x36)
}

/// How the shot is watched, and whether the camera has been given something else to look at already.
struct Eyes {
    is_watched: bool,
    has_turned: bool,
}

/// The last thing a shot does. In water or a swamp it is gone without a burst.
pub fn burst(world: &mut World, id: ThingId) {
    let Kind::Ammunition(shot) = &world.thing(id).kind else { panic!("only shots burst") };
    let (sort, sinks) = (shot.sort, shot.sinks);
    let is_quiet = shot.is_quiet;
    if sort == sort::GUIDED {
        world.drop_weapon();
    }
    frighten(world, id, false);
    if is_quiet {
        return;
    }
    mission::gone(world, id);
    let place = world.thing(id).place();
    let mut eyes = Eyes { is_watched: world.camera.looks_at() == Some(id), has_turned: false };
    let mut lets_go = false;
    if !sinks {
        if sort == sort::RIDDEN {
            end_ride(world, id, place, &mut eyes);
        } else {
            lets_go = end(world, id, sort, place, &mut eyes);
        }
    }
    if eyes.is_watched && !eyes.has_turned {
        look_at_place(world, place);
    }
    unite_neighbours(world, id, lets_go);
    mark_ground(world, sort, place);
}

fn end(world: &mut World, id: ThingId, sort: usize, place: [i16; 3], eyes: &mut Eyes) -> bool {
    let End { fire, bangs, pieces } = end_of(sort);
    match fire {
        Fire::Of(number) => {
            // The two bombs that come of one have smaller bursts than others.
            let is_small = sort == sort::BOMB && world.battle.small_bursts != 0;
            if is_small {
                world.battle.small_bursts -= 1;
            }
            let (size, reach) = blast(sort);
            world.burst(if is_small { 0x53 } else { number }, place, size, reach, ammunition::damage(sort));
        }
        Fire::Spark(number) => world.burst(number, place, 1000, 1, 2),
        Fire::None => {}
    }
    for bang in bangs {
        let by_lot = if bang.lot == 0 { 0 } else { (world.random.draw() & bang.lot) as u8 };
        world.wish(Wish::Sound { number: bang.number, volume: bang.volume, pan: 0, pitch: bang.pitch + by_lot, place: Some(place), sort: bang.sort });
    }
    if let Some(pieces) = pieces {
        if sort == sort::TWO_BOMBS {
            world.battle.small_bursts = pieces.count;
        }
        throw_pieces(world, id, place, pieces, eyes);
    }
    match sort {
        // Nothing is left of a bullet to look at.
        0xc..=0x13 | 0x24 | 0x2c | 0x36 => {
            if eyes.is_watched {
                world.look_at(None);
            }
            eyes.has_turned = true;
        }
        sort::MADDENING => {
            show_mad_pigs(world);
            eyes.has_turned = true;
            world.view(View::Pig, false);
        }
        0x22 | 0x23 | 0x2e => world.battle.shows_event = false,
        _ => {}
    }
    pieces.is_some_and(|pieces| pieces.let_go)
}

/// Makes the pieces and puts them into the chain of those that belong together, behind the one that has burst.
fn throw_pieces(world: &mut World, id: ThingId, place: [i16; 3], pieces: Pieces, eyes: &mut Eyes) {
    const UP: i32 = 0x400;
    let Kind::Ammunition(shot) = &world.thing(id).kind else { return };
    let (owner, heading) = (shot.owner.filter(|_| pieces.are_owned), shot.heading);
    let behind = world.thing(id).tied_to;
    let mut last = id;
    for i in 0..pieces.count {
        let is_last = i + 1 == pieces.count;
        let goes_up = is_last && pieces.last_goes_up;
        let (rise, heading) = match () {
            _ if goes_up => (UP, 0),
            // Splinters go the same ways whatever the shot did.
            _ if pieces.above == 0 => (pieces.rise, i * pieces.apart & 0xfff),
            _ => (pieces.rise, (heading + i * pieces.apart) & 0xfff),
        };
        let place = [place[0], (i32::from(place[1]) + i * pieces.above) as i16, place[2]];
        let strength = if goes_up { pieces.strength_up } else { pieces.strength };
        let piece = ammunition::create(world, Launch { sort: pieces.sort, owner, life: 0, place, rise, heading, strength });
        if let Some(number) = pieces.trail {
            world.wish(Wish::Puff { number, on: Some(piece), offset: [0; 3], rise: 0, heading: 0, mark: true });
        }
        if let (true, true, Some(view)) = (is_last, eyes.is_watched, pieces.view) {
            world.look_at(Some(piece));
            world.view(view, false);
            eyes.has_turned = true;
        }
        if pieces.sort == sort::BOMB {
            world.thing_mut(piece).body.clear = true;
        }
        tie(world, last, piece);
        last = piece;
    }
    world.thing_mut(last).tied_to = behind;
    if let Some(behind) = behind {
        world.thing_mut(behind).tied_before = Some(last);
    }
}

fn tie(world: &mut World, first: ThingId, second: ThingId) {
    world.thing_mut(first).tied_to = Some(second);
    world.thing_mut(second).tied_before = Some(first);
}

/// Out of its senses: all that breathed the gas begin to run about now, and the last of them is seen.
fn show_mad_pigs(world: &mut World) {
    for id in world.pigs.clone() {
        let ailments = &mut pig_mut(world, id).ailments;
        ailments.ends = true;
        if ailments.shows_for > 0 {
            world.look_at(Some(id));
        }
    }
}

/// Throws its rider off before it bursts under him.
fn end_ride(world: &mut World, id: ThingId, place: [i16; 3], eyes: &mut Eyes) {
    const LIFT: i16 = 0xb4;
    const FIRE: i32 = 0x52;
    world.wish(Wish::Sound { number: 0xd, volume: 100, pan: 0, pitch: 100, place: Some(place), sort: 2 });
    if eyes.is_watched {
        look_at_place(world, place);
        eyes.has_turned = true;
    }
    let Kind::Ammunition(shot) = &mut world.thing_mut(id).kind else { return };
    if let Some(rider) = shot.owner.take() {
        shot.armed = false;
        world.thing_mut(rider).raise(LIFT);
        motion::fall(world, rider);
        pig_mut(world, rider).shot = None;
        if world.battle.player.pig == Some(rider) {
            world.end_turn();
        }
        eyes.has_turned = true;
    }
    let (size, reach) = blast(sort::RIDDEN);
    world.burst(FIRE, place, size, reach, ammunition::damage(sort::RIDDEN));
    world.battle.shows_event = false;
}

/// The camera stays for a while where the shot was. When it goes round by itself already it does not need that.
fn look_at_place(world: &mut World, place: [i16; 3]) {
    if world.camera.follows_pig {
        return;
    }
    let marker = marker(world, place, 100);
    world.look_at(Some(marker));
    world.view(View::Pig, false);
}

/// Those before and behind it in its chain belong to each other now, and the one who fired waits for them, or for nothing.
fn unite_neighbours(world: &mut World, id: ThingId, lets_go: bool) {
    let thing = world.thing_mut(id);
    let (before, behind) = (thing.tied_before.take(), thing.tied_to.take());
    let Kind::Ammunition(shot) = &mut thing.kind else { return };
    let owner = shot.owner.take();
    if let Some(behind) = behind {
        world.thing_mut(behind).tied_before = before;
    }
    if let Some(before) = before {
        world.thing_mut(before).tied_to = behind;
    }
    if let Some(owner) = owner {
        pig_mut(world, owner).shot = if lets_go { None } else { before.or(behind) };
    }
}

fn mark_ground(world: &mut World, sort: usize, [x, y, z]: [i16; 3]) {
    const NEAR: i32 = 0x200;
    let height = world.ground.height(x, z) as i16;
    if (i32::from(height) - i32::from(y)).abs() < NEAR && !is_bullet(sort) {
        world.wish(Wish::Crater { place: [x, z], size: (ammunition::damage(sort) >> 7) * 20 });
    }
}

/// Whether no shot is under way any more. One that only waits for its time does not count, unless the oldest of all shots still moves.
pub fn are_over(world: &World) -> bool {
    let mut shots = world.order.iter().filter(|&&id| matches!(world.thing(id).kind, Kind::Ammunition(_))).peekable();
    let Some(&&oldest) = shots.peek() else { return true };
    let moves = world.thing(oldest).body.moving;
    !moves && shots.all(|&id| matches!(&world.thing(id).kind, Kind::Ammunition(shot) if shot.state == State::Waits(Trigger::Time)))
}

/// The mines somebody has thrown are buried where they lie, unless a pig is near, they hang in the air or the ground is no good:
/// those go off, one after the other, and the camera looks.
pub fn bury_or_burst(world: &mut World) {
    const BIG: usize = 0x27;
    const MINES: [usize; 2] = [0x26, BIG];
    const NEAR: i32 = 512;
    const ABOVE_GROUND: i32 = 0x20;
    const SOFT: [u8; 2] = [4, 11];
    for id in world.order.clone() {
        // A cloud may have lost its place to that of a mine before it.
        if !world.exists(id) {
            continue;
        }
        let thing = world.thing(id);
        let Kind::Ammunition(shot) = &thing.kind else { continue };
        let sort = shot.sort;
        if !MINES.contains(&sort) || shot.state == State::Waits(Trigger::Fuse) {
            continue;
        }
        let place @ [x, y, z] = thing.place();
        let Shape::Box { half, .. } = thing.body.shape else { panic!("a mine without a box") };
        let floor = i32::from(world.ground.height(x, z) as i16) + ABOVE_GROUND + whole(half.y) as i32;
        let is_near = |&pig: &ThingId| {
            let other = world.thing(pig);
            let near = other.place().into_iter().zip(place).all(|(a, b)| (i32::from(a) - i32::from(b)).abs() < NEAR);
            near && (other.active || matches!(&other.kind, Kind::Pig(pig) if pig.is_disguised))
        };
        let tile = world.ground.tile(x, z);
        let can_stay = floor >= i32::from(y) && !world.pigs.iter().any(is_near) && tile.mine.is_none()
            && !(SOFT.contains(&tile.kind) && world.is_water(x, z));
        if can_stay {
            world.sound_at(0x61, 60, 140, place);
            world.burst(6, place, 1000, 1, 2);
            world.ground.tile_mut(x, z).mine = Some(sort == BIG);
        } else {
            world.sound_at(0x28, 100, 100, place);
        }
        let Kind::Ammunition(shot) = &mut world.thing_mut(id).kind else { continue };
        if can_stay {
            shot.is_quiet = true;
            world.thing_mut(id).gone = true;
        } else {
            (shot.state, shot.driven_for) = (State::Waits(Trigger::Fuse), 0);
            world.look_at(Some(id));
            world.view(View::Homing, false);
        }
    }
}
