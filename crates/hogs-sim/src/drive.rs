//! Vehicles that drive: the pig in front says what it does in a step, and the ground below the wheels how it lies.

use crate::body::Shape;
use crate::guns::{self, run_motor, MOTOR};
use crate::hurt::{self, By};
use crate::makers::{above_ground, carry_gun, put_down, tilt, turn_by};
use crate::math::{radians, short, whole, Matrix, Vector};
use crate::pig::{pig_mut, Pig};
use crate::pig_step::{SWAMP, WATER};
use crate::stage::State;
use crate::thing::Kind;
use crate::vehicle::{vehicle_mut, Gun};
use crate::walking::step_on_mine;
use crate::waves::Waves;
use crate::world::{ThingId, Wish, World};

const DRIVES: u16 = Gun::AHEAD | Gun::BACK | Gun::LEFT | Gun::RIGHT;
const RAISES: u16 = Gun::UP | Gun::DOWN;
/// A vehicle that has left the map.
const LOST: i32 = 3;

/// Where it is and how it lies, to put it back there.
#[derive(Clone, Copy)]
struct Before {
    height: i16,
    rotation: Matrix,
}

fn before(world: &World, id: ThingId) -> Before {
    let thing = world.thing(id);
    Before { height: thing.place()[1], rotation: thing.body.rotation }
}

/// Something is in the way: it stays where it was in the step before.
fn go_back(world: &mut World, id: ThingId, before: Before) {
    let thing = world.thing_mut(id);
    let [x, z] = thing.last_seen;
    thing.body.place = Vector::of([x, before.height, z]);
    thing.body.set_rotation(before.rotation);
}

fn kind_below(world: &World, id: ThingId) -> u8 {
    let [x, _, z] = world.thing(id).place();
    world.ground.tile(x, z).kind
}

fn is_in_water(world: &World, id: ThingId) -> bool {
    let [x, _, z] = world.thing(id).place();
    matches!(kind_below(world, id), WATER | SWAMP) && world.is_water(x, z)
}

/// The step of every vehicle that is not a plane on its way: driven, thrown about by an explosion, or a wreck, which bursts at once.
pub fn step(world: &mut World, id: ThingId) {
    let is_plane = matches!(vehicle_mut(world, id).sort, 5 | 6);
    let is_still_there = if is_plane {
        crash(world, id)
    } else if world.thing(id).body.moving {
        whirl(world, id)
    } else {
        vehicle_mut(world, id).whirls = 0;
        roll(world, id);
        true
    };
    if is_still_there && vehicle_mut(world, id).state == LOST {
        crate::planes::fall_apart(world, id);
    }
}

fn is_off_the_map(world: &World, id: ThingId) -> bool {
    const FIELD: std::ops::RangeInclusive<i16> = -0x3dff..=0x3dff;
    let [x, y, z] = world.thing(id).place();
    !FIELD.contains(&x) || !FIELD.contains(&z) || y < -0x7ffe || y == 0x7fff
}

/// A plane that nobody has called falls down, nose first and on its side. `false`: it is out of the map, and done for with the next step.
fn crash(world: &mut World, id: ThingId) -> bool {
    const STEEPEST: i32 = -0x400;
    if is_off_the_map(world, id) {
        leave_map(world, id);
        return false;
    }
    let [rise, heading, side] = world.thing(id).angles();
    world.thing_mut(id).set_angles([(rise - 0x40).max(STEEPEST) & 0xfff, heading, (side + 0x20) & 0xfff]);
    true
}

/// As long as it flies through the air it turns, as quickly as chance wants it. `false` as with [`crash`].
fn whirl(world: &mut World, id: ThingId) -> bool {
    const QUICKEST: i32 = 25;
    while vehicle_mut(world, id).whirls == 0 {
        let by = world.random.draw() % (2 * QUICKEST) - QUICKEST;
        vehicle_mut(world, id).whirls = by;
    }
    let by = vehicle_mut(world, id).whirls;
    turn_by(world, id, Matrix::about_y(radians(by)));
    let above = above_ground(world, id, true);
    tilt(world, id, above);
    if is_off_the_map(world, id) {
        leave_map(world, id);
        return false;
    }
    carry_gun(world, id);
    true
}

/// The step of everything with wheels that is not thrown about.
pub fn roll(world: &mut World, id: ThingId) {
    const EDGE: i16 = 0x3e00;
    let [x, y, z] = world.thing(id).place();
    let inside = |v: i16| -EDGE < v && v < EDGE;
    if !inside(x) || !inside(z) || y <= -0x7fff || y == 0x7fff {
        return leave_map(world, id);
    }
    if vehicle_mut(world, id).gun.told != 0 {
        drive(world, id);
        vehicle_mut(world, id).unsettled = true;
    } else if vehicle_mut(world, id).unsettled {
        come_to_rest(world, id);
    }
    motors(world, id);
    float(world, id);
    let vehicle = vehicle_mut(world, id);
    vehicle.told_before = vehicle.gun.forget();
    carry_crew(world, id);
    rock(world, id);
    carry_gun(world, id);
}

fn leave_map(world: &mut World, id: ThingId) {
    let thing = world.thing_mut(id);
    let [x, z] = thing.last_seen;
    (thing.body.place.x, thing.body.place.z) = (f32::from(x), f32::from(z));
    let at_play = world.battle.player.pig;
    if vehicle_mut(world, id).crew.iter().any(|&pig| Some(pig) == at_play) && world.stage.state != State::Settles {
        world.end_turn();
    }
    let vehicle = vehicle_mut(world, id);
    (vehicle.state, vehicle.on_ground) = (LOST, false);
}

/// After it was driven its wheels settle, a little in each step.
fn come_to_rest(world: &mut World, id: ThingId) {
    const NEXT_TO_NOTHING: i32 = 1000;
    let before = before(world, id);
    let above = above_ground(world, id, true);
    put_down(world, id, above);
    if tilt(world, id, above) < NEXT_TO_NOTHING {
        vehicle_mut(world, id).unsettled = false;
    }
    above_ground(world, id, true);
    if vehicle_mut(world, id).on_things {
        go_back(world, id, before);
    }
}

fn drive(world: &mut World, id: ThingId) {
    let before = before(world, id);
    let gun = vehicle_mut(world, id).gun;
    if gun.told & (Gun::LEFT | Gun::RIGHT) != 0 {
        let by = if gun.told & Gun::LEFT != 0 { gun.left } else { gun.right };
        turn_by(world, id, Matrix::about_y(radians(by)));
        vehicle_mut(world, id).sway.turning = (by as i16).wrapping_mul(4);
    }
    if gun.told & (Gun::AHEAD | Gun::BACK) != 0 {
        let by = if gun.told & Gun::AHEAD != 0 { gun.ahead } else { gun.back };
        go(world, id, by);
        vehicle_mut(world, id).sway.driving = (by as i16).wrapping_mul(-4);
    }
    keep_on_map(world, id);
    if is_stopped(world, id) {
        go_back(world, id, before);
    }
    carry_gun(world, id);
    if vehicle_mut(world, id).on_ground {
        if let Some(mine) = step_on_mine(world, id) {
            world.thing_mut(mine).body.hollow = true;
        }
    }
    raise_dust(world, id);
}

/// Goes so far in the direction it points to, as long as that does not come too near to the edge of the map.
fn go(world: &mut World, id: ThingId, by: i32) {
    const EDGE: i32 = 0x3000;
    let body = &mut world.thing_mut(id).body;
    let way = body.rotation.turned_back() * Vector::new(by as f32, 0.0, 0.0);
    let x = i32::from(short(body.place.x)).wrapping_add(whole(way.x) as i32);
    let z = i32::from(short(body.place.z)).wrapping_sub(whole(way.z) as i32);
    if -EDGE < x && x < EDGE {
        body.place.x = x as f32;
    }
    if -EDGE < z && z < EDGE {
        body.place.z = z as f32;
    }
}

fn keep_on_map(world: &mut World, id: ThingId) {
    const EDGE: i16 = 0x3dff;
    const HIGHEST: i16 = 0x7ffe;
    let place = &mut world.thing_mut(id).body.place;
    for (part, most) in [(&mut place.x, EDGE), (&mut place.y, HIGHEST), (&mut place.z, EDGE)] {
        let kept = short(*part).clamp(-most, most);
        if kept != short(*part) {
            *part = f32::from(kept);
        }
    }
}

/// Lets it down on its wheels where it is now. Whether it touches anything but the ground there, before or after.
fn is_stopped(world: &mut World, id: ThingId) -> bool {
    let above = above_ground(world, id, true);
    if vehicle_mut(world, id).on_things {
        return true;
    }
    put_down(world, id, above);
    tilt(world, id, above);
    above_ground(world, id, true);
    vehicle_mut(world, id).on_things
}

/// Both rear wheels throw up what is below them, and leave tracks.
fn raise_dust(world: &mut World, id: ThingId) {
    let kind = kind_below(world, id);
    let number = match kind {
        0 | 10 => 0x31,
        1 => 0x2f,
        WATER => 0x2e,
        7 => 0x30,
        8 | 9 => 0x32,
        SWAMP => 0x33,
        _ => 0x34,
    };
    let Shape::Box { half, .. } = world.thing(id).body.shape else { return };
    let [x, y, z] = [half.x, half.y, half.z].map(whole).map(|side| (side as i16).wrapping_neg());
    for x in [x, x.wrapping_neg()] {
        world.wish(Wish::Puff { number, on: Some(id), offset: [x, y, z], rise: 0, heading: 0, mark: true });
    }
    if kind != WATER {
        world.wish(Wish::Tracks { vehicle: id });
    }
}

fn motors(world: &mut World, id: ThingId) {
    const WITH_GUN: [i32; 2] = [1, 3];
    let vehicle = vehicle_mut(world, id);
    let (sort, told, before) = (vehicle.sort, vehicle.gun.told, vehicle.told_before);
    let (runs, ran) = (told & DRIVES != 0, before & DRIVES != 0);
    let begins_anew = runs && change_element(world, id, ran);
    let had_sound = vehicle_mut(world, id).motors[0].sound.is_some();
    run_motor(world, id, 0, runs, ran);
    let vehicle = vehicle_mut(world, id);
    if begins_anew {
        vehicle.motors[0].sound = None;
    } else if had_sound && vehicle.motors[0].sound.is_none() {
        // The motor has fallen silent.
        vehicle.is_wet = false;
    }
    if runs && !world.battle.player.by_computer {
        // Only as long as nothing stronger shakes it.
        world.wish(Wish::Shake { player: world.stage.at_play, pattern: 0 });
    }
    if WITH_GUN.contains(&sort) {
        run_motor(world, id, 1, told & RAISES != 0, before & RAISES != 0);
    }
}

/// It splashes when it drives into water or out of it, and its motor begins anew. Without a sound it never does.
fn change_element(world: &mut World, id: ThingId, ran: bool) -> bool {
    /// Stands for the new sound as long as it has no number.
    const UNKNOWN: i32 = -1;
    let is_wet = is_in_water(world, id);
    let place = world.thing(id).place();
    let vehicle = vehicle_mut(world, id);
    let motor = &mut vehicle.motors[0];
    let Some(sound) = motor.sound else {
        if !ran {
            vehicle.is_wet = is_wet;
        }
        return false;
    };
    if std::mem::replace(&mut vehicle.is_wet, is_wet) == is_wet {
        return false;
    }
    motor.sound = Some(UNKNOWN);
    let steps = if ran { motor.runs_for.wrapping_add(1) } else { guns::WARM.saturating_sub(motor.rests_for) };
    let (volume, pitch) = (guns::loudness(steps), guns::LOW + steps.min(guns::WARM) as u8 * 4);
    world.wish(Wish::EndSound(sound));
    world.wish(Wish::SoundOf { number: MOTOR, volume, pitch, thing: id });
    world.burst(14, place, 1000, 1, 2);
    world.wish(Wish::Sound { number: 0x1f, volume: 60, pan: 0, pitch: 100, place: Some(place), sort: 0 });
    true
}

/// Deep water hurts those that can not swim.
fn float(world: &mut World, id: ThingId) {
    const SWIM: std::ops::RangeInclusive<i32> = 0..=2;
    const DAMAGE: i32 = 1 << 7;
    let is_in_water = vehicle_mut(world, id).on_ground && is_in_water(world, id);
    let vehicle = vehicle_mut(world, id);
    vehicle.in_water = if is_in_water { vehicle.in_water + 1 } else { 0 };
    if is_in_water && !SWIM.contains(&vehicle.sort) {
        hurt::vehicle(world, id, DAMAGE, By::Water);
    }
}

/// Whoever sits in it is where it is and looks where it points.
fn carry_crew(world: &mut World, id: ThingId) {
    const STEPS: f64 = -651.898_628_763_671_2;
    let thing = world.thing(id);
    let place = Vector::of(thing.place());
    let ahead = thing.body.rotation.turned_back() * Vector::new(4096.0, 0.0, 0.0);
    // The original rounds the product to a short number before it cuts it.
    let heading = (f64::from(ahead.z).angle_over(f64::from(ahead.x)) * STEPS) as f32 as i32 & 0xfff;
    for pig in vehicle_mut(world, id).crew.clone() {
        if pig_mut(world, pig).state == Pig::ABOARD[0] {
            let thing = world.thing_mut(pig);
            thing.body.place = place;
            thing.set_angles([0, heading, 0]);
        }
    }
}

/// Water rocks it. The original draws random numbers for it, so that it belongs to the battle though it is only seen.
fn rock(world: &mut World, id: ThingId) {
    const FARTHEST: i16 = 0x80;
    if !matches!(kind_below(world, id), WATER | SWAMP) || !vehicle_mut(world, id).on_ground {
        return;
    }
    for side in [1, 0] {
        let by = (world.random.draw() & 7) as i16 + 8;
        let sway = &mut vehicle_mut(world, id).sway;
        let wave = &mut sway.waves[side];
        if sway.rocks_back[side] {
            *wave = wave.wrapping_add(by);
            sway.rocks_back[side] = *wave <= FARTHEST;
        } else {
            *wave = wave.wrapping_sub(by);
            sway.rocks_back[side] = *wave < -FARTHEST;
        }
    }
    let sway = &mut vehicle_mut(world, id).sway;
    (sway.driving, sway.turning) = (0, 0);
}

/// It is taken out of the world: its gun goes with it, its motors fall silent, and a pig it was carrying drops on top of where
/// it was.
pub fn ends(world: &mut World, id: ThingId) {
    let vehicle = vehicle_mut(world, id);
    let (gun, passenger) = (vehicle.turret.take(), vehicle.passenger.take());
    let sounds = vehicle.motors.each_mut().map(|motor| motor.sound.take());
    if let Some(gun) = gun {
        world.thing_mut(gun).gone = true;
    }
    if let Some(pig) = passenger {
        let half = |world: &World, id: ThingId| match world.thing(id).body.shape {
            Shape::Box { half, .. } => short(half.y),
            _ => 0,
        };
        let [x, y, z] = world.thing(id).place();
        let above = y.wrapping_add(half(world, pig)).wrapping_add(0x20).wrapping_add(half(world, id));
        world.thing_mut(pig).body.place = Vector::of([x, above, z]);
        crate::jumping::pull_chute(world, pig);
        world.look_at(Some(pig));
    }
    for sound in sounds.into_iter().flatten() {
        world.wish(Wish::EndSound(sound));
    }
    debug_assert!(matches!(world.thing(id).kind, Kind::Vehicle(_)));
}
