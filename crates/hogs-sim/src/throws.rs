//! Weapons that are neither fired nor thrown: mines and charges that are laid down, healing hands, the thief's fingers, the
//! disguise, and the two ways of blowing oneself up. And weapons that go on firing by themselves.

use crate::ammunition::{self, Launch};
use crate::blows::turn_between;
use crate::faults::Fault;
use crate::firing::{self, pose_now, ARM, PALM};
use crate::pig::{self, pig_mut, Item, Load, Pig};
use crate::motion::{self, Act};
use crate::planes::call_plane;
use crate::scenery;
use crate::thing::set_resting;
use crate::{vehicle, weapons};
use crate::world::{Text, ThingId, View, Wish, World};

mod weapon {
    pub const MINES: std::ops::RangeInclusive<i32> = 0x23..=0x24;
    /// A charge with a fuse, and the large one.
    pub const TNT: i32 = 0x25;
    pub const LARGE_TNT: i32 = 0x26;
    pub const KAMIKAZE: i32 = 0x33;
    pub const HEALING_HANDS: i32 = 0x34;
    pub const HEALS_ITSELF: i32 = 0x35;
    pub const THIEF: i32 = 0x36;
    pub const DISGUISE: i32 = 0x37;
    pub const SHOCK_WAVE: i32 = 0x38;

    pub const RIFLE_BURST: i32 = 8;
    pub const MACHINE_GUNS: [i32; 2] = [9, 10];
    pub const FLAMES: i32 = 0xe;
    /// The same two as part of a vehicle or building.
    pub const FIXED_GUN: i32 = 0x2d;
    pub const FIXED_FLAMES: i32 = 0x2e;
    pub const ROCKET_PACK: i32 = 0x32;
    /// Dropped from a plane.
    pub const PLANES: [i32; 2] = [0x3a, 0x3b];
}

/// The most the healing weapons give, in 128ths of what the player sees.
const HEALING: i32 = 50 << 7;

/// The weapons that do not leave a barrel or a hand. Some numbers do nothing.
pub(crate) fn use_other(world: &mut World, id: ThingId, weapon: i32) {
    pose_now(world, id);
    let after = crate::use_weapon::aftermath(weapon);
    if !after.shows_shot && after.flight == 0 {
        world.battle.waits_for_fall = false;
    }
    match weapon {
        _ if weapon::MINES.contains(&weapon) => lay_mine(world, id, weapon),
        weapon::TNT | weapon::LARGE_TNT => lay_charge(world, id, weapon),
        0x27..=0x31 => fire_built_in(world, id, weapon),
        weapon::ROCKET_PACK => launch_itself(world, id),
        weapon::KAMIKAZE => blow_itself_up(world, id),
        weapon::HEALING_HANDS => lay_on_hands(world, id),
        weapon::HEALS_ITSELF => heal_itself(world, id),
        weapon::THIEF => pick_pocket(world, id),
        weapon::DISGUISE => scenery::disguise(world, id),
        weapons::LEAVE_VEHICLE | weapons::LEAVE_BUILDING => {
            let aboard = Pig::ABOARD[usize::from(weapon == weapons::LEAVE_BUILDING)];
            if pig_mut(world, id).state == aboard { vehicle::get_out(world, id) } else { vehicle::get_in(world, id, aboard) }
        }
        _ if weapon::PLANES.contains(&weapon) => {
            const BIG_PLANE: i32 = 5;
            call_plane(world, id, BIG_PLANE, if weapon == weapon::PLANES[0] { 1 } else { 2 });
            empty_hands(world, id);
        }
        weapon::SHOCK_WAVE => send_shock_wave(world, id),
        _ => {}
    }
}

fn loud(world: &mut World, id: ThingId, number: i32) {
    let place = world.thing(id).place();
    world.wish(Wish::Sound { number, volume: 100, pan: 0, pitch: 100, place: Some(place), sort: 2 });
}

/// Something comes out of the hand, without any speed.
fn put_down(world: &mut World, id: ThingId, sort: usize) -> ThingId {
    let heading = world.thing(id).angles()[1];
    let place = pig_mut(world, id).stance.bones[ARM].point(PALM);
    ammunition::create(world, Launch { sort, owner: Some(id), life: 0, place, rise: 0, heading, strength: 0 })
}

/// The gun of the vehicle or building the pig sits in.
fn fire_built_in(world: &mut World, id: ThingId, weapon: i32) {
    const OF_VEHICLES: std::ops::RangeInclusive<i32> = 0x2f..=0x31;
    const SMOKE: i32 = 12;
    let Some(shell) = crate::pig::shell(world, id) else { return };
    let heading = if OF_VEHICLES.contains(&weapon) { world.thing(id).angles()[1] } else { -world.thing(shell).angles()[1] & 0xfff };
    // No order of the game leads here.
    let Some(end) = crate::guns::barrel_end(world, shell) else { return world.stops_here(Fault::NoGunToFire) };
    let pig = pig_mut(world, id);
    pig.open_for = firing::OPEN;
    let strength = pig.strength;
    world.thing_mut(shell).body.hollow = true;
    let place = world.thing(id).place();
    let sound = |number, pitch, sort| Some(Wish::Sound { number, volume: 100, pan: 0, pitch, place: Some(place), sort });
    let sound = match weapon {
        weapon::FIXED_GUN => sound(0x27, 85, 0),
        weapon::FIXED_FLAMES => None,
        _ => sound(0x23, 100, 2),
    };
    if let Some(sound) = sound {
        world.wish(sound);
    }
    let [rise, aims] = if OF_VEHICLES.contains(&weapon) {
        crate::guns::gun_direction(world, shell).expect("a gun")
    } else {
        [i32::from(crate::walking::aims_at(world, id)) & 0xfff, heading]
    };
    let shot = ammunition::create(world, Launch {
        sort: crate::computer_aim::ammunition_of(weapon), owner: Some(id), life: 0, place: end, rise, heading: aims, strength,
    });
    pig_mut(world, id).shot = Some(shot);
    if !matches!(weapon, weapon::FIXED_GUN | weapon::FIXED_FLAMES) {
        world.look_at(Some(shot));
        world.view(View::Throw, false);
    }
    let rise = crate::walking::aims_at(world, id) & 0xfff;
    world.wish(Wish::Puff { number: SMOKE, on: None, offset: end, rise, heading: heading as i16, mark: true });
}

/// The pig rides on what it fires.
fn launch_itself(world: &mut World, id: ThingId) {
    const LEAST: i32 = 0x100;
    const TUMBLES: usize = 0x26;
    loud(world, id, 0x2c);
    let heading = world.thing(id).angles()[1];
    let pig = pig_mut(world, id);
    let (rise, strength) = (pig.rise & 0xfff, pig.strength);
    let mut place = pig.stance.bones[0].point([0; 3]);
    let floor = i32::from(world.ground.height(place[0], place[2]) as i16) + LEAST;
    place[1] = i32::from(place[1]).max(floor) as i16;
    let sort = crate::computer_aim::ammunition_of(weapon::ROCKET_PACK);
    let shot = ammunition::create(world, Launch { sort, owner: Some(id), life: 0, place, rise, heading, strength });
    pig_mut(world, id).shot = Some(shot);
    world.look_at(Some(id));
    world.view(View::Homing, false);
    world.thing_mut(id).body.hollow = true;
    set_resting(world, id);
    motion::start_trunk(world, id, Act::NONE);
    motion::start_legs(world, id, Act::endless(TUMBLES));
}

/// The hands are empty, and nothing is chosen any more if it is this pig's turn.
fn empty_hands(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    (pig.holds, pig.has_drawn) = (0, false);
    if world.battle.player.pig == Some(id) {
        world.drop_weapon();
    }
}

/// A pig lays two mines in one turn, and after that has to put them away.
fn lay_mine(world: &mut World, id: ThingId, weapon: i32) {
    const SORTS: [usize; 2] = [0x26, 0x27];
    let pig = pig_mut(world, id);
    pig.mines_laid = pig.mines_laid.wrapping_add(1);
    loud(world, id, 0x28);
    put_down(world, id, SORTS[(weapon - weapon::MINES.start()) as usize]);
    if pig_mut(world, id).mines_laid > 1 {
        empty_hands(world, id);
    } else {
        world.battle.waits_for_fall = false;
    }
}

fn lay_charge(world: &mut World, id: ThingId, weapon: i32) {
    let sort = if weapon == weapon::TNT { 0x35 } else { 0x34 };
    let charge = put_down(world, id, sort);
    pig_mut(world, id).shot = Some(charge);
    empty_hands(world, id);
}

/// The pig is the bomb, and is gone with it.
fn blow_itself_up(world: &mut World, id: ThingId) {
    let place = world.thing(id).place();
    let sound = pig_mut(world, id).sound;
    // Also when it makes none: then the original ends sound -1.
    world.wish(Wish::EndSound(sound.unwrap_or(-1)));
    loud(world, id, 0xd);
    pig_mut(world, id).state = Pig::GONE;
    let thing = world.thing_mut(id);
    (thing.health, thing.active) = (0, false);
    thing.body.hollow = true;
    thing.body.stop();
    set_resting(world, id);
    world.burst(0x56, place, 0x800, 0x1450, 0x1900);
    world.look_at_burst();
    world.view(View::Pig, false);
    world.set_distance(4000);
    crate::hurt::count_out(world, id);
}

/// A burst around the pig that throws all others back and spares itself.
fn send_shock_wave(world: &mut World, id: ThingId) {
    let place = world.thing(id).place();
    loud(world, id, 0xd);
    pig_mut(world, id).open_for = 2;
    world.thing_mut(id).body.hollow = true;
    world.burst(0x56, place, 0x800, 0x2616, 0x780);
    world.view(View::Pig, false);
}

/// What a pig lacks to its full health, in 128ths, and whether something else is wrong with it.
pub(crate) fn needs(world: &mut World, id: ThingId) -> (i32, bool) {
    let health = world.thing(id).health;
    let pig = pig_mut(world, id);
    (pig.most_health.wrapping_sub(health), pig.ailments.sorts != 0)
}

/// Gives back as much as is missing and no more than `most`, and cures. Nothing happens to a pig that needs neither.
pub(crate) fn heal_up_to(world: &mut World, id: ThingId, most: i32) {
    let (missing, is_ill) = needs(world, id);
    if missing > 0 || is_ill {
        pig::heal(world, id, missing.min(most));
    }
}

fn heal_itself(world: &mut World, id: ThingId) {
    loud(world, id, 0x43);
    heal_up_to(world, id, HEALING);
}

/// Nobody is there, or the one who is there has nothing for it.
fn fail(world: &mut World, id: ThingId) {
    let place = world.thing(id).place();
    world.sound_at(0x4f, 100, 100, place);
}

/// The nearest pig in front of this one that is within its reach.
fn neighbour(world: &mut World, id: ThingId) -> Option<ThingId> {
    /// Square of the distance it has to be less than.
    const REACH: i32 = 0x400 * 0x400;
    const WIDTH: i32 = 0x200;
    let looks = world.thing(id).angles()[1];
    let place = world.thing(id).place();
    let (mut nearest, mut found) = (REACH, None);
    for other in world.pigs.clone() {
        let state = pig_mut(world, other).state;
        if matches!(state, Pig::GONE | Pig::DEAD) || Pig::ABOARD.contains(&state) || other == id {
            continue;
        }
        let its = world.thing(other).place();
        let [x, y, z] = [0, 1, 2].map(|i| (i32::from(its[i]) - i32::from(place[i])).wrapping_pow(2));
        let square = x.wrapping_add(y).wrapping_add(z);
        if square < nearest && turn_between(looks, crate::angles::heading_and_rise(place, its)[0]).abs() < WIDTH {
            (nearest, found) = (square, Some(other));
        }
    }
    found
}

/// Heals the pig in front.
fn lay_on_hands(world: &mut World, id: ThingId) {
    /// As the player sees it.
    const MOST: i32 = 20;
    /// Both hands shine.
    const GLOW: i32 = 0xb;
    const HANDS: [usize; 2] = [5, 8];
    let Some(other) = neighbour(world, id) else { return fail(world, id) };
    let (missing, is_ill) = needs(world, other);
    let points = missing.wrapping_add(0x7f) >> 7;
    if points < 1 && !is_ill {
        return fail(world, id);
    }
    spend_one(pig_mut(world, id));
    loud(world, id, 0x43);
    let heading = world.thing(id).angles()[1] as i16;
    for bone in HANDS {
        let offset = pig_mut(world, id).stance.bones[bone].point([0; 3]);
        world.wish(Wish::Puff { number: GLOW, on: None, offset, rise: 0, heading, mark: true });
    }
    pig::heal(world, other, points.min(MOST) << 7);
}

/// One less of the weapon in hand. The other weapons are counted when their use begins; this one only when it helped.
fn spend_one(pig: &mut Pig) {
    let weapon = pig.weapon;
    let Some(item) = pig.load.0.iter_mut().find(|item| item.weapon == weapon) else { return };
    if item.count == Item::ENDLESS {
        return;
    }
    item.count -= 1;
    pig.shots -= 1;
    if item.count == 0 {
        item.weapon = 0;
        pig.load.sort();
    }
}

/// Takes something out of the pockets of the pig in front.
fn pick_pocket(world: &mut World, id: ThingId) {
    /// Kinds of things a thief still finds room for, one less than the place has.
    const ROOM: usize = Load::ROOM - 1;
    let say = |world: &mut World, text, time, priority| world.wish(Wish::Message { text, time, priority });
    let Some(victim) = neighbour(world, id) else {
        say(world, Text::OutOfReach, 300, 4);
        return fail(world, id);
    };
    let pockets = &pig_mut(world, victim).load.0;
    let full: Vec<usize> = (0..pockets.len()).filter(|&i| pockets[i].weapon != 0 && pockets[i].count != 0).collect();
    if full.is_empty() {
        say(world, Text::NothingToSteal, 500, 4);
        return fail(world, id);
    }
    let number = world.random.below(3) + 0x48;
    let place = world.thing(id).place();
    world.wish(Wish::Sound { number, volume: 60, pan: 0, pitch: 100, place: Some(place), sort: 2 });
    let at = full[world.random.below(full.len() as i32) as usize];
    let loot = pig_mut(world, victim).load.0[at];
    let name = crate::pickup::name_of(loot.weapon);
    say(world, if loot.count == Item::ENDLESS { Text::Plain(name) } else { Text::Times(name, loot.count) }, 500, 3);
    let thief = pig_mut(world, id);
    if let Some(own) = thief.load.0.iter_mut().find(|item| item.weapon == loot.weapon) {
        if own.count != Item::ENDLESS {
            own.count = if loot.count == Item::ENDLESS { Item::ENDLESS } else { own.count + loot.count };
        }
    } else if thief.load.0.len() < ROOM {
        // What it has no room for is lost.
        thief.load.0.push(Item { usable: true, ..loot });
    }
    thief.load.sort();
    if loot.weapon == weapon::THIEF {
        if let Some(item) = thief.load.0.iter().rev().find(|item| item.weapon == weapon::THIEF) {
            thief.shots = item.count;
        }
    }
    let load = &mut pig_mut(world, victim).load;
    load.0[at].weapon = 0;
    load.sort();
}

/// Fires on, step by step: guns and flames of which one pull of the trigger is a long burst. They sway while they do it.
pub fn keep_firing(world: &mut World, id: ThingId) {
    /// Before the machine guns and flames begin, the pig turns to one side.
    const BEGINS: i32 = 20;
    /// Flames go back again from here on.
    const TURNS_BACK: i32 = 60;
    let pig = pig_mut(world, id);
    let (weapon, time) = (pig.weapon, pig.fired_for);
    // Steps between two shots, steps in all, and the turn in each.
    let (period, length, turn) = match weapon {
        weapon::RIFLE_BURST => (10, 20, 0),
        _ if weapon::MACHINE_GUNS.contains(&weapon) => (4, 60, 9),
        weapon::FIXED_GUN => (4, 60, 0x24),
        weapon::FLAMES | weapon::FIXED_FLAMES => {
            let turn = if time > TURNS_BACK { -9 } else { 9 };
            (5, 100, if weapon == weapon::FIXED_FLAMES { turn * 4 } else { turn })
        }
        // No other weapon goes on by itself. The original would count with numbers left over from something else.
        _ => return,
    };
    let is_flame = matches!(weapon, weapon::FLAMES | weapon::FIXED_FLAMES);
    world.busy = true;
    if weapon == weapon::RIFLE_BURST {
        if time % period == 0 && time >= 0 {
            firing::fire(world, id, weapon);
            pig::aim(world, id, 0x10);
        }
    } else {
        if time % period == 0 && time >= BEGINS {
            firing::fire(world, id, weapon);
        }
        // A shot can end the burst; what follows asks again.
        let time = pig_mut(world, id).fired_for;
        if time < BEGINS {
            crate::use_weapon::turn(world, id, -turn);
        } else if time <= length {
            crate::use_weapon::turn(world, id, turn);
        }
        if is_flame && matches!(time, BEGINS | TURNS_BACK) {
            world.wish(Wish::SoundFrom { number: 0x25, volume: 100, pitch: 100, thing: id });
        }
    }
    if pig_mut(world, id).fired_for > length {
        end_burst(world, id, is_flame);
    }
    let pig = pig_mut(world, id);
    pig.fired_for += 1;
}

fn end_burst(world: &mut World, id: ThingId, is_flame: bool) {
    let last = pig_mut(world, id).shot;
    if let (false, Some(shot)) = (is_flame, last) {
        if world.camera.looks_at() == Some(id) {
            world.look_at(Some(shot));
            world.view(View::Bullet, false);
        }
    }
    let pig = pig_mut(world, id);
    pig.fired_for = -1;
    (pig.keeps_firing, pig.is_firing, pig.has_finished) = (false, false, true);
    if pig.shots == 0 {
        pig::draw(world, id, false);
    }
}
