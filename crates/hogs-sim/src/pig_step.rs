//! What a pig does in every step of the battle: what becomes of it by itself, what it was told to do, and how its movement
//! goes on.

use crate::angles::distance;
use crate::beats::{blink, idle, move_mouth};
use crate::handling::{carry_out, go_on_with_weapon};
use crate::hurt::{self, End};
use crate::jumping::{can_be_broken_off, notice_neighbours};
use crate::math::short;
use crate::motion::{self, change_face};
use crate::movements::{self, on_its_feet, Progress};
use crate::pig::{pig_mut, Pig};
use crate::pig_meets::slide;
use crate::room::feel_ground;
use crate::stage::State;
use crate::thing::{set_moving, Kind, Thing};
use crate::use_weapon::turn;
use crate::walking::{look_for_building, look_for_vehicle, obey};
use crate::world::{ThingId, World};
use crate::{ailments, dying, throws};

/// The part of the map pigs play on, and the whole of it, from the middle to each side.
pub(crate) const FIELD: i16 = 0x3000;
const MAP: i16 = 0x3dff;

const JET_PACK: i32 = 0x32;

/// Kinds of ground that may be water, and the one of them that is a swamp.
pub(crate) const WATER: u8 = 4;
pub(crate) const SWAMP: u8 = 11;

/// The kind of the ground at the pig's place, if there is water or a swamp to sink into.
pub(crate) fn sinks_into(world: &World, id: ThingId) -> Option<u8> {
    let [x, _, z] = world.thing(id).place();
    let kind = world.ground.tile(x, z).kind;
    (matches!(kind, WATER | SWAMP) && world.is_water(x, z)).then_some(kind)
}

/// Notes a pig that is lost at once, without dying first.
pub(crate) fn count_blown_up(world: &mut World, id: ThingId) {
    world.battle.blown_up[0] += 1;
    let is_own = hurt::is_own(world, id);
    world.battle.blown_up[1 + usize::from(is_own)] += 1;
}

pub(crate) fn is_at_play(world: &World, id: ThingId) -> bool {
    world.battle.player.pig == Some(id)
}

pub fn step(world: &mut World, id: ThingId) {
    const HIGHEST: f32 = 32766.0;
    let thing = world.thing_mut(id);
    if short(thing.body.place.y) > HIGHEST as i16 {
        thing.body.place.y = HIGHEST;
    }
    let pig = pig_mut(world, id);
    pig.quiet_for = pig.quiet_for.wrapping_add(1);
    pig.climbed_ago = pig.climbed_ago.wrapping_add(1);
    if pig.state == Pig::GONE {
        pig.on_ground = false;
        return;
    }
    dying::smoke(world, id);
    loosen(world, id);
    if stay_on_map(world, id) == Outside::Lost {
        return;
    }
    let pig = pig_mut(world, id);
    if pig.open_for > 0 {
        pig.open_for -= 1;
        if pig.open_for == 0 {
            crate::pig::become_solid(world, id);
        }
    }
    // Somebody has pushed it, or taken away what it stood on.
    if world.thing(id).body.moving && !matches!(pig_mut(world, id).state, Pig::FALLS | Pig::DIES | Pig::LEAVES) {
        motion::fall(world, id);
    }
    feel_ground(world, id);
    ailments::show(world, id);
    if is_at_play(world, id) {
        notice_neighbours(world, id);
        obey_or_rest(world, id);
        stay_in_field(world, id);
    } else {
        obey_or_rest(world, id);
    }
    pig_mut(world, id).way_is_free = false;
    feel_ground(world, id);
    if stands_somewhere(world, id) && !stand_or_slide(world, id) {
        return;
    }
    look_what_is_near(world, id);
    let told = take_orders(world, id);
    use_weapon_in_time(world, id);
    move_face(world, id);
    let pig = pig_mut(world, id);
    pig.strain = pig.strain.clamp(0, MOST_STRAIN);
    match pig.state {
        0 | Pig::FALLS => on_its_own(world, id, told),
        Pig::FLEES => ailments::flee(world, id),
        3 | 4 => aboard(world, id),
        Pig::DIES => dying::die(world, id),
        Pig::LEAVES => dying::leave(world, id),
        _ => {}
    }
}

/// See [`Pig::strain`].
const MOST_STRAIN: i32 = 300;

/// Something has gone from under it: some steps later it begins to fall.
fn loosen(world: &mut World, id: ThingId) {
    if world.thing(id).countdown <= 0 {
        return;
    }
    world.busy = true;
    let thing = world.thing_mut(id);
    thing.countdown -= 1;
    if thing.countdown == 0 {
        set_moving(world, id);
    }
}

#[derive(PartialEq, Eq)]
enum Outside {
    Allowed,
    /// The pig has left the battle.
    Lost,
}

/// Whether a thing is within `reach` of the middle of the map, and not too deep or too high for the game's numbers.
fn is_within(thing: &Thing, reach: i16) -> bool {
    let [x, y, z] = thing.place();
    let sides = -reach..=reach;
    sides.contains(&x) && sides.contains(&z) && (-0x7ffe..0x7fff).contains(&y)
}

/// A pig outside of the field runs back by itself after a while. One that is off the map, or does not find back, is lost.
fn stay_on_map(world: &mut World, id: ThingId) -> Outside {
    const PATIENCE: i32 = 50;
    const LOST: i32 = 500;
    if is_within(world.thing(id), FIELD) {
        pig_mut(world, id).waits_for = 0;
        return Outside::Allowed;
    }
    let is_alive = world.thing(id).health > 0x7f;
    let pig = pig_mut(world, id);
    let state = pig.state;
    if is_alive && !matches!(state, Pig::FALLS | 3 | 4) {
        pig.waits_for += 1;
        world.busy = true;
    }
    let pig = pig_mut(world, id);
    if matches!(state, 3..=Pig::LEAVES) {
        pig.waits_for = 0;
    } else if state != Pig::FLEES && pig.waits_for > PATIENCE && (!is_at_play(world, id) || world.stage.state == State::Settles) {
        ailments::run_to_safety(world, id);
    }
    let pig = pig_mut(world, id);
    if matches!(pig.state, Pig::GONE | 3 | 4) {
        return Outside::Allowed;
    }
    if pig.waits_for <= LOST && is_within(world.thing(id), MAP) {
        return Outside::Allowed;
    }
    let thing = world.thing_mut(id);
    let [x, z] = thing.last_seen.map(f32::from);
    (thing.body.place.x, thing.body.place.z) = (x, z);
    if world.battle.training {
        // Nobody is lost in the camp.
        let edge = f32::from(FIELD);
        let place = &mut world.thing_mut(id).body.place;
        (place.x, place.z) = (place.x.clamp(-edge, edge), place.z.clamp(-edge, edge));
        return Outside::Allowed;
    }
    if is_at_play(world, id) {
        world.end_turn();
    }
    hurt::count_loss(world, id);
    count_blown_up(world, id);
    hurt::leave(world, id, End::Bursts);
    pig_mut(world, id).on_ground = false;
    Outside::Lost
}

/// Does what it was told, or gets over what has tired it.
fn obey_or_rest(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    if pig.told == 0 {
        pig.strain = pig.strain.wrapping_sub(1);
    } else {
        obey(world, id);
    }
}

/// The pig at play does not fly out of the field: there it stops in the air.
fn stay_in_field(world: &mut World, id: ThingId) {
    const DEEPEST: i16 = -15000;
    const HIGHEST: i16 = 0x7ffe;
    /// So far back inside.
    const BACK: f32 = 32.0;
    if world.stage.state == State::Settles || pig_mut(world, id).state != Pig::FALLS {
        return;
    }
    let body = &mut world.thing_mut(id).body;
    let place = &mut body.place;
    let mut stops = false;
    for (at, low, high) in [(&mut place.x, -FIELD, FIELD), (&mut place.y, DEEPEST, HIGHEST), (&mut place.z, -FIELD, FIELD)] {
        let is_at = short(*at);
        if is_at < low {
            (*at, stops) = (f32::from(low) + BACK, true);
        } else if is_at > high {
            (*at, stops) = (f32::from(high) - BACK, true);
        }
    }
    if stops {
        body.stop();
    }
}

/// Alive, not in something, and not flying with its jet pack: such a pig feels water and slopes.
fn stands_somewhere(world: &mut World, id: ThingId) -> bool {
    let pig = pig_mut(world, id);
    let is_flying = pig.weapon == JET_PACK && pig.shot.is_some();
    !matches!(pig.state, Pig::DEAD | 3 | 4 | Pig::DIES | Pig::LEAVES) && !is_flying
}

/// Water drowns, and on a wall nobody stands for long. `false`: the pig is lost.
fn stand_or_slide(world: &mut World, id: ThingId) -> bool {
    const HOLDS: i32 = 25;
    /// It has got stuck there.
    const LOST: i32 = 250;
    const LIFT: i16 = 100;
    ailments::feel_water_and_slope(world, id);
    let pig = pig_mut(world, id);
    let (slides_for, state) = (pig.slides_for, pig.state);
    if slides_for > LOST {
        if is_at_play(world, id) {
            world.end_turn();
        }
        let place = world.thing(id).place();
        world.sound_at(0xc, 100, 100, place);
        hurt::count_loss(world, id);
        count_blown_up(world, id);
        hurt::leave(world, id, End::Sinks);
        return false;
    }
    if slides_for > HOLDS && state != Pig::FALLS {
        set_moving(world, id);
        world.thing_mut(id).raise(LIFT);
        slide(world, id);
    }
    true
}

/// What the pig could get into from where it is. Of a vehicle and a building only the nearer one counts.
fn look_what_is_near(world: &mut World, id: ThingId) {
    let thing = world.thing(id);
    let place = thing.place();
    let has_moved = thing.last_seen != [place[0], place[2]];
    if pig_mut(world, id).told == 0 && !has_moved {
        return;
    }
    look_for_vehicle(world, id);
    look_for_building(world, id);
    let pig = pig_mut(world, id);
    if let (Some(vehicle), Some(building)) = (pig.near_vehicle, pig.near_building) {
        let away = |thing: ThingId| distance(place, world.thing(thing).place());
        let is_building_nearer = away(building) < away(vehicle);
        let pig = pig_mut(world, id);
        if is_building_nearer {
            pig.near_vehicle = None;
        } else {
            pig.near_building = None;
        }
    }
}

/// What the pig was told in this step and in the one before.
#[derive(Clone, Copy)]
pub(crate) struct Told {
    pub now: u8,
    pub before: u8,
}

/// The orders are carried out: the next step begins without any.
fn take_orders(world: &mut World, id: ThingId) -> Told {
    let pig = pig_mut(world, id);
    let now = std::mem::take(&mut pig.told);
    let before = std::mem::replace(&mut pig.told_before, now);
    (pig.walked_by, pig.backed_by, pig.turned_by) = (0, 0, 0);
    (pig.jumps, pig.crept_by, pig.waded_by) = (0, 0, 0);
    pig.jumped_ago = pig.jumped_ago.wrapping_add(1);
    Told { now, before }
}

/// Some steps after the key was let go the weapon goes off, but not before the pig has finished what it says.
fn use_weapon_in_time(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    pig.fires_in = pig.fires_in.saturating_sub(1);
    if pig.charges && pig.fires_in == 0 && !pig.speaks {
        carry_out(world, id);
    }
}

/// The mouth moves while it speaks, and it blinks now and then.
fn move_face(world: &mut World, id: ThingId) {
    /// Steps until the mouth moves for the first time.
    const BEGINS: i8 = 3;
    let pig = pig_mut(world, id);
    let look = i32::from(pig.usual_eyes);
    if pig.speaks {
        if pig.mouth_for == -1 {
            pig.mouth_for = BEGINS;
        }
        if pig.mouth_for > 0 {
            pig.mouth_for -= 1;
            if pig.mouth_for == 0 {
                if !pig.blinks {
                    motion::set_eyes(pig, look);
                }
                move_mouth(world, id);
            }
        }
    } else if pig.mouth_for > 0 {
        change_face(world, id);
        let pig = pig_mut(world, id);
        motion::set_mouth(pig, 1);
        pig.mouth_for = -1;
    }
    if !pig_mut(world, id).blinks {
        if world.random.draw() & 0x1f == 0 {
            blink(world, id);
        }
        return;
    }
    let pig = pig_mut(world, id);
    pig.blinks_for = pig.blinks_for.wrapping_sub(1);
    if pig.blinks_for == 0 {
        pig.blinks = false;
        if pig.speaks {
            motion::set_eyes(pig, look);
        } else {
            change_face(world, id);
        }
    }
}

/// A pig that is not in anything: stands, walks, falls or uses its weapon. Only the first of all that goes on with it counts.
fn on_its_own(world: &mut World, id: ThingId, told: Told) {
    let pig = pig_mut(world, id);
    if pig.keeps_firing {
        return throws::keep_firing(world, id);
    }
    if pig.is_firing {
        return go_on_with_weapon(world, id);
    }
    if matches!(pig.trunk_act.movement, Some(0xc..=0x12)) {
        return movements::draw(world, id);
    }
    let has_orders = told.now != 0;
    let pig = pig_mut(world, id);
    let leap = pig.leap;
    match () {
        _ if leap.takes_off => movements::crouch(world, id),
        _ if leap.rises => movements::rise(world, id),
        _ if leap.lands => movements::land(world, id, has_orders),
        _ if pig.tumbles => movements::tumble(world, id),
        _ if pig.is_carried => movements::get_on_its_feet(world, id, has_orders),
        _ if pig.opens_chute => movements::open_chute(world, id),
        _ if pig.floats => movements::float_down(world, id),
        _ if pig.comes_down => movements::land_from_chute(world, id, has_orders),
        _ if pig.folds_chute => movements::fold_chute(world, id),
        _ if pig.greets => greet(world, id),
        _ => on_its_feet(world, id, told),
    }
}

fn aboard(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    if pig.keeps_firing {
        throws::keep_firing(world, id);
    } else if pig.is_firing {
        go_on_with_weapon(world, id);
    }
}

/// Turns to the pig at play and salutes it, once, if it is one of its own side. To the others it only turns.
fn greet(world: &mut World, id: ThingId) {
    const TURN: i32 = 0x20;
    const NEARLY: i32 = 0x80;
    /// The gesture and its movement.
    const SALUTE: i32 = 9;
    const SALUTES: usize = 0x36;
    let Some(shown) = world.battle.player.pig else { return };
    let [heading, _] = crate::angles::heading_and_rise(world.thing(id).place(), world.thing(shown).place());
    let turn_left = crate::blows::turn_between(world.thing(id).angles()[1], heading);
    if turn_left.abs() >= NEARLY {
        if pig_mut(world, id).greeting != 1 {
            turn(world, id, if turn_left < 1 { -TURN } else { TURN });
            pig_mut(world, id).greeting = 0;
        }
        if pig_mut(world, id).greeting < 1 {
            return;
        }
    }
    let is_welcome = {
        let inside = crate::pig::shell(world, shown);
        let shown = pig_mut(world, shown);
        let (owner, state) = (shown.owner, shown.state);
        // Nobody salutes a tank.
        let is_armed = state == Pig::ABOARD[0] && inside.is_some_and(|shell| !carries_pigs(world, shell));
        pig_mut(world, id).owner == owner && !is_armed
    };
    let pig = pig_mut(world, id);
    if is_welcome && !pig.has_greeted {
        if pig.act.movement != Some(SALUTES) {
            motion::gesture(world, id, SALUTE);
            pig_mut(world, id).greeting = 1;
            return;
        }
        if movements::go_on(world, id) == Progress::Over {
            let pig = pig_mut(world, id);
            (pig.has_greeted, pig.greeting) = (true, 2);
            idle(world, id);
        }
        return;
    }
    if !pig.act.movement.is_some_and(can_be_broken_off) {
        idle(world, id);
        pig_mut(world, id).greeting = 1;
        return;
    }
    let progress = movements::go_on(world, id);
    if progress != Progress::GoesOn {
        let pig = pig_mut(world, id);
        pig.greeting = pig.greeting.wrapping_add(1);
    }
    if progress == Progress::Over {
        idle(world, id);
    }
}

/// A vehicle that carries pigs as others carry shells.
fn carries_pigs(world: &World, id: ThingId) -> bool {
    matches!(&world.thing(id).kind, Kind::Vehicle(vehicle) if matches!(vehicle.sort, 0 | 4))
}
