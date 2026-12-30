//! The end of a pig: it waits until its fall is over and until it is seen, says its last word, and is gone.

use crate::beats::advance_legs;
use crate::hurt::{self, End};
use crate::motion::{self, movement, Act};
use crate::movements::go_round;
use crate::pig::{pig_mut, Ailments, Pig};
use crate::pig_step::{count_blown_up, sinks_into, SWAMP, WATER};
use crate::world::{ThingId, Wish, World};

/// Smoke rises from a pig that has just been hit.
pub(crate) fn smoke(world: &mut World, id: ThingId) {
    if pig_mut(world, id).dies_in == 0 {
        return;
    }
    if world.random.draw() & 0xf == 0 {
        let around = [(0x7f, 0x40), (0xff, 0x80), (0x7f, 0x40)];
        let mut place = world.thing(id).place();
        for (at, (bits, middle)) in place.iter_mut().zip(around) {
            *at = at.wrapping_add((world.random.draw() & bits) as i16 - middle);
        }
        world.burst(0x26, place, 1000, 1, 2);
    }
    let pig = pig_mut(world, id);
    pig.dies_in = pig.dies_in.wrapping_sub(1);
}

/// Waits for its death until the camera is there. In the water nothing is waited for.
pub(crate) fn die(world: &mut World, id: ThingId) {
    /// Slow enough to die.
    const SPEEDS: std::ops::RangeInclusive<f32> = -21.0..=20.0;
    /// What it does while it still moves.
    const PANTS: usize = 0x1d;
    if pig_mut(world, id).tumbles {
        return;
    }
    let on_ground = pig_mut(world, id).on_ground;
    let below = sinks_into(world, id).filter(|_| on_ground);
    if below.is_some() {
        count_blown_up(world, id);
        pig_mut(world, id).death_is_shown = true;
        world.thing_mut(id).body.stop();
    }
    if !pig_mut(world, id).death_is_shown {
        return;
    }
    let speed = world.thing(id).body.speed;
    if ![speed.x, speed.y, speed.z].iter().all(|v| SPEEDS.contains(v)) {
        if pig_mut(world, id).act.movement != Some(PANTS) {
            return motion::start_legs(world, id, Act::endless(PANTS));
        }
        let pig = pig_mut(world, id);
        let by = i32::from(pig.act.step) * pig.legs.pace;
        return go_round(world, id, by);
    }
    world.thing_mut(id).body.hollow = true;
    motion::empty_hands(world, id);
    pig_mut(world, id).state = Pig::LEAVES;
    let movement = if below.is_some() {
        let place = world.thing(id).place();
        world.sound_at(0x3c, 100, 90, place);
        movement::DROWN
    } else {
        say_farewell(world, id)
    };
    motion::start_legs(world, id, Act::once(movement));
}

/// One of the movements for dying, by lot, and a word that goes with it.
fn say_farewell(world: &mut World, id: ThingId) -> usize {
    const MOVEMENTS: i32 = 0x11;
    const FIRST: usize = 0x39;
    const WORDS: u8 = 12;
    // The first number is drawn and not used.
    world.random.draw();
    let movement = world.random.below(MOVEMENTS) as usize + FIRST;
    let pig = pig_mut(world, id);
    if pig.ailments.sorts & Ailments::POISONED != 0 {
        world.wish(Wish::SoundFrom { number: 0x52, volume: 100, pitch: 100, thing: id });
        return movement;
    }
    let number = i32::from(pig.next_farewell) + 1;
    pig.next_farewell = pig.next_farewell.wrapping_add(1);
    if pig.next_farewell >= WORDS {
        pig.next_farewell = 0;
    }
    world.wish(Wish::Farewell { pig: id, number });
    movement
}

/// Makes its last movement and finishes what it says. Then it is gone.
pub(crate) fn leave(world: &mut World, id: ThingId) {
    world.busy = true;
    if pig_mut(world, id).act.times != 0 {
        if last_movement_is_over(world, id) {
            pig_mut(world, id).act.times = 0;
        }
        return;
    }
    if pig_mut(world, id).speaks {
        return;
    }
    let end = match sinks_into(world, id) {
        Some(WATER) => End::Drowns,
        Some(SWAMP) => End::Sinks,
        _ => End::Dies,
    };
    hurt::leave(world, id, end);
}

fn last_movement_is_over(world: &mut World, id: ThingId) -> bool {
    let pig = pig_mut(world, id);
    let by = i32::from(pig.act.step) * pig.legs.pace;
    advance_legs(world, id, by);
    let pig = pig_mut(world, id);
    if pig.act.at > 0xfff {
        return true;
    }
    pig.legs.time = pig.act.at & 0xfff;
    false
}
