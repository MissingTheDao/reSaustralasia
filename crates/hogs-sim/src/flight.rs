//! What shells, grenades, rockets, gas and mines do in every step, until they burst.

use crate::ammunition::{self, blast, frighten, push, turns_with_its_way, Ammunition, State, Trigger};
use crate::angles::heading_and_rise;
use crate::math::whole;
use crate::mission;
use crate::thing::Kind;
use crate::waves::Waves;
use crate::world::{ThingId, Wish, World};

mod sort {
    /// Lays itself on the ground first and then rolls on.
    pub const ROLLER: usize = 0x1f;
    /// Carries the pig that fired it.
    pub const RIDDEN: usize = 0x2f;
    pub const PLANES: usize = 0x2e;
    pub const FLAMES: [usize; 2] = [0x17, 0x2d];
    /// They let their gas out while they lie there.
    pub const POISON: [usize; 2] = [4, 0x1c];
    pub const STUNNING: usize = 0x1a;
    pub const MADDENING: usize = 0x1b;
}

fn ammunition(world: &mut World, id: ThingId) -> &mut Ammunition {
    match &mut world.thing_mut(id).kind {
        Kind::Ammunition(ammunition) => ammunition,
        other => panic!("not ammunition: {other:?}"),
    }
}

fn burst(world: &mut World, id: ThingId) {
    ammunition(world, id).state = State::Bursts;
}

pub fn step(world: &mut World, id: ThingId) {
    const HIGHEST: i16 = 0x7c16;
    let shot = ammunition(world, id);
    shot.quiet_for = shot.quiet_for.wrapping_add(1);
    let sort = shot.sort;
    let [_, height, _] = world.thing(id).place();
    if height > HIGHEST {
        world.thing_mut(id).set_height(HIGHEST);
        if sort == sort::PLANES {
            world.thing_mut(id).gone = true;
            return;
        }
    }
    if ammunition(world, id).sinks_for > 0 {
        return sink(world, id);
    }
    let still_flies = matches!(ammunition(world, id).state, State::Driven | State::Waits(Trigger::AnyHurt));
    if !still_flies && is_off_the_map(world.thing(id).place()) {
        return lose(world, id);
    }
    turn_along(world, id);
    match sort {
        sort::ROLLER => begin_to_roll(world, id),
        sort::RIDDEN => ride(world, id),
        sort::STUNNING | sort::MADDENING => let_gas_out(world, id),
        _ if sort::POISON.contains(&sort) => let_gas_out(world, id),
        _ => fly_on(world, id),
    }
    frighten(world, id, true);
    wait(world, id);
}

/// Goes down in a swamp or in water, and bursts there.
fn sink(world: &mut World, id: ThingId) {
    const DEEPER: i16 = -0x20;
    world.busy = true;
    world.thing_mut(id).raise(DEEPER);
    let shot = ammunition(world, id);
    shot.sinks_for -= 1;
    if shot.sinks_for == 0 {
        shot.state = State::Bursts;
    }
}

fn is_off_the_map([x, y, z]: [i16; 3]) -> bool {
    const EDGE: i16 = 0x3e00;
    let inside = |v: i16| -EDGE < v && v < EDGE;
    !(inside(x) && inside(z) && -0x7fff < y && y != i16::MAX)
}

/// It goes where it was seen last on the map.
fn lose(world: &mut World, id: ThingId) {
    let thing = world.thing_mut(id);
    let [x, z] = thing.last_seen.map(f32::from);
    (thing.body.place.x, thing.body.place.z) = (x, z);
    mission::moved(world, id);
    world.thing_mut(id).gone = true;
}

/// Most point to where they fly.
fn turn_along(world: &mut World, id: ThingId) {
    /// The original has several numbers of steps in a radian; this one belongs here.
    const STEPS: f64 = -651.898_628_763_671_2;
    let place = world.thing(id).place();
    let shot = ammunition(world, id);
    let (sort, before) = (shot.sort, std::mem::replace(&mut shot.seen_at, place));
    let [x, y, z] = [0, 1, 2].map(|i| i32::from(place[i].wrapping_sub(before[i])));
    if [x, y, z] == [0; 3] || !turns_with_its_way(sort) {
        return;
    }
    let angle = |up: i32, along: i32| whole((f64::from(up).angle_over(f64::from(along)) * STEPS) as f32) as i32;
    let angles = if x == 0 && z == 0 {
        [0, 0, if y < 0 { 0x800 } else { 0 }]
    } else {
        let flat = whole((x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z)) as f32).sqrt()) as i16;
        [0, angle(z, x), angle(flat.into(), y)]
    };
    world.thing_mut(id).set_angles(angles);
}

fn begin_to_roll(world: &mut World, id: ThingId) {
    const LIGHT_FOR: i32 = 10;
    let shot = ammunition(world, id);
    shot.rolls_for += 1;
    if shot.rolls_for == LIGHT_FOR {
        world.thing_mut(id).fall();
    }
}

/// Goes faster until its engine is burnt out, and keeps its rider on it and both on the field.
fn ride(world: &mut World, id: ThingId) {
    const EDGE: i16 = 0x3000;
    /// Steps after which the rider has seen where this leads.
    const CRIES: i32 = 90;
    let shot = ammunition(world, id);
    shot.age += 1;
    let Ammunition { age, flies_for, speed, rise, heading, owner, .. } = *shot;
    let thing = world.thing_mut(id);
    if age == flies_for {
        thing.fall();
    } else if age < flies_for {
        push(thing, (speed / 7) as u32, rise, heading);
    }
    let Some(rider) = owner else { return };
    let place = &mut world.thing_mut(id).body.place;
    for at in [&mut place.x, &mut place.z] {
        let is_at = crate::math::short(*at);
        if !(-EDGE..=EDGE).contains(&is_at) {
            *at = f32::from(is_at.clamp(-EDGE, EDGE));
        }
    }
    let place = world.thing(id).place();
    world.thing_mut(rider).body.place = crate::math::Vector::of(place);
    if age == CRIES {
        world.wish(Wish::SoundFrom { number: 0x59, volume: 100, pitch: 0x6e, thing: rider });
    }
}

/// From some time after the throw on, a cloud every few steps.
fn let_gas_out(world: &mut World, id: ThingId) {
    const BEGINS: i32 = 15;
    const PAUSE: i32 = 5;
    const HISS: i32 = 8;
    let shot = ammunition(world, id);
    shot.age += 1;
    let (age, sort, place) = (shot.age, shot.sort, shot.seen_at);
    if age < BEGINS || shot.sinks_for != 0 {
        return;
    }
    if age == BEGINS {
        world.wish(Wish::SoundOf { number: HISS, volume: 100, pitch: 100, thing: id });
    }
    if age % PAUSE != 0 {
        return;
    }
    // One of the two that poison has the cloud of the other.
    let (cloud, numbers) = match sort {
        sort::STUNNING => (0x5d, sort),
        sort::MADDENING => (0x5f, sort),
        _ => (0x5e, sort::POISON[1]),
    };
    let (size, reach) = blast(numbers);
    world.burst(cloud, place, size, reach, ammunition::damage(numbers));
}

/// Shows what it leaves behind it, and falls when its time as a bullet is over.
fn fly_on(world: &mut World, id: ThingId) {
    let shot = ammunition(world, id);
    let Ammunition { state, sort, rise, heading, flies_for, .. } = *shot;
    if !matches!(state, State::Waits(Trigger::Touch | Trigger::Ground | Trigger::AnyHurt)) {
        return;
    }
    shot.age += 1;
    let age = shot.age;
    if age == 2 {
        let trail = match sort {
            0 | 1 | 5..=0xa | 0x2a | 0x30 | 0x31 | 0x33 => Some((0x14, 0, [0; 2])),
            0xb | 0x32 => Some((0x17, 0, [0; 2])),
            0xc..=0x11 | 0x24 | 0x2c | 0x36 => Some((0x15, 0, [0; 2])),
            0x12 | 0x13 => Some((0x16, 0, [0; 2])),
            0x17 | 0x2d => Some((0x1b, 0, [rise, heading])),
            0x22 | 0x23 | 0x2e => Some((0x14, -200, [0; 2])),
            _ => None,
        };
        if let Some((number, behind, [rise, heading])) = trail {
            let (rise, heading) = (rise as i16, heading as i16);
            world.wish(Wish::Puff { number, on: Some(id), offset: [0, behind, 0], rise, heading, mark: true });
        }
    }
    if flies_for < age {
        if sort::FLAMES.contains(&sort) {
            burst(world, id);
        } else {
            world.thing_mut(id).fall();
        }
    }
}

/// Waits for what makes it burst.
fn wait(world: &mut World, id: ThingId) {
    let shot = ammunition(world, id);
    shot.driven_for = shot.driven_for.wrapping_add(1);
    let Ammunition { state, driven_for, burns, life, speed, rise, heading, seen_at, sort, .. } = *shot;
    // Times are compared without a sign.
    let is_over = |time: i32| (time as u32) < driven_for as u32;
    match state {
        State::Driven if is_over(burns) => {
            let trigger = ammunition::trigger(sort);
            let shot = ammunition(world, id);
            shot.state = State::Waits(trigger);
            match trigger {
                Trigger::Touch => {}
                Trigger::Time => world.sound_at(0x28, 100, 100, seen_at),
                Trigger::Fuse | Trigger::Ground => shot.driven_for = 0,
                Trigger::AnyHurt => {
                    shot.driven_for = 0;
                    world.thing_mut(id).stop_falling();
                }
            }
        }
        State::Waits(Trigger::Fuse) if is_over(life) => burst(world, id),
        State::Waits(Trigger::Ground) => {
            world.thing_mut(id).throw(speed as u32, rise & 0xfff, heading & 0xfff);
            if is_over(life) {
                burst(world, id);
            }
        }
        State::Waits(Trigger::AnyHurt) => seek(world, id),
        State::Bursts => world.thing_mut(id).gone = true,
        _ => {}
    }
}

/// Finds its own way: turns a little towards its target in every step, and bursts near it.
fn seek(world: &mut World, id: ThingId) {
    const NEAR: i32 = 0x200;
    let place = world.thing(id).place();
    let Ammunition { target, rise, heading, speed, .. } = *ammunition(world, id);
    let [to_heading, to_rise] = heading_and_rise(place, target);
    let (rise, heading) = (turn_towards(rise, to_rise), turn_towards(heading, to_heading));
    let shot = ammunition(world, id);
    (shot.rise, shot.heading) = (rise, heading);
    let is_over = (shot.life as u32) < shot.driven_for as u32;
    world.thing_mut(id).throw(speed as u32, rise, heading);
    let is_near = (0..3).all(|i| (i32::from(place[i]) - i32::from(target[i])).abs() < NEAR);
    if is_over || is_near {
        burst(world, id);
    }
}

fn turn_towards(angle: i32, wanted: i32) -> i32 {
    const FAST: i32 = 0x40;
    const SLOW: i32 = 0x20;
    let away = (angle - wanted) & 0xfff;
    let by = match away {
        // On the other side the original compares with the whole way round, so that it always turns fast there.
        0x801.. => FAST,
        0x41.. => -FAST,
        0x21.. => -SLOW,
        _ => 0,
    };
    (angle + by) & 0xfff
}
