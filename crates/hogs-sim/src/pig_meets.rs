//! What happens to a pig that meets something: it lands, bumps, slides, swims, is run over, shot, gassed or healed.

use crate::ammunition::{self, Contact, Launch, Touch};
use crate::angles::heading_and_rise;
use crate::clouds::Known;
use crate::blows::{shake, squeal};
use crate::contact::slope;
use crate::hurt::{self, By, End};
use crate::jumping::{get_up, land, land_with_chute, lose_chute, splash, splash_with_chute};
use crate::makers::set_firmness;
use crate::room::half_height;
use crate::math::whole;
use crate::motion::{self, movement, Act};
use crate::pickup::damage_from;
use crate::pickup::Sort;
use crate::pig::{self, pig_mut, Ailments, Load, Pig};
use crate::scenery;
use crate::throws::{heal_up_to, needs};
use crate::thing::{set_moving, set_resting, Kind};
use crate::use_weapon::{begin_use, go_on, wait_for_movement};
use crate::vehicle;
use crate::waves::Waves;
use crate::weapons;
use crate::world::{ThingId, View, Wish, World};

/// Grip and bounce, in 4096ths, of a pig that has tumbled for long: it holds on better with every bump and springs back less.
const TIRED: [i16; 2] = [0xd99, 0xcc];
/// On a wall it is the other way round.
pub(crate) const SLIPPERY: [i16; 2] = [0x266, 0xd99];
const GRIP_CHANGE: i16 = 0x15e;
const BOUNCE_CHANGE: i16 = 0x199;

const JET_PACK: i32 = 0x32;
/// The movement of a pig that rolls over the ground.
const ROLL: usize = 0x27;
/// Coughs in gas.
const COUGH: usize = 0x25;

/// The speed that throws a pig off somebody it fell on, upwards at an angle in the game's steps.
const OFF: (u32, i32) = (0x40, 0x200);
/// What the one below feels.
const STEPPED_ON: i32 = 1 << 7;

/// Kinds of ground that may be water.
fn is_soft(kind: u8) -> bool {
    matches!(kind, 4 | 11)
}

/// A pig meets the ground.
pub fn ground(world: &mut World, id: ThingId, contact: Contact) {
    let pig = pig_mut(world, id);
    (pig.touches_ground, pig.on_ground) = (true, true);
    let [x, _, z] = world.thing(id).place();
    let tile = world.ground.tile(x, z);
    let is_wall = world.ground.is_wall(x, z);
    if tile.mine.is_some() && step_on_mine(world, id, x, z) {
        return;
    }
    let is_water = |world: &World| {
        let [x, _, z] = world.thing(id).place();
        is_soft(tile.kind) && world.is_water(x, z)
    };
    let pig = pig_mut(world, id);
    if pig.leap.rises {
        /// Before that it still touches the ground it jumps from.
        const OFF_THE_GROUND: i32 = 2;
        if pig.leap.steps > OFF_THE_GROUND {
            if is_water(world) { splash(world, id) } else { land(world, id) }
        }
        return;
    }
    if !pig.tumbles && !pig.opens_chute {
        if pig.floats {
            if is_water(world) {
                splash_with_chute(world, id);
                go_on_with_jet_pack(world, id);
            } else {
                land_with_chute(world, id);
            }
        }
        return;
    }
    pig.spins /= 2;
    if contact.sort != Touch::Hits && !is_soft(tile.kind) {
        hard_hit(world, id, contact, 200);
    }
    if pig_mut(world, id).opens_chute {
        lose_chute(world, id);
        motion::fall(world, id);
    }
    bump(world, id, true, strength(contact), contact.sort);
    tire(world, id, is_wall);
}

/// The game keeps 16 bits of the force.
fn strength(contact: Contact) -> u16 {
    whole(contact.force) as u16
}

/// A mine goes off under the pig. Whether that is its end.
fn step_on_mine(world: &mut World, id: ThingId, x: i16, z: i16) -> bool {
    const SORTS: [usize; 2] = [0x28, 0x29];
    let middle = |v: i16| ((i32::from(v) + 0x4000) / 0x200 * 0x200 - 0x3f00) as i16;
    let (x, z) = (middle(x), middle(z));
    let place = [x, world.ground.height(x, z) as i16, z];
    let loud = |world: &mut World, number| {
        world.wish(Wish::Sound { number, volume: 100, pan: 0, pitch: 100, place: Some(place), sort: 2 });
    };
    loud(world, 0x28);
    let left = world.thing(id).health.wrapping_sub(pig_mut(world, id).pain);
    if left < 0x80 && !world.battle.training {
        world.ground.tile_mut(x, z).mine = None;
        if world.battle.player.pig == Some(id) {
            world.end_turn();
        }
        loud(world, 0xc);
        hurt::count_loss(world, id);
        let is_own = hurt::is_own(world, id);
        world.battle.blown_up[0] += 1;
        world.battle.blown_up[1 + usize::from(is_own)] += 1;
        hurt::leave(world, id, End::Bursts);
        return true;
    }
    let is_big = world.ground.tile(x, z).mine == Some(true);
    let launch = Launch { sort: SORTS[usize::from(is_big)], owner: None, life: 0, place, rise: 0, heading: 0, strength: 0 };
    let mine = ammunition::create(world, launch);
    world.ground.tile_mut(x, z).mine = None;
    ammunition::set_target(world, mine, place);
    false
}

/// Whether one can stand on what was met: it lies still, and is not too steep.
fn holds(world: &World, other: ThingId, contact: Contact) -> bool {
    const STEEP: f32 = 0.65;
    // What is no number counts as steep.
    !world.thing(other).body.moving && contact.normal.y >= STEEP
}

/// Crates that a pig takes with it are no ground to land on. Those it has no room for are, and so are drums.
fn is_taken(world: &mut World, id: ThingId, other: ThingId) -> bool {
    let kinds = pig_mut(world, id).load.0.len();
    let Kind::Pickup(pickup) = &world.thing(other).kind else { return false };
    (kinds < Load::ROOM || matches!(pickup.sort, Sort::Health | Sort::Medal)) && !pickup.sort.is_drum()
}

/// A pig meets a thing.
pub fn thing(world: &mut World, id: ThingId, other: ThingId, contact: Contact) {
    pig_mut(world, id).touches_ground = false;
    let known = Known::new(world, other);
    let is = |world: &World, kinds: fn(&Kind) -> bool| kinds(&world.thing(other).kind);
    let is_pig = is(world, |kind| matches!(kind, Kind::Pig(_)));
    let is_pickup = is(world, |kind| matches!(kind, Kind::Pickup(_)));
    let is_shot = is(world, |kind| matches!(kind, Kind::Ammunition(_)));
    // Some things are only a place and cannot be pushed.
    let has_weight = world.thing(other).body.mass != 0.0;
    if pig_mut(world, id).state == Pig::FLEES && has_weight && !is_shot {
        return push_aside(world, id, other);
    }
    let pig = pig_mut(world, id);
    if pig.leap.rises {
        /// Late enough to land.
        const LATE: i32 = 3;
        (pig.leap.push, pig.leap.steps) = (0, LATE);
        if holds(world, other, contact) && !is_taken(world, id, other) {
            land(world, id);
            if is_pig {
                spring_off(world, id, other);
            }
        }
    } else if pig.floats {
        if holds(world, other, contact) && !is_taken(world, id, other) {
            land_with_chute(world, id);
            if is_pig {
                slip_off(world, id, other);
            }
        } else if !is_pickup {
            lose_chute(world, id);
            motion::fall(world, id);
        }
    } else if pig.tumbles {
        tumble_against(world, id, other, contact);
    } else if pig.opens_chute {
        lose_chute(world, id);
        motion::fall(world, id);
    }
    // The dust of a landing may have taken the place of what was met.
    let Some(other) = known.now(world) else { return };
    match world.thing(other).kind {
        Kind::Vehicle(_) => meet_vehicle(world, id, other, contact),
        Kind::Scenery(_) => meet_scenery(world, id, other, contact),
        Kind::Ammunition(_) => meet_ammunition(world, id, other, contact),
        Kind::Effect(effect) => meet_effect(world, id, other, effect.number),
        _ => {}
    }
}

/// A pig that runs out of the water throws all out of its way.
fn push_aside(world: &mut World, id: ThingId, other: ThingId) {
    set_moving(world, other);
    let [heading, _] = heading_and_rise(world.thing(id).place(), world.thing(other).place());
    world.thing_mut(other).throw(OFF.0, OFF.1, heading);
    world.hurt(other, STEPPED_ON);
}

/// Off the back of another pig, looking where it flies.
fn spring_off(world: &mut World, id: ThingId, other: ThingId) {
    let looks = world.thing(id).angles()[1];
    let heading = (looks + (world.random.draw() & 0xff)) & 0xfff;
    let thing = world.thing_mut(id);
    thing.throw(OFF.0, OFF.1, heading);
    thing.set_angles([0, heading, 0]);
    motion::fall(world, id);
    world.hurt(other, STEPPED_ON);
}

/// The same for one that came down on its parachute: with its weapon in hand, and in any direction.
fn slip_off(world: &mut World, id: ThingId, other: ThingId) {
    let pig = pig_mut(world, id);
    if pig.has_drawn {
        let weapon = pig.weapon;
        pig.holds = weapons::hold(weapon).model;
        if weapon == JET_PACK {
            pig.chute = Pig::ROCKET_PACK;
        }
        if pig.can_aim && !pig::is_aimed_without_arms(weapon) {
            pig::aim(world, id, 0);
        }
    }
    let heading = world.random.draw() & 0xfff;
    world.thing_mut(id).throw(OFF.0, OFF.1, heading);
    motion::fall(world, id);
    world.hurt(other, STEPPED_ON);
}

fn tumble_against(world: &mut World, id: ThingId, other: ThingId, contact: Contact) {
    pig_mut(world, id).spins /= 2;
    let is_nothing_hard = matches!(world.thing(other).kind, Kind::Ammunition(_) | Kind::Fish(_) | Kind::Effect(_));
    if contact.sort != Touch::Hits && !is_nothing_hard {
        hard_hit(world, id, contact, 250);
    }
    tire(world, id, false);
    if !holds(world, other, contact) || is_taken(world, id, other) {
        return;
    }
    let is_pig = matches!(world.thing(other).kind, Kind::Pig(_));
    bump(world, id, false, strength(contact), contact.sort);
    let pig = pig_mut(world, id);
    if is_pig && pig.is_carried {
        pig.is_carried = false;
        spring_off(world, id, other);
    }
}

/// Every bump changes how a pig that tumbles holds on and springs back.
pub(crate) fn tire(world: &mut World, id: ThingId, on_wall: bool) {
    let [mut grip, mut bounce] = pig_mut(world, id).firmness.map(|v| v as i16);
    let more = |v: i16, by: i16, most: i16| if v <= most { v.wrapping_add(by).min(most) } else { v };
    let less = |v: i16, by: i16, least: i16| if v >= least { v.wrapping_sub(by).max(least) } else { v };
    if on_wall {
        (grip, bounce) = (less(grip, GRIP_CHANGE, SLIPPERY[0]), more(bounce, BOUNCE_CHANGE, SLIPPERY[1]));
    } else {
        (grip, bounce) = (more(grip, GRIP_CHANGE, TIRED[0]), less(bounce, BOUNCE_CHANGE, TIRED[1]));
    }
    set_firmness(world, id, [grip as u16, bounce as u16]);
}

/// Hard enough to hurt.
fn hard_hit(world: &mut World, id: ThingId, contact: Contact, limit: u16) {
    /// One point for so much.
    const PER_POINT: i32 = 50;
    if strength(contact) <= limit {
        return;
    }
    // Not the force itself counts: every fall beyond the limit costs the same.
    let damage = ((i32::from(limit) / PER_POINT) << 7) / 0x7f * 0x7f;
    world.wish(Wish::SoundFrom { number: 0x47, volume: 90, pitch: 100, thing: id });
    hurt::pig(world, id, damage, By::Fall);
}

/// A pig that tumbles touches something: it rolls on, springs off again, or gets up if there was no force in it.
fn bump(world: &mut World, id: ThingId, on_ground: bool, strength: u16, touch: Touch) {
    /// Force from which a bump is heard. With less the tumble is over.
    const HEARD: u16 = 25;
    /// Raises dust, wears the pig out, and lets it jump over water like a flat stone.
    const DUSTY: u16 = 75;
    const TIRES: u16 = 70;
    const SKIPS: u16 = 120;
    /// Slides down a wall with less.
    const SLIDES_BELOW: u16 = 50;
    /// Steps that are quiet after a bump.
    const QUIET: u8 = 2;
    let mut place = world.thing(id).place();
    let is_wall = |world: &World| {
        let [x, _, z] = world.thing(id).place();
        on_ground && world.ground.is_wall(x, z)
    };
    if on_ground && is_soft(world.ground.tile(place[0], place[2]).kind) && world.is_water(place[0], place[2]) {
        if touch == Touch::Rests || strength < SKIPS {
            squeal(world, id, 60, 100);
            return get_up(world, id, true);
        }
        world.burst(0xe, place, 1000, 1, 2);
        world.sound_at(0x12, 60, 100, place);
        roll(world, id);
        ammunition::push(world.thing_mut(id), u32::from(strength / 5), 0x400, 0);
        return;
    }
    if strength < SLIDES_BELOW && is_wall(world) {
        slide(world, id);
    }
    let is_loud = pig_mut(world, id).quiet_for > QUIET;
    if strength > DUSTY && is_loud {
        place = feet(world, id);
        dust(world, place);
    }
    if strength > HEARD && is_loud {
        let pitch = (world.random.draw() & 0x3f) as u8 + 100;
        world.sound_at(0x1e, (strength / 10).min(60) as i16, pitch, place);
        if on_ground {
            tread(world, id, Foot::Body, 40, false, false);
        }
        pig_mut(world, id).quiet_for = 0;
    }
    if strength < HEARD && !is_wall(world) {
        return get_up(world, id, on_ground);
    }
    let bounce = pig_mut(world, id).firmness[1] as i16;
    if bounce > TIRED[1] && on_ground {
        let (heading, rise) = if is_wall(world) {
            let heading = world.random.draw() & 0xfff;
            (heading, 0x400 - (world.random.draw() & 0xf))
        } else {
            (0, 0x400)
        };
        let speed = i32::from(strength >> 3) * i32::from(bounce) / 4096;
        ammunition::push(world.thing_mut(id), speed as u32, rise, heading);
    }
    roll(world, id);
    if strength > TIRES {
        let pig = pig_mut(world, id);
        pig.strain = pig.strain.wrapping_add(60);
    }
}

fn roll(world: &mut World, id: ThingId) {
    if pig_mut(world, id).act.movement != Some(ROLL) {
        motion::start_legs(world, id, Act::endless(ROLL));
    }
}

/// The ground is too steep to stand on: the pig slides down.
pub(crate) fn slide(world: &mut World, id: ThingId) {
    /// The original has several numbers of steps in a radian; this one goes with the slope.
    const STEPS: f64 = 651.898_646_923_035_9;
    const SPEED: u32 = 0x20;
    /// A little hop off the ground, nearly straight up.
    const HOP: i32 = 950;
    let [x, _, z] = world.thing(id).place();
    let out = slope(&world.ground, x, z);
    let angle = (f64::from(-out.z).angle_over(f64::from(out.x)) * STEPS) as f32;
    let heading = -(whole(angle) as i32) & 0xfff;
    let thing = world.thing_mut(id);
    thing.throw(SPEED, 0, heading);
    ammunition::push(thing, SPEED, HOP, 0);
    motion::fall(world, id);
    let pig = pig_mut(world, id);
    pig.slides_for = 1;
    if pig.ailments.shows_for > 0 && pig.ailments.ends {
        pig.looks = heading;
    }
    world.wish(Wish::SoundFrom { number: 0x54, volume: 100, pitch: 100, thing: id });
}

/// A pig that flew into the water with its jet pack has used its turn's weapon.
fn go_on_with_jet_pack(world: &mut World, id: ThingId) {
    if pig_mut(world, id).weapon == JET_PACK && !world.stage.shows_shot {
        world.stage.waits_to_settle = false;
        // The shot is not to be shown, so there is always something to go on with.
        go_on(world);
    }
}

/// The place below the middle of a pig, at the bottom of its box.
fn feet(world: &World, id: ThingId) -> [i16; 3] {
    let [x, y, z] = world.thing(id).place();
    [x, y.wrapping_sub(half_height(world, id)), z]
}

fn dust(world: &mut World, place: [i16; 3]) {
    world.wish(Wish::Puff { number: 0x1e, on: None, offset: place, rise: 0, heading: 0, mark: true });
}

/// What of a pig comes down on the ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foot {
    /// All of it.
    Body,
    Left,
    Right,
}

/// A step or a landing: what the ground sounds like, the dust it gives and the print that stays. `shakes`: the pad does it, too.
/// `forward`: the dust goes on with the pig and not back, and nothing rattles.
pub fn tread(world: &mut World, id: ThingId, foot: Foot, volume: i16, shakes: bool, forward: bool) {
    /// Goes on its trotters without a sound; not settled what this movement is.
    const SILENT: usize = 4;
    const USUAL: i16 = 45;
    const RATTLE: i32 = 0x15;
    let is_at_play = world.battle.player.pig == Some(id);
    let pig = pig_mut(world, id);
    let (on_ground, movement) = (pig.on_ground, pig.act.movement);
    if !is_at_play && movement == Some(SILENT) {
        return;
    }
    let [x, _, z] = world.thing(id).place();
    let kind = if on_ground { world.ground.tile(x, z).kind } else { u8::MAX };
    // Sound, pattern of the pad, cloud.
    let (sound, pattern, cloud) = match kind {
        0 => (0xe, 0xc, 0x2a),
        1 => (0xe, 0xc, 0x28),
        2 => (0x11, 0xb, 0x2d),
        3 => (0x1a, 0xb, 0x2d),
        4 => (0x19, 0xd, 0x27),
        7 => (0x15, 0xd, 0x29),
        8 => (0xf, 0xb, 0x2b),
        9 => (0x16, 0xd, 0x2b),
        10 => (0x19, 0xd, 0x2a),
        11 => (0x10, 0xd, 0x2c),
        _ => (0x17, 0xb, 0x2d),
    };
    let volume = if volume == -1 { USUAL } else { volume };
    let looks = world.thing(id).angles()[1];
    let swims = matches!(movement, Some(movement::SWIM | movement::SWIM_ALONE | movement::DROWN));
    let (place, pitch) = match foot {
        Foot::Body => (feet(world, id), 100),
        Foot::Left | Foot::Right => {
            let (bone, pitch) = if foot == Foot::Left { (0xb, 0x5c) } else { (0xe, 0x6c) };
            let place = pig_mut(world, id).stance.bones[bone].point([0; 3]);
            if !swims {
                world.wish(Wish::Footprint { place: [place[0], place[2]], heading: looks });
            }
            (place, pitch)
        }
    };
    let quieter = volume.wrapping_sub((world.random.draw() & 0xf) as i16);
    world.sound_at(sound, quieter, pitch, place);
    if !forward {
        let quieter = volume.wrapping_sub((world.random.draw() & 0xf) as i16);
        world.sound_at(RATTLE, quieter, pitch, place);
    }
    let back = if forward { 0 } else { 0x800 };
    world.wish(Wish::Puff { number: cloud, on: None, offset: place, rise: 900, heading: ((back + looks) & 0xfff) as i16, mark: true });
    if is_at_play && shakes {
        shake(world, id, pattern);
    }
}

/// A vehicle that the pig at play drives. It takes its own along if it can, and runs over all others.
fn meet_vehicle(world: &mut World, id: ThingId, other: ThingId, contact: Contact) {
    let Some(driver) = world.battle.player.pig.filter(|&driver| driver != id) else { return };
    let seat = pig_mut(world, driver);
    if seat.state != Pig::ABOARD[0] || seat.inside != Some(other) {
        return;
    }
    let owner = seat.owner;
    let vehicle = vehicle::vehicle_mut(world, other);
    // It stands still.
    if vehicle.gun.told == 0 {
        return;
    }
    let takes_pigs = matches!(vehicle.sort, 0 | 4);
    if !(0..=4).contains(&vehicle.sort) {
        return;
    }
    let health = world.thing(id).health;
    let pig = pig_mut(world, id);
    let is_fit = (0..Pig::DIES).contains(&pig.state) && health.wrapping_sub(pig.pain) > 0x7f;
    if takes_pigs && pig.owner == owner && is_fit {
        climb_in(world, id, other);
        pig_mut(world, driver).has_finished = false;
        wait_for_movement(world);
    } else {
        run_over(world, id, contact);
    }
}

fn climb_in(world: &mut World, id: ThingId, vehicle: ThingId) {
    if pig_mut(world, id).is_disguised {
        scenery::undisguise(world, id);
    }
    pig_mut(world, id).near_vehicle = Some(vehicle);
    world.thing_mut(id).body.stop();
    set_resting(world, id);
    if pig_mut(world, id).tumbles {
        world.thing_mut(id).body.settles = true;
        let pig = pig_mut(world, id);
        (pig.tumbles, pig.is_carried, pig.state, pig.slides_for) = (false, false, 0, 0);
    }
    let pig = pig_mut(world, id);
    (pig.leap.rises, pig.leap.lands) = (false, false);
    (pig.greets, pig.has_greeted) = (false, false);
    (pig.told, pig.state, pig.waits_for) = (0, 0, 0);
    pig::take_weapon(world, id, weapons::LEAVE_VEHICLE);
    begin_use(world, id, 0);
}

fn run_over(world: &mut World, id: ThingId, contact: Contact) {
    const DAMAGE: i32 = 20 << 7;
    if pig_mut(world, id).is_disguised {
        scenery::undisguise(world, id);
    }
    let heading = away_from(world, id, contact);
    world.hurt(id, DAMAGE);
    set_moving(world, id);
    let thing = world.thing_mut(id);
    thing.body.stop();
    thing.throw(0x78, 0x200, heading);
    motion::fall(world, id);
    world.end_turn();
    squeal(world, id, 70, 100);
}

/// The direction from where it was hit to its middle.
fn away_from(world: &World, id: ThingId, contact: Contact) -> i32 {
    heading_and_rise(contact.place.whole(), world.thing(id).place())[0]
}

/// Sails, wheels, swings and lifts throw a pig off.
fn meet_scenery(world: &mut World, id: ThingId, other: ThingId, contact: Contact) {
    let sort = world.thing(other).number - scenery::sort::FIRST;
    if matches!(sort, 0x33 | 0x34 | 0x37 | 0x38 | 0x3a | 0x3c | 0x3d | 0x3f) {
        let heading = away_from(world, id, contact);
        world.thing_mut(id).throw(OFF.0, OFF.1, heading);
    }
}

/// Bits of [`Pig::gases`]: each gas hurts a pig only once in the use of a weapon.
mod met {
    pub const STUNNING: u8 = 2;
    pub const MADDENING: u8 = 4;
    pub const POISON: u8 = 8;
}

/// The least time a pig that was hurt waits before it dies, so that the camera is there. Counted without a sign.
fn dies_not_before(pig: &mut Pig, steps: u16) {
    if (pig.dies_in as u16) < steps {
        pig.dies_in = steps as i16;
    }
}

fn meet_ammunition(world: &mut World, id: ThingId, other: ThingId, contact: Contact) {
    const SHRAPNEL: std::ops::RangeInclusive<usize> = 0x15..=0x16;
    const POISONED: usize = 0x16;
    /// Sent off upwards, and a little above the ground first.
    const LIFT: i16 = 50;
    const RISE: i32 = 900;
    let sort = ammunition::sort_of(world, other);
    if !SHRAPNEL.contains(&sort) {
        return meet_shot(world, id, other, contact.place.whole());
    }
    world.hurt(id, ammunition::damage(sort));
    let pig = pig_mut(world, id);
    if sort == POISONED {
        pig.gases |= met::POISON;
        pig.ailments.sorts |= Ailments::POISONED;
    }
    dies_not_before(pig, 125);
    let is_away = matches!(pig.state, Pig::FALLS | Pig::DIES | Pig::LEAVES | Pig::GONE) || pig.keeps_firing;
    if !is_away {
        if !world.thing(id).body.moving {
            squeal(world, id, 100, 100);
        }
        let heading = away_from(world, id, contact);
        set_moving(world, id);
        let thing = world.thing_mut(id);
        thing.raise(LIFT);
        thing.throw(0x60, RISE, heading);
        motion::fall(world, id);
        pig_mut(world, id).slides_for = 0;
    }
    world.thing_mut(other).gone = true;
}

/// A bullet or dart hits the pig at a place.
pub fn meet_shot(world: &mut World, id: ThingId, shot: ThingId, place: [i16; 3]) {
    const HEALING_DART: usize = 0x24;
    const STUNNING_DART: usize = 0x36;
    const HEALING: i32 = 40 << 7;
    /// Of what comes in rows the first one hurts for so many, and then every one after this many.
    const PELLETS: u8 = 5;
    crate::firing::pose_now(world, id);
    let Kind::Ammunition(bullet) = &world.thing(shot).kind else { return };
    let (sort, rise, heading) = (bullet.sort, bullet.rise, bullet.heading);
    // Flames burn it for some time.
    let is_flame = matches!(sort, 0x17 | 0x2d);
    let comes_in_rows = is_flame || matches!(sort, 0x10..=0x13 | 0x2c);
    if !comes_in_rows && !matches!(sort, 0xc..=0xf | HEALING_DART | STUNNING_DART) {
        return;
    }
    let pig = pig_mut(world, id);
    if is_flame {
        dies_not_before(pig, 125);
    }
    if sort == HEALING_DART {
        heal_up_to(world, id, HEALING);
    } else {
        let before = pig.pellets;
        let times = if comes_in_rows { PELLETS } else { 1 };
        let damage = ammunition::damage(sort);
        let tire = |world: &mut World, damage: i32| {
            let pig = pig_mut(world, id);
            pig.strain = pig.strain.wrapping_add(damage.wrapping_mul(2));
        };
        if before == 0 {
            let damage = damage * i32::from(times);
            world.hurt(id, damage);
            tire(world, damage);
            let number = (world.random.draw() & 1) + 0x59;
            world.sound_at(number, 100, 100, place);
        } else if times <= before {
            world.hurt(id, damage);
            tire(world, damage);
        }
        // The many pellets of a shotgun are heard once.
        if !matches!(sort, 0x12 | 0x13) || before == 0 {
            world.sound_at(0x57, 100, 100, place);
            // A pitch next to nothing, from a slip in the original.
            let pitch = (world.random.draw() as u8).wrapping_add(1) & 7;
            world.sound_at(0x1c, 100, pitch, place);
        }
        let turn = world.battle.turn;
        let pig = pig_mut(world, id);
        if sort == STUNNING_DART {
            stun(&mut pig.ailments, turn);
        }
        pig.pellets = pig.pellets.wrapping_add(1);
    }
    world.look_at(Some(id));
    if matches!(sort, 0xc..=0xf | 0x12 | HEALING_DART | STUNNING_DART) {
        world.view(View::Portrait, true);
    } else if !world.camera.follows_pig {
        world.view(View::Pig, false);
    }
    shake(world, id, 0x12);
    if pig_mut(world, id).state != Pig::GONE {
        throw_back(world, id, if sort == 0x12 { 6 } else { 48 }, rise, heading);
    }
}

/// Goes the way the bullet went.
fn throw_back(world: &mut World, id: ThingId, speed: u32, rise: i32, heading: i32) {
    ammunition::push(world.thing_mut(id), speed, rise, heading);
    if !pig_mut(world, id).tumbles {
        motion::fall(world, id);
        motion::start_legs(world, id, Act::endless(ROLL));
    }
    let eyes = world.random.below(5);
    motion::set_eyes(pig_mut(world, id), eyes);
    let mouth = world.random.below(3) + 2;
    motion::set_mouth(pig_mut(world, id), mouth);
}

fn stun(ailments: &mut Ailments, turn: i32) {
    ailments.sorts |= Ailments::STUNNED;
    (ailments.stunned_turns, ailments.stunned_since) = (0, turn);
}

/// Clouds of gas, bursts and what heals: they work by their nearness.
fn meet_effect(world: &mut World, id: ThingId, other: ThingId, number: i32) {
    const HEALING: i32 = 0x60;
    const STUNNING: i32 = 0x5d;
    const MADDENING: i32 = 0x5f;
    const POISON: i32 = 0x5e;
    if !(0x41..=0x63).contains(&number) {
        return;
    }
    match number {
        HEALING => {
            let (missing, is_ill) = needs(world, id);
            if missing > 0 || is_ill {
                let health = damage_from(world, other, id).min(missing);
                // In whole points.
                pig::heal(world, id, health / 0x80 * 0x80);
            }
        }
        STUNNING => {
            if smells_first(world, id, met::STUNNING) {
                world.hurt(id, 20 << 7);
                note_gas(world, id, met::STUNNING);
                cough(world, id);
            }
            let turn = world.battle.turn;
            stun(&mut pig_mut(world, id).ailments, turn);
        }
        MADDENING => {
            undisguise(world, id);
            if smells_first(world, id, met::MADDENING) {
                world.hurt(id, 15 << 7);
                note_gas(world, id, met::MADDENING);
                squeal(world, id, 70, 100);
            }
            let ailments = &mut pig_mut(world, id).ailments;
            ailments.shows_for = 250;
            ailments.sorts |= Ailments::MAD;
        }
        POISON => {
            if smells_first(world, id, met::POISON) {
                if damage_from(world, other, id) > 0 {
                    world.hurt(id, 15 << 7);
                }
                note_gas(world, id, met::POISON);
                cough(world, id);
            }
            pig_mut(world, id).ailments.sorts |= Ailments::POISONED;
        }
        _ => meet_burst(world, id, other),
    }
    let pig = pig_mut(world, id);
    if pig.state == Pig::LEAVES {
        pig.state = Pig::DIES;
    }
}

fn undisguise(world: &mut World, id: ThingId) {
    if pig_mut(world, id).is_disguised {
        scenery::undisguise(world, id);
    }
}

fn smells_first(world: &mut World, id: ThingId, gas: u8) -> bool {
    pig_mut(world, id).gases & gas == 0
}

fn note_gas(world: &mut World, id: ThingId, gas: u8) {
    pig_mut(world, id).gases |= gas;
}

fn cough(world: &mut World, id: ThingId) {
    motion::start_legs(world, id, Act::once(COUGH));
    squeal(world, id, 70, 100);
}

fn meet_burst(world: &mut World, id: ThingId, burst: ThingId) {
    undisguise(world, id);
    let points = damage_from(world, burst, id) / 0x80;
    let damage = points * 0x80;
    world.hurt(id, damage);
    let pig = pig_mut(world, id);
    pig.strain = pig.strain.wrapping_add(points * 0x100);
    // The hardest hits are watched longest.
    let wait = points * 25 / 30;
    if i32::from(pig.dies_in as u16) < wait {
        pig.dies_in = wait as i16;
    }
    // The original compares 128ths with points here, so that nearly every burst counts as a heavy one.
    let pattern = if damage < 20 { 8 } else if damage < 40 { 9 } else { 10 };
    shake(world, id, pattern);
    if pig_mut(world, id).state != Pig::GONE {
        squeal(world, id, 70, 100);
    }
}
