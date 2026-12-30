//! The animals of a map: fish that jump out of the water, birds that flap over it, and those that circle over pigs and wrecks.
//! They touch nobody, but draw from the same random numbers as the battle.

use crate::angles::{along, heading_and_rise};
use crate::makers::Fish;
use crate::math::{Matrix, Vector};
use crate::pig::Pig;
use crate::stage::State;
use crate::thing::{set_moving, set_resting, Kind};
use crate::world::{ThingId, World};

fn fish_mut(world: &mut World, id: ThingId) -> &mut Fish {
    match &mut world.thing_mut(id).kind {
        Kind::Fish(fish) => fish,
        other => panic!("not a fish: {other:?}"),
    }
}

/// Turns it: first about its length and its width, then where it looks.
fn turn(world: &mut World, id: ThingId, heading: i32, [across, along]: [i32; 2]) {
    world.thing_mut(id).body.set_rotation(Matrix::of_angles_y_last([-heading & 0xfff, across, along]));
}

/// Some place on the map, in whole tiles.
fn anywhere(world: &mut World) -> i16 {
    ((world.random.below(0x30) - 0x18) * 0x200) as i16
}

fn near(a: i16, b: i16, reach: i32) -> bool {
    (i32::from(a) - i32::from(b)).abs() < reach
}

fn go_on(world: &mut World, id: ThingId, by: i32, heading: i32) {
    let [dx, dz] = along(by, heading & 0xfff).map(|v| v as i16);
    let [x, _, z] = world.thing(id).place();
    let place = &mut world.thing_mut(id).body.place;
    (place.x, place.z) = (x.wrapping_add(dx).into(), z.wrapping_add(dz).into());
}

pub fn step(world: &mut World, id: ThingId) {
    match fish_mut(world, id).sort {
        0 => jump(world, id),
        1 => flap(world, id),
        2 => circle(world, id),
        3 => {
            const WINGS: [i32; 2] = [0x181, 0x4d];
            let thing = world.thing_mut(id);
            thing.number = if thing.number == WINGS[0] { WINGS[1] } else { WINGS[0] };
            circle(world, id);
        }
        _ => {}
    }
}

/// A fish jumps now and then while a pig has its turn, turns over in the air and is gone when it falls back.
fn jump(world: &mut World, id: ThingId) {
    const SPLASH: i32 = 0x1f;
    const RISES: i32 = 0x3d;
    let fish = *fish_mut(world, id);
    let place @ [x, y, z] = world.thing(id).place();
    if fish.is_up {
        if world.ground.height(x, z) as i16 <= y {
            let roll = (fish.by + fish.roll) & 0xfff;
            fish_mut(world, id).roll = roll;
            return turn(world, id, fish.heading, [roll, roll]);
        }
        world.thing_mut(id).body.stop();
        set_resting(world, id);
        world.thing_mut(id).active = false;
        let fish = fish_mut(world, id);
        (fish.by, fish.is_up) = (0, false);
        let spot = std::mem::take(&mut fish.spot);
        let pitch = (world.random.draw() & 0x1f) as u8 + 125;
        world.sound_at(0x19, 20, pitch, place);
        world.burst(SPLASH, place, 1000, 1, 2);
        world.spots[usize::from(spot)].is_used = false;
        return;
    }
    let state = world.stage.state;
    let may = (State::Normal..=State::Waits).contains(&state) || state == State::Decided;
    if world.random.draw() & 0x7f != 0 || !may && !world.busy {
        return;
    }
    let count = world.spots.len();
    let mut spot = world.random.below(count as i32) as usize;
    if world.spots[spot].is_used {
        // The next one, whether somebody is there or not.
        spot = if spot + 1 < count { spot + 1 } else { spot - 1 };
    }
    world.spots[spot].is_used = true;
    let [x, _, z] = world.spots[spot].place;
    let y = (world.ground.height(x, z) as i16).wrapping_add(0x10);
    let thing = world.thing_mut(id);
    thing.body.place = Vector::of([x, y, z]);
    thing.active = true;
    fish_mut(world, id).is_up = true;
    set_moving(world, id);
    let speed = (world.random.draw() & 0x1f) + 0x40;
    world.thing_mut(id).throw(speed as u32, 0x400, 0);
    let heading = world.random.draw() & 0xfff;
    let fish = fish_mut(world, id);
    (fish.spot, fish.heading, fish.roll, fish.by) = (spot as u8, heading, 0, 0x20);
    turn(world, id, heading, [0; 2]);
    world.burst(RISES, [x, y, z], 1000, 1, 2);
}

/// How far it has to turn to look at its goal, the shorter way round.
fn turn_left(world: &World, id: ThingId, fish: &Fish) -> i32 {
    const HALF: i32 = 0x800;
    let [goal, _] = heading_and_rise(world.thing(id).place(), fish.goal);
    let around = |angle: i32| if angle > HALF { angle - 2 * HALF } else { angle };
    match around(fish.heading) - around(goal) {
        left if left < -HALF => left + 2 * HALF,
        left if left > HALF => left - 2 * HALF,
        left => left,
    }
}

/// A bird flies in bows from one goal to the next, and leans into them.
fn flap(world: &mut World, id: ThingId) {
    const GLIDES: i32 = 0x17f;
    const CLOSE: i32 = 0x200;
    const LONG: i32 = 0x3f;
    const MOST: i32 = 0x7f;
    let mut fish = *fish_mut(world, id);
    fish.beat = fish.beat.wrapping_add(1);
    let wings = match fish.beat {
        _ if fish.under_way > LONG => Some(GLIDES),
        3 => Some(0x4b),
        9 => Some(0x4c),
        6 | 12 => Some(GLIDES),
        _ => None,
    };
    if fish.under_way > LONG || fish.beat == 12 && world.random.draw() & 3 == 0 || fish.beat > 0x4f {
        fish.beat = 0;
    }
    if let Some(wings) = wings {
        world.thing_mut(id).number = wings;
    }
    let [x, _, z] = world.thing(id).place();
    if near(fish.goal[0], x, CLOSE) && near(fish.goal[2], z, CLOSE) {
        fish.goal[0] = anywhere(world);
        fish.goal[2] = anywhere(world);
        fish.under_way = 0;
        *fish_mut(world, id) = fish;
        return;
    }
    let is_ahead = turn_left(world, id, &fish).abs() < 0x31;
    let leaned = fish.by >= 1;
    if is_ahead {
        fish.under_way = 0;
        if leaned {
            fish.by = (fish.by - 4).max(0);
        }
    } else {
        fish.under_way += 1;
        if fish.under_way > 0xfd {
            fish.under_way = 0;
        }
        let bow = fish.under_way.min(MOST);
        if fish.under_way > 0 || fish.by > 0 {
            fish.by += match fish.by.cmp(&bow) {
                std::cmp::Ordering::Less => 1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => if fish.under_way < 1 { -4 } else { -1 },
            };
            fish.by = fish.by.clamp(0, 0x80);
        }
        fish.heading = (bow / 4 + fish.heading) & 0xfff;
    }
    *fish_mut(world, id) = fish;
    if !is_ahead || leaned {
        turn(world, id, fish.heading, [fish.by << 2, 0]);
    }
    go_on(world, id, 0x20, fish.heading);
}

/// Circles over somebody, or flies about.
fn circle(world: &mut World, id: ThingId) {
    const CLOSE: i32 = 0x40;
    const CLIMBS: i32 = 0x20;
    const ABOVE_GROUND: i16 = 0x100;
    let fish = *fish_mut(world, id);
    let place @ [x, y, z] = world.thing(id).place();
    if near(fish.goal[0], x, CLOSE) && near(fish.goal[2], z, CLOSE) {
        if world.random.draw() & 0x1f == 0 {
            choose_goal(world, id);
        } else {
            let angle = world.random.draw() & 0xfff;
            let [dx, dz] = along(0x200, angle).map(|v| v as i16);
            let goal = match fish.follows {
                None => {
                    let up = (world.random.draw() & 0x3f) as i16 - 0x20;
                    [fish.goal[0].wrapping_add(dx), fish.goal[1].wrapping_add(up), fish.goal[2].wrapping_add(dz)]
                }
                Some(target) => {
                    let [x, y, z] = world.thing(target).place();
                    let up = (world.random.draw() & 0x7f) as i16 + ABOVE_GROUND;
                    [x.wrapping_add(dx), y.wrapping_add(up), z.wrapping_add(dz)]
                }
            };
            let fish = fish_mut(world, id);
            (fish.goal, fish.home[1]) = (goal, y);
        }
    } else {
        let heading = heading_and_rise(place, fish.goal)[0] & 0xfff;
        fish_mut(world, id).heading = heading;
        turn(world, id, heading, [0; 2]);
        go_on(world, id, if fish.sort == 3 { 0x20 } else { 0x40 }, heading);
    }
    let [x, _, z] = world.thing(id).place();
    let floor = (world.ground.height(x, z) as i16).wrapping_add(ABOVE_GROUND);
    let fish = fish_mut(world, id);
    let (height, goal) = (i32::from(fish.home[1]), i32::from(fish.goal[1]));
    if height < goal - CLIMBS {
        fish.home[1] += CLIMBS as i16;
    } else if goal + CLIMBS < height {
        fish.home[1] -= CLIMBS as i16;
    }
    fish.home[1] = fish.home[1].max(floor);
    let height = fish.home[1];
    let bob = (world.random.draw() & 0x3f) as i16;
    world.thing_mut(id).set_height(height.wrapping_sub(bob));
}

/// Pigs draw it, those of a computer and the healthy more than others, and wrecks that smoke most of all. Two never follow the
/// same one: the second only flies there once.
fn choose_goal(world: &mut World, id: ThingId) {
    const HELMET: i32 = 1;
    const SMOKING: i32 = 0x1f;
    let mut target = fish_mut(world, id).follows.take();
    let mut best = 0;
    for other in world.order.clone() {
        let thing = world.thing(other);
        let points = match &thing.kind {
            Kind::Pig(pig) if !matches!(pig.state, Pig::DEAD | Pig::GONE) => {
                let base = if world.battle.sides == 1 && pig.by_computer { 25 } else { 15 };
                let of_turn = if world.battle.player.pig == Some(other) { 0 } else { 10 };
                let healthy = if thing.health & !0x7f > 0xf00 { 30 - (thing.health >> 7) } else { 0 };
                base + of_turn + healthy
            }
            Kind::Scenery(_) if thing.number == crate::scenery::sort::FIRST + HELMET => 15,
            Kind::Scenery(_) if thing.number == crate::scenery::sort::FIRST + SMOKING => 45,
            _ => 0,
        };
        let points = if points != 0 { points + (world.random.draw() & 0x3f) } else { 0 };
        if points > best {
            (best, target) = (points, Some(other));
        }
    }
    let own_height = world.thing(id).place()[1];
    let is_taken = |world: &World, target: ThingId| {
        world.order.iter().any(|&other| matches!(&world.thing(other).kind, Kind::Fish(fish) if fish.follows == Some(target)))
    };
    let (follows, x, y, z) = match target {
        None => {
            let (x, z) = (anywhere(world), anywhere(world));
            (None, x, world.ground.height(x, z) as i16, z)
        }
        Some(target) => {
            let [x, y, z] = world.thing(target).place();
            ((!is_taken(world, target)).then_some(target), x, y, z)
        }
    };
    let up = (world.random.draw() & 0x7f) as i16 + 0x100;
    let fish = fish_mut(world, id);
    (fish.follows, fish.goal, fish.home[1]) = (follows, [x, y.wrapping_add(up), z], own_height);
}
