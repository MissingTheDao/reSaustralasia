//! A pig on foot: what it is told to do in a step, by keys or by its own fright, and how it does it. Those who move it only
//! note what they want; the pig's own step then carries it out with [`obey`].

use crate::ammunition::{self, Launch};
use crate::angles::{along, distance, heading_and_rise};
use crate::beats::{advance_legs, begin_anew, idle};
use crate::ground::TILE;
use crate::jumping::take_off;
use crate::math::{Vector, FULL_TURN};
use crate::motion::{self, movement, Act};
use crate::round;
use crate::pig::{self, pig_mut, Pig};
use crate::room::{feel_ground, has_room, kept_in, standing_height, step_into, Tread};
use crate::thing::{loosen_above, Kind};
use crate::world::{ThingId, World};

/// What a pig is told to do in its next step, by the bits of [`Pig::told`].
pub mod told {
    pub const FORWARD: u8 = 1;
    pub const BACK: u8 = 2;
    pub const TURN: u8 = 4;
    pub const JUMP: u8 = 8;
    /// Up a slope that is too steep to stand on.
    pub const CREEP: u8 = 0x10;
    /// Through water.
    pub const WADE: u8 = 0x20;
}

/// The movements on foot, by their numbers.
mod gait {
    pub const RUN: usize = 0;
    pub const LIMP: usize = 1;
    pub const DRAG: usize = 2;
    pub const BACK: usize = 3;
    pub const TURN: usize = 4;
    pub const LEAP_UP: usize = 8;
    pub const CREEP: usize = 0xb;
}

/// In 128ths: above the first a pig is fit, up to the second it is badly hurt.
const FIT: i32 = 0xc80;
const WEAK: i32 = 0x500;

/// Angles go from 0 up to this.
const LAST_ANGLE: i32 = 0xfff;
const HALF_TURN: i32 = 0x800;

/// The end of a movement, where it begins when it runs backwards.
const END: i32 = 0xfff;
const WHOLE: i32 = 0x1000;

/// How the camera looks through a sight.
const SIGHT: i32 = 0xe;

/// Kinds of ground that can be water: only there the picture of the tile is asked.
fn is_soft(kind: u8) -> bool {
    matches!(kind, 4 | 11)
}

/// Whether there is water one can swim in at the pig's place.
fn stands_in_water(world: &World, id: ThingId) -> bool {
    let [x, _, z] = world.thing(id).place();
    is_soft(world.ground.tile(x, z).kind) && world.is_water(x, z)
}

/// Out of its senses it runs as if it were fit.
fn runs_wild(pig: &Pig) -> bool {
    pig.ailments.ends && pig.ailments.shows_for > 0
}

/// A way as far as the pig's health lets it go.
fn as_far_as_able(way: i32, health: i32) -> i32 {
    match health {
        _ if way <= 0 => way,
        ..=WEAK => way / 3,
        ..=FIT => way * 2 / 3,
        _ => way,
    }
}

/// How far the pig gets in one step when it runs.
pub fn full_stride(world: &mut World, id: ThingId) -> i32 {
    const FULL: i32 = 0x40;
    let health = world.thing(id).health;
    as_far_as_able(pig_mut(world, id).speed * FULL / 16, health)
}

/// How high it aims, or the gun of what it sits in.
pub fn aims_at(world: &World, id: ThingId) -> i16 {
    let Kind::Pig(pig) = &world.thing(id).kind else { panic!("only pigs aim") };
    if !Pig::ABOARD.contains(&pig.state) {
        return pig.rise as i16;
    }
    match pig.inside.map(|shell| &world.thing(shell).kind) {
        Some(Kind::Vehicle(vehicle)) => vehicle.gun.rise,
        Some(Kind::Building(building)) => building.gun.rise,
        _ => 0,
    }
}

/// Tells a pig, or the vehicle it drives, to go: 0x40 is as fast as it can, less than 0 is backwards.
pub fn walk(world: &mut World, id: ThingId, by: i32) {
    /// Backwards it is slower.
    const BACKWARDS: i32 = -0x20;
    const CREEPS: i32 = 4;
    const WADES: i32 = 0x10;
    let mut by = by.max(BACKWARDS);
    let pig = pig_mut(world, id);
    if pig.state == Pig::FALLS || pig.is_firing {
        return;
    }
    if Pig::ABOARD.contains(&pig.state) {
        if let (Some(shell), true) = (pig.inside, pig.state == Pig::ABOARD[0]) {
            crate::guns::drive(world, shell, by);
        }
        return;
    }
    if by == 0 {
        return;
    }
    let (on_ground, looks, speed, is_wild) = (pig.on_ground, pig.looks, pig.speed, runs_wild(pig));
    let creeps = look_ahead(world, id, on_ground, along(by, looks));
    if creeps {
        by = by.clamp(0, CREEPS);
    } else {
        by = speed * by / 16;
        if !is_wild {
            by = as_far_as_able(by, world.thing(id).health);
        }
    }
    let wades = on_ground && stands_in_water(world, id);
    let pig = pig_mut(world, id);
    if wades {
        pig.told |= told::WADE;
        pig.waded_by = by.clamp(-WADES, WADES);
    } else if by < 0 {
        pig.told |= told::BACK;
        pig.backed_by = by;
    } else if by > 0 && creeps {
        pig.told |= told::CREEP;
        pig.crept_by = by;
    } else if by > 0 {
        pig.told |= told::FORWARD;
        pig.walked_by = by;
    }
}

/// Notes whether the way is free. Whether it goes up a wall there.
fn look_ahead(world: &mut World, id: ThingId, on_ground: bool, way: [i32; 2]) -> bool {
    let inside = -0x3dff..=0x3dff;
    let [x, _, z] = world.thing(id).place();
    // Over the edge of the map it stays where it is, along each side by itself.
    let ahead = |at: i16, way: i32| {
        let goal = i32::from(at) + way;
        if inside.contains(&goal) { goal as i16 } else { at }
    };
    let goal = [ahead(x, way[0]), ahead(z, way[1])];
    let is_free = on_ground && has_room(world, id, goal[0], goal[1]);
    pig_mut(world, id).way_is_free = is_free;
    let height = |x: i16, z: i16| i32::from(world.ground.height(x, z) as i16);
    is_free && height(goal[0], goal[1]) > height(x, z) && world.ground.is_wall(x, z)
}

/// Tells a pig to jump, if it can and has rested since the last time. Whether it will.
pub fn jump(world: &mut World, id: ThingId) -> bool {
    /// Steps between two jumps, and what is added for one that is hurt.
    const REST: i32 = 14;
    const HURT: i32 = 5;
    const BADLY_HURT: i32 = 10;
    let pig = pig_mut(world, id);
    let is_busy = pig.state == Pig::FALLS || pig.is_firing || pig.charges || pig.leap.takes_off || pig.leap.rises;
    if is_busy || pig.jumped_ago <= REST {
        return false;
    }
    if pig.on_ground {
        let [x, _, z] = world.thing(id).place();
        if world.ground.is_wall(x, z) || stands_in_water(world, id) {
            return false;
        }
    }
    let health = world.thing(id).health;
    let pig = pig_mut(world, id);
    if Pig::ABOARD.contains(&pig.state) {
        return false;
    }
    pig.told |= told::JUMP;
    pig.jumps = 1;
    pig.jumped_ago = match health {
        ..=WEAK => -BADLY_HURT,
        ..=FIT => -HURT,
        _ => 0,
    };
    true
}

/// Looks for a vehicle it could get into.
pub fn look_for_vehicle(world: &mut World, id: ThingId) -> bool {
    /// Not found by a pig on foot. What it is, is not settled.
    const CLOSED: i32 = 6;
    let found = nearest_open(world, id, |kind| match kind {
        Kind::Vehicle(vehicle) if vehicle.sort != CLOSED => Some((vehicle.seats, &vehicle.crew)),
        _ => None,
    });
    pig_mut(world, id).near_vehicle = found;
    found.is_some()
}

/// And for a building.
pub fn look_for_building(world: &mut World, id: ThingId) -> bool {
    let found = nearest_open(world, id, |kind| match kind {
        Kind::Building(building) => Some((building.seats, &building.crew)),
        _ => None,
    });
    pig_mut(world, id).near_building = found;
    found.is_some()
}

/// The nearest thing with a free seat and nobody of another player in it, in front of the pig or right beside it.
fn nearest_open(world: &World, id: ThingId, seats: impl Fn(&Kind) -> Option<(i32, &Vec<ThingId>)>) -> Option<ThingId> {
    const NEAR: i32 = 0x400;
    const BESIDE: i32 = 0x100;
    const IN_FRONT: i32 = 0x200;
    let owner = |id: ThingId| match &world.thing(id).kind {
        Kind::Pig(pig) => pig.owner,
        _ => None,
    };
    // From half a turn to the left to half a turn to the right.
    let around = |angle: i32| {
        if angle < -HALF_TURN {
            angle + FULL_TURN
        } else if angle > HALF_TURN {
            angle - FULL_TURN
        } else {
            angle
        }
    };
    let me = world.thing(id);
    let (place, looks) = (me.place(), around(me.angles()[1]));
    let mut nearest = NEAR;
    let mut found = None;
    for &other in &world.order {
        let thing = world.thing(other);
        let Some((seats, crew)) = seats(&thing.kind) else { continue };
        let its = thing.place();
        let away = distance(place, its);
        let first = crew.first().and_then(|&first| owner(first));
        if away >= nearest || seats == crew.len() as i32 || first.is_some() && first != owner(id) {
            continue;
        }
        let is_beside = [0, 2].iter().all(|&i| (i32::from(its[i]) - i32::from(place[i])).abs() < BESIDE);
        let [heading, _] = heading_and_rise(place, its);
        if is_beside || around(looks - around(heading)).abs() < IN_FRONT {
            (nearest, found) = (away, Some(other));
        }
    }
    found
}

/// Does what the pig was told since its last step.
pub fn obey(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    if pig.state == Pig::FALLS {
        return;
    }
    let told = pig.told;
    let (by, strain) = match told {
        _ if told & told::FORWARD != 0 => (pig.walked_by, 1),
        _ if told & told::BACK != 0 => (pig.backed_by, 0),
        _ if told & told::CREEP != 0 => (pig.crept_by, 2),
        _ if told & told::WADE != 0 => (pig.waded_by, 2),
        _ => (0, 0),
    };
    pig.strain += strain;
    let was_in_water = stands_in_water(world, id);
    if by != 0 && go(world, id, by) == Tread::OverEdge {
        // Three halves of its pace take it off the edge.
        let push = by.abs() * 3 / 2;
        set_leap(world, id, by, 0, push);
        take_off(world, id);
        pig_mut(world, id).leap.push = 0;
        return;
    }
    // What it met on the way may have thrown it down or lifted it.
    let was_on_ground = pig_mut(world, id).on_ground;
    let is_in_water = stands_in_water(world, id);
    feel_ground(world, id);
    let pig = pig_mut(world, id);
    let on_ground = pig.on_ground;
    if !is_in_water {
        pig.swims_for = 0;
    }
    if on_ground && is_in_water && !(was_on_ground && was_in_water) {
        return motion::swim(world, id);
    }
    if was_on_ground && was_in_water && !(on_ground && is_in_water) {
        return leave_water(world, id);
    }
    if on_ground {
        step_on_mine(world, id);
    }
    let pig = pig_mut(world, id);
    if pig.folds_chute {
        return;
    }
    // What it met may have changed its mind meanwhile.
    let told = pig.told;
    match told {
        _ if told & told::JUMP != 0 => leap(world, id, by),
        _ if told & told::WADE != 0 => wade(world, id, by),
        _ if told & (told::FORWARD | told::BACK | told::CREEP) != 0 => move_legs(world, id, by),
        _ if told & told::TURN != 0 => turn_on_the_spot(world, id, on_ground && is_in_water),
        _ => {}
    }
}

/// Takes the pig to where its step ends.
fn go(world: &mut World, id: ThingId, by: i32) -> Tread {
    let before = world.thing(id).place();
    let tread = if pig_mut(world, id).way_is_free {
        let way = along(by, pig_mut(world, id).looks);
        let goal = [i32::from(before[0]) + way[0], i32::from(before[2]) + way[1]];
        let [x, z] = kept_in(world, id, goal).map(|v| v as i16);
        let height = standing_height(world, id, x, z);
        world.thing_mut(id).body.place = Vector::of([x, height, z]);
        pig_mut(world, id).dodges = None;
        Tread::Moved
    } else {
        step_into(world, id, by as i16)
    };
    let after = world.thing(id).place();
    if !pig_mut(world, id).way_is_free {
        round::tell(world);
    }
    match tread {
        Tread::AtEdge | Tread::Moved => leave(world, id, before, after),
        Tread::Blocked => {
            let pig = pig_mut(world, id);
            if pig.state == Pig::FLEES {
                pig.state = pig.state_after;
            }
        }
        Tread::OverEdge => {}
    }
    tread
}

/// What lay on the pig or leaned on it at its last place has to look whether it falls. Where the pig has gone along `z` alone, the
/// original forgets that, and where it has not gone at all it does it.
fn leave(world: &mut World, id: ThingId, before: [i16; 3], after: [i16; 3]) {
    let now = world.thing(id).place();
    if now[0] == before[0] && now[1] == before[1] && now[2] != before[2] {
        return;
    }
    world.thing_mut(id).body.place = Vector::of(before);
    loosen_above(world, id, true);
    world.thing_mut(id).body.place = Vector::of(after);
}

/// Which way a jump goes: where the pig looks, or away from there if it walks backwards.
fn set_leap(world: &mut World, id: ThingId, by: i32, rise: i32, push: i32) {
    let pig = pig_mut(world, id);
    let heading = if by < 0 { (pig.looks - HALF_TURN) & LAST_ANGLE } else { pig.looks };
    (pig.leap.rise, pig.leap.heading, pig.leap.push) = (rise, heading, push);
}

/// Out of the water with a splash, and the arms go back to the aim.
fn leave_water(world: &mut World, id: ThingId) {
    idle(world, id);
    let place = world.thing(id).place();
    world.burst(0xe, place, 1000, 1, 2);
    world.sound_at(0x19, 100, 100, place);
    let pig = pig_mut(world, id);
    if pig.has_drawn && pig.can_aim && !pig::is_aimed_without_arms(pig.weapon) {
        pig::aim(world, id, 0);
    }
}

/// A mine under the tile begins to burn. It goes off in its own steps.
pub(crate) fn step_on_mine(world: &mut World, id: ThingId) -> Option<ThingId> {
    const SMALL: usize = 0x28;
    const BIG: usize = 0x29;
    let [x, _, z] = world.thing(id).place();
    let is_big = world.ground.tile(x, z).mine?;
    let middle = |v: i16| ((i32::from(v) + 0x4000) / TILE * TILE - 0x3f00) as i16;
    let (x, z) = (middle(x), middle(z));
    let place = [x, world.ground.height(x, z) as i16, z];
    world.sound_at(0x28, 100, 100, place);
    let sort = if is_big { BIG } else { SMALL };
    let mine = ammunition::create(world, Launch { sort, owner: None, life: 0, place, rise: 0, heading: 0, strength: 0 });
    world.ground.tile_mut(x, z).mine = None;
    ammunition::set_target(world, mine, place);
    Some(mine)
}

/// Jumps at once if it runs, and from a crouch if it stands, goes back or hangs on a slope.
fn leap(world: &mut World, id: ThingId, by: i32) {
    const UP: i32 = 0x400;
    const LEAST: i32 = 0x30;
    let pig = pig_mut(world, id);
    if pig.leap.takes_off || pig.leap.rises {
        return;
    }
    let creeps = pig.told & told::CREEP != 0;
    set_leap(world, id, by, UP, (by / 2).abs() + LEAST);
    if by > 0 && !creeps {
        return take_off(world, id);
    }
    let pig = pig_mut(world, id);
    pig.state = Pig::FALLS;
    pig.leap.takes_off = true;
    motion::start_legs(world, id, Act::once(gait::LEAP_UP));
    pig_mut(world, id).has_finished = false;
}

fn wade(world: &mut World, id: ThingId, by: i32) {
    let pig = pig_mut(world, id);
    let (makes, holds, pace) = (pig.act.movement, pig.holds != 0, pig.legs.pace);
    if makes == Some(movement::SWIM_ALONE) || makes == Some(movement::SWIM) && holds {
        return run_legs(world, id, by * pace / 16);
    }
    let strokes = if holds { movement::SWIM } else { movement::SWIM_ALONE };
    let at = if by < 0 { END } else { 0 };
    motion::start_legs(world, id, Act { at, ..Act::once(strokes) });
}

/// The legs go on as fast as the pig moves, or begin the movement that fits how it is told to move and how it feels.
fn move_legs(world: &mut World, id: ThingId, by: i32) {
    let health = world.thing(id).health;
    let pig = pig_mut(world, id);
    let (told, movement, pace) = (pig.told, pig.act.movement, pig.legs.pace);
    let on_foot = match health {
        _ if runs_wild(pig) => gait::RUN,
        ..=WEAK => gait::DRAG,
        ..=FIT => gait::LIMP,
        _ => gait::RUN,
    };
    let is_right = |wanted: u8, by: usize| told & wanted == 0 || movement == Some(by);
    // A pig out of its senses that limps or drags itself goes on with that until something else ends it.
    let still_fits = match movement {
        Some(gait::RUN) => on_foot == gait::RUN,
        Some(gait::LIMP) => (WEAK + 1..=FIT).contains(&health),
        Some(gait::DRAG) => health <= WEAK,
        _ => false,
    };
    let goes_on = (told & told::FORWARD == 0 || still_fits) && is_right(told::BACK, gait::BACK) && is_right(told::CREEP, gait::CREEP);
    if goes_on {
        let whole = pace * by;
        let ahead = match movement {
            Some(gait::CREEP) => whole / 4,
            Some(gait::LIMP) => whole / 36,
            Some(gait::DRAG) => whole / 15,
            Some(gait::BACK) => by.abs() * pace / 16,
            _ => whole / 64,
        };
        advance_legs(world, id, ahead);
        if matches!(movement, Some(gait::LIMP | gait::DRAG)) {
            pig_mut(world, id).strain += 1;
        }
        return wrap_legs(world, id);
    }
    let next = match told {
        _ if told & told::CREEP != 0 => gait::CREEP,
        _ if told & told::BACK != 0 => gait::BACK,
        _ => on_foot,
    };
    if matches!(next, gait::LIMP | gait::DRAG) {
        pig.strain += 1;
    }
    start_either_way(world, id, next, by < 0);
}

fn start_either_way(world: &mut World, id: ThingId, movement: usize, backwards: bool) {
    let act = Act::once(movement);
    motion::start_legs(world, id, if backwards { Act { at: END, step: -1, ..act } } else { act });
}

/// Small steps while it turns. In the water it goes on swimming.
fn turn_on_the_spot(world: &mut World, id: ThingId, swims: bool) {
    let looks_through_sight = world.camera.mode == SIGHT;
    let pig = pig_mut(world, id);
    if pig.has_drawn && looks_through_sight {
        return;
    }
    let (by, pace) = (pig.turned_by, pig.legs.pace);
    if swims || pig.act.movement == Some(gait::TURN) {
        run_legs(world, id, pace * by / 32);
    } else {
        start_either_way(world, id, gait::TURN, by < 0);
    }
}

fn run_legs(world: &mut World, id: ThingId, by: i32) {
    advance_legs(world, id, by);
    wrap_legs(world, id);
}

/// A movement that has come to its end, or back to its beginning, starts over.
fn wrap_legs(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    let at = pig.act.at;
    if (0..WHOLE).contains(&at) {
        pig.legs.time = at;
        return;
    }
    pig.act.at = if at < 0 { at + WHOLE } else { at & END };
    pig.legs.time = pig.act.at & END;
    begin_anew(world, id);
}
