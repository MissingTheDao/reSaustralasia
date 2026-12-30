//! What hits do to things, and how a pig leaves the battle.

use crate::angles::along;
use crate::body::Shape;
use crate::math::short;
use crate::motion;
use crate::pickup::{self, Plan, Sort};
use crate::pig::{pig_mut, Pig, Record};
use crate::scenery;
use crate::thing::{leave_cell, loosen_above, set_resting, Kind};
use crate::vehicle;
use crate::weapons;
use crate::world::{ThingId, View, Wish, World};

/// What hurts a pig.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// A shot, a burst, a blow.
    Hit,
    Water,
    Poison,
    /// It fell on something hard, or something fell on it.
    Fall,
    /// Nothing more: the battle looks who is still alive.
    Weakness,
}

/// How a pig leaves the battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Blows itself up.
    Dies,
    Drowns,
    /// In a swamp.
    Sinks,
    /// Blown to pieces.
    Bursts,
    /// Without a trace.
    Leaves,
}

/// Damage beyond nothing left from which a pig is blown to pieces.
const TO_PIECES: i32 = -60 << 7;

/// What the pig at play has done so far.
pub fn record(world: &mut World) -> &mut Record {
    let pig = world.battle.player.pig.expect("a hit in nobody's turn");
    &mut pig_mut(world, pig).record
}

fn shows_loss(world: &mut World, id: ThingId, damage: i32, side: i32) {
    if damage > 0x7f {
        let place = world.thing(id).place();
        world.wish(Wish::HealthNumber { place, side, health: damage >> 7, is_gain: false });
    }
}

impl World {
    /// Hurts a thing in the way of its kind.
    pub fn hurt(&mut self, id: ThingId, damage: i32) {
        match self.thing(id).kind {
            Kind::Pickup(_) => pickup::hurt(self, id, damage),
            Kind::Ammunition(_) => crate::ammunition::hurt(self, id, damage),
            Kind::Pig(_) => pig(self, id, damage, By::Hit),
            Kind::Scenery(_) => scenery::hurt(self, id, damage),
            Kind::Vehicle(_) => vehicle(self, id, damage, By::Hit),
            Kind::Building(_) => building(self, id, damage),
            Kind::Fish(_) | Kind::Effect(_) | Kind::Marker(_) | Kind::Passive => {}
        }
    }

    pub(crate) fn is_at_play(&self, id: ThingId) -> bool {
        self.battle.player.pig == Some(id)
    }
}

pub fn vehicle(world: &mut World, id: ThingId, damage: i32, by: By) {
    const WRECK: i32 = 3;
    let state = vehicle::vehicle_mut(world, id).state;
    if state == WRECK {
        return;
    }
    world.thing_mut(id).health -= damage;
    if by != By::Water {
        shows_loss(world, id, damage, 0);
    }
    world.busy = true;
    record(world).broken += damage;
    if world.thing(id).health < 0x80 {
        world.thing_mut(id).health = 0;
        vehicle::vehicle_mut(world, id).state = WRECK;
    }
}

pub fn building(world: &mut World, id: ThingId, damage: i32) {
    world.thing_mut(id).health -= damage;
    shows_loss(world, id, damage, 0);
    record(world).broken += damage;
    world.busy = true;
    if world.thing(id).health < 0x80 {
        world.thing_mut(id).health = 0;
        vehicle::building_mut(world, id).falls = 1;
    }
}

/// Hurts a pig. Nothing left does not mean that it is gone: it dies in its own steps, and only after a hard hit at once.
pub fn pig(world: &mut World, id: ThingId, damage: i32, by: By) {
    let at_once = matches!(by, By::Hit | By::Fall);
    let state = pig_mut(world, id).state;
    if matches!(state, Pig::DIES | Pig::LEAVES | Pig::GONE) {
        return;
    }
    let pig = pig_mut(world, id);
    pig.pain += damage;
    let side = pig.side;
    shows_loss(world, id, damage, side);
    if damage != 0 {
        let pig = pig_mut(world, id);
        if by == By::Hit {
            pig.told = 0;
        }
        if pig.is_firing && matches!(pig.weapon, weapons::LEAVE_VEHICLE | weapons::LEAVE_BUILDING) {
            // Caught on the way out: it is out.
            pig.state = Pig::ABOARD[usize::from(pig.weapon == weapons::LEAVE_BUILDING)];
            vehicle::get_out(world, id);
            let pig = pig_mut(world, id);
            (pig.inside, pig.is_firing) = (None, false);
            motion::fall(world, id);
        }
        let pig = pig_mut(world, id);
        (pig.is_firing, pig.charges, pig.keeps_firing) = (false, false, false);
        pig.waits_for = 0;
        pig.ailments.shows_for = pig.ailments.shows_for.min(25);
        world.thing_mut(id).health -= damage;
        world.busy = true;
        let is_own = is_own(world, id);
        let record = record(world);
        *(if is_own { &mut record.hurt_own } else { &mut record.hurt }) += damage;
        if at_once {
            let pig = pig_mut(world, id);
            if pig.state == Pig::FLEES {
                pig.state = 0;
            }
        }
        if by == By::Hit && world.is_at_play(id) {
            world.end_turn();
        }
    }
    if world.battle.training && world.thing(id).health < 0x80 {
        // Nobody dies in the camp.
        world.thing_mut(id).health = 0x80;
        if world.is_at_play(id) {
            world.end_turn();
        }
    }
    if at_once && world.thing(id).health < TO_PIECES {
        if world.is_at_play(id) {
            world.end_turn();
        }
        count_loss(world, id);
        world.battle.blown_up[0] += 1;
        let own = usize::from(is_own(world, id));
        world.battle.blown_up[1 + own] += 1;
        leave(world, id, End::Bursts);
    }
    if world.thing(id).health > 0x7f || at_once || pig_mut(world, id).state == Pig::FALLS {
        return;
    }
    count_loss(world, id);
    if by != By::Weakness && world.is_at_play(id) {
        world.end_turn();
    }
    let pig = pig_mut(world, id);
    if Pig::ABOARD.contains(&pig.state) {
        if let Some(shell) = pig.inside.take() {
            vehicle::part(world, shell, id);
        }
    }
    scenery::undisguise(world, id);
    let pig = pig_mut(world, id);
    (pig.state, pig.pain) = (Pig::DIES, 0);
    world.thing_mut(id).health = 0;
}

/// Whether the pig is on the side at play.
pub(crate) fn is_own(world: &mut World, id: ThingId) -> bool {
    let at_play = world.battle.player.pig.expect("nobody's turn");
    let owner = pig_mut(world, at_play).owner;
    owner == pig_mut(world, id).owner
}

/// Another pig on the account of the one at play. What the last hit took too much is given back.
pub(crate) fn count_loss(world: &mut World, id: ThingId) {
    let left = world.thing(id).health;
    let is_own = is_own(world, id);
    let record = record(world);
    if is_own {
        record.killed_own = record.killed_own.wrapping_add(1);
        record.hurt_own += left;
    } else {
        record.killed = record.killed.wrapping_add(1);
        record.killed_in_life = record.killed_in_life.wrapping_add(1);
        record.hurt += left;
    }
    if !world.battle.crates_return {
        return;
    }
    let at_play = world.battle.player.pig.expect("nobody's turn");
    let [winner, loser] = [at_play, id].map(|id| pig_mut(world, id).owner);
    let mut score = |owner: Option<usize>, points: i32| {
        if let Some(seat) = owner.and_then(|owner| world.stage.players.get_mut(owner)) {
            seat.score = (seat.score + points).max(0);
        }
    };
    if !is_own {
        score(winner, 2);
    }
    score(loser, -1);
}

/// Takes a pig out of the battle.
pub fn leave(world: &mut World, id: ThingId, end: End) {
    let [x, _, z] = world.thing(id).place();
    if world.thing(id).last_seen != [x, z] {
        let tile = |v: i16| (i32::from(v) + 0x4000) >> 9;
        let last = world.thing(id).last_seen;
        if tile(x) == tile(last[0]) && tile(z) == tile(last[1]) {
            world.thing_mut(id).last_seen = [x, z];
        } else {
            crate::mission::moved(world, id);
        }
    }
    loosen_above(world, id, true);
    crate::mines::search(world, id, false);
    let pig = pig_mut(world, id);
    pig.state = Pig::GONE;
    pig.dies_in = 0;
    world.thing_mut(id).health = 0;
    crate::mines::search(world, id, true);
    let mut place = world.thing(id).place();
    place[1] = place[1].wrapping_sub(5);
    let thing = world.thing_mut(id);
    thing.active = false;
    thing.body.stop();
    set_resting(world, id);
    world.thing_mut(id).body.hollow = true;
    crate::physics::forget(world, id);
    let by_computer = pig_mut(world, id).by_computer;
    if by_computer && world.is_at_play(id) {
        crate::computer::forget(world, world.stage.at_play, true);
    }
    if end == End::Leaves {
        return count_out(world, id);
    }
    if end == End::Dies {
        leave_things(world, id);
    }
    crate::blows::shake(world, id, 9);
    let sound = |world: &mut World, number: i32, volume: i16, pitch: u8, sort: u8| {
        world.wish(Wish::Sound { number, volume, pan: 0, pitch, place: Some(place), sort });
    };
    match end {
        End::Dies => {
            world.burst(0x56, place, 0x400, 0xcb2, 0xa00);
            sound(world, 0xc, 80, 100, 0);
        }
        End::Drowns => {
            // The burst is far below the ground: only its picture reaches up.
            place[1] = (world.ground.height(place[0], place[2]) as i16).wrapping_sub(1000);
            world.burst(0x5b, place, 0x800, 0xa28, 0x500);
            for (number, sort) in [(0xc, 0), (0x1f, 2)] {
                world.wish(Wish::Sound { number, volume: 100, pan: 0, pitch: 100, place: Some(place), sort });
            }
        }
        End::Sinks => {
            world.burst(0x42, place, 0x800, 4000, 0x500);
            world.burst(3, place, 1000, 1, 2);
            sound(world, 0x25, 100, 110, 0);
            let number = (world.random.draw() & 1) + 0x59;
            world.wish(Wish::SoundFrom { number, volume: 90, pitch: 120, thing: id });
        }
        End::Bursts => {
            world.burst(0x56, place, 0x800, 4000, 0x500);
            sound(world, 0x20, 80, 130, 1);
            sound(world, 0x3f, 100, 120, 1);
        }
        End::Leaves => unreachable!("gone without a trace"),
    }
    let returns = world.battle.crates_return;
    if !returns && end != End::Dies && world.camera.follows_pig {
        world.look_at(Some(id));
    }
    crate::mission::gone(world, id);
    count_out(world, id);
    if returns {
        leave_cell(world, id);
        crate::makers::come_back(world, id);
        if world.camera.looks_at() == Some(id) {
            world.view(View::Pig, false);
            world.look_at(None);
        }
    }
}

/// Notes as which one of its side it left.
pub(crate) fn count_out(world: &mut World, id: ThingId) {
    let Some(owner) = pig_mut(world, id).owner else { return };
    let Some(seat) = world.stage.players.get_mut(owner) else { return };
    let order = seat.lost;
    seat.lost = order.wrapping_add(1);
    pig_mut(world, id).left_as = order;
}

/// A dead pig leaves its weapons in crates around it, no more than four, and its helmet in the middle.
fn leave_things(world: &mut World, id: ThingId) {
    const HELMET: i32 = scenery::sort::FIRST + scenery::sort::HELMET;
    const AROUND: i32 = 0x84;
    let place = world.thing(id).place();
    let inside = -0x2fff..0x3000;
    if !inside.contains(&place[0]) || !inside.contains(&place[2]) {
        return;
    }
    let load = pig_mut(world, id).load.clone();
    for (i, item) in load.0.iter().filter(|item| item.usable).take(4).enumerate() {
        let angle = 0x400 * i as i32;
        let [x, z] = along(AROUND, angle).map(|v| v as i16);
        pickup::create(world, Plan {
            number: 0x14,
            sort: Sort::Weapons,
            floats: false,
            contents: item.weapon,
            count: item.count,
            returns_in: -1,
            comes_in: 0,
            waits: false,
            place: [place[0].wrapping_add(x), place[1], place[2].wrapping_add(z)],
            angle,
        });
    }
    if world.battle.crates_return {
        return;
    }
    let heading = world.thing(id).angles()[1];
    let ground = world.ground.height(place[0], place[2]) as i16;
    let helmet = scenery::create(world, HELMET, [place[0], ground, place[2]], (-heading).wrapping_sub(0x400) & 0xfff);
    let Shape::Box { half, .. } = world.thing(helmet).body.shape else { unreachable!("scenery is made as a box") };
    world.thing_mut(helmet).raise(short(half.y).wrapping_mul(2));
    let top = world.thing(helmet).place();
    for side in [0x400, -0x400] {
        let [x, z] = along(0x20, (heading + side) & 0xfff).map(|v| v as i16);
        world.burst(0x3c, [top[0].wrapping_add(x), top[1], top[2].wrapping_add(z)], 1000, 1, 2);
    }
}
