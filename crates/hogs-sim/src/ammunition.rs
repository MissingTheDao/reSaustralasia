//! Shells, grenades, rockets, gas and mines: made when somebody fires, gone when they burst.

use crate::body::{Body, Pull, Shape};
use crate::math::{radians_in_one, whole, Matrix, Vector};
use crate::mission;
use crate::pig;
use crate::thing::{enter_cell, set_moving, set_resting, Kind, Thing};
use crate::world::{ThingId, View, Wish, World};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ammunition {
    /// Number of its kind, a row of [`KINDS`].
    pub sort: usize,
    /// The pig that fired it, until it has let go.
    pub owner: Option<ThingId>,
    pub state: State,
    /// Hits still count.
    pub armed: bool,
    /// Is bursting already.
    pub done: bool,
    /// Steps left before it bursts by itself.
    pub life: i32,
    /// Steps its engine burns for, or a thrown piece stays in [`State::Driven`].
    pub burns: i32,
    /// Steps the engine has driven it.
    pub driven_for: i32,
    /// Steps a bullet flies for, 1000 for all that is no bullet.
    pub flies_for: i32,
    pub rolls_for: i32,
    /// Steps it has flown by itself, or has let its gas out.
    pub age: i32,
    pub speed: i32,
    pub rise: i32,
    pub heading: i32,
    /// Where its last step found it.
    pub seen_at: [i16; 3],
    /// Where a rocket is to go, and the middle of its tile for a mine.
    pub target: [i16; 3],
    /// Steps since it last made the sound of a bounce.
    pub quiet_for: i32,
    pub sinks: bool,
    pub sinks_for: i16,
    /// It has become part of the ground, or its time was cut short: it goes without a burst.
    pub is_quiet: bool,
    /// Number of the sound that goes with it.
    pub sound: Option<i32>,
}

/// What makes a kind of ammunition burst.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Touch,
    /// After some time, and it can be seen lying there.
    Time,
    /// By itself or by the one who laid it.
    Fuse,
    Ground,
    AnyHurt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The engine still drives it, or it was thrown only just now.
    Driven,
    Waits(Trigger),
    Bursts,
}

/// The numbers of one kind.
struct Sort {
    speed: i32,
    damage: i32,
    burns: i32,
    life: i32,
    trigger: Trigger,
    armed: bool,
    /// Grip and bounce, in 4096ths.
    surface: [u16; 2],
    falls: bool,
}

macro_rules! kinds {
    ($($speed:literal $damage:literal $burns:literal $life:literal $trigger:ident $armed:literal $grip:literal $bounce:literal $falls:literal;)*) => {
        [$(Sort { speed: $speed, damage: $damage, burns: $burns, life: $life, trigger: Trigger::$trigger, armed: $armed != 0,
            surface: [$grip, $bounce], falls: $falls != 0 }),*]
    };
}

/// speed, damage, burns, life, trigger, armed, grip, bounce, falls
static KINDS: [Sort; 55] = kinds! {
    500 5120 0 125 Touch 1 409 409 1;
    500 6400 0 125 Touch 1 409 409 1;
    200 6400 5 0 Touch 0 409 409 1;
    200 6400 3 5 Fuse 0 409 409 1;
    300 1920 2 0 Touch 1 409 409 1;
    300 2560 2 0 Touch 1 409 409 1;
    500 7680 5 0 Touch 0 409 409 1;
    300 3200 5 0 Touch 1 409 409 1;
    300 1920 2 0 Touch 0 409 409 1;
    300 12800 2 0 Touch 0 409 409 1;
    500 5120 0 0 Touch 0 409 409 1;
    250 2560 1 0 Touch 0 409 409 1;
    300 2560 0 0 Touch 0 409 409 0;
    300 2560 0 0 Touch 0 409 409 0;
    300 1920 0 0 Touch 0 409 409 0;
    300 5120 0 0 Touch 0 409 409 0;
    300 512 0 0 Touch 0 409 409 0;
    300 1024 0 0 Touch 0 409 409 0;
    300 384 0 0 Touch 0 409 409 0;
    300 384 0 0 Touch 0 409 409 0;
    300 2560 2 0 Touch 0 409 409 0;
    150 3200 2 100 Fuse 0 3276 409 1;
    150 3200 2 25 Fuse 0 3276 409 1;
    150 768 0 0 Touch 0 409 409 0;
    300 3840 3 150 Fuse 1 1228 3276 1;
    300 3840 3 150 Fuse 1 1228 3276 1;
    300 2560 3 150 Fuse 1 2048 3276 1;
    300 1920 3 150 Fuse 1 2048 3276 1;
    300 1920 3 150 Fuse 1 2048 3276 1;
    300 7680 3 150 Fuse 1 2048 3276 1;
    500 3840 3 150 Fuse 1 2048 3276 1;
    300 5120 3 150 Fuse 1 4 4 1;
    300 3840 3 150 Fuse 1 1228 3276 1;
    250 1920 3 150 Fuse 1 1638 3276 1;
    250 9600 0 750 Ground 1 409 409 1;
    400 5120 12 250 AnyHurt 0 409 409 1;
    300 0 0 0 Touch 0 409 409 0;
    300 5120 2 150 Fuse 1 2048 3276 1;
    512 2560 25 25 Time 0 3686 40 1;
    512 3200 25 25 Time 0 3686 40 1;
    512 2560 0 12 Fuse 0 3686 40 1;
    512 2560 0 12 Fuse 0 3686 40 1;
    500 6400 0 0 Touch 0 409 409 1;
    500 6400 125 50 Time 0 409 409 1;
    300 1024 0 0 Touch 0 409 409 0;
    150 512 0 0 Touch 0 409 409 0;
    300 6400 0 0 Touch 0 409 409 0;
    35 2560 5 0 Touch 1 409 409 0;
    500 5120 0 125 Touch 1 409 409 1;
    500 5120 0 0 Touch 0 409 409 1;
    300 1920 0 0 Touch 0 409 409 1;
    500 1920 0 0 Touch 0 409 409 1;
    50 25600 50 125 Fuse 0 409 409 1;
    50 6400 50 125 Fuse 0 409 409 1;
    300 2560 0 0 Touch 0 409 409 0;
};

mod sort {
    pub const BURNING_GAS: usize = 0x1b;
    pub const ROLLER: usize = 0x1f;
    pub const TORCH: usize = 0x28;
    pub const GUIDED: usize = 0x2f;
    pub const CLUSTER: [usize; 2] = [0x15, 0x16];
}

/// Bullets: they do nothing but hit.
fn is_shot(sort: usize) -> bool {
    matches!(sort, 0xc..=0x13 | 0x24 | 0x2c | 0x36)
}

/// What is thrown and jumps about.
fn is_thrown(sort: usize) -> bool {
    matches!(sort, 0x18..=0x21 | 0x25)
}

/// Mines and charges that stay where they come down.
fn is_laid(sort: usize) -> bool {
    matches!(sort, 0x26..=0x29 | 0x34 | 0x35)
}

/// The number of the first kind in the list of all things.
const FIRST: i32 = 0x184;

/// What a new piece is to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Launch {
    pub sort: usize,
    pub owner: Option<ThingId>,
    /// Instead of the usual life, if it is not 0.
    pub life: i32,
    pub place: [i16; 3],
    pub rise: i32,
    pub heading: i32,
    /// Part of the full speed, in 4096ths.
    pub strength: i32,
}

pub fn create(world: &mut World, launch: Launch) -> ThingId {
    let Launch { sort, place, .. } = launch;
    let kind = &KINDS[sort];
    if world.battle.shows_mines && matches!(sort, 0x28 | 0x29) {
        crate::mission::see_mine(world);
    }
    let mut life = launch.life;
    if life == 0 {
        life = (world.random.draw() & 7) + kind.life;
    }
    if sort == sort::CLUSTER[0] {
        life += world.random.draw() & 0xf;
    }
    let mut speed = kind.speed.wrapping_mul(launch.strength) / 0x1000;
    if sort == 0x23 {
        speed = speed.max(150);
    }
    let mut body = Body::tumbling(30.0, first_shape(sort));
    if kind.falls {
        body.pull(Pull::Gravity);
    }
    match last_shape(sort) {
        Last::Box(sides) => body.resize(sides),
        Last::Ball(radius) => body.shape = Shape::Ball { radius },
        Last::Line => body.shape = Shape::Line { length: 16.0 },
    }
    body.settles = false;
    body.clear = matches!(sort, 0 | 2 | 3 | 0xb | 0x15 | 0x16 | 0x21 | 0x26 | 0x30 | 0x32);
    body.place = Vector::of(place);
    [body.grip, body.bounce] = kind.surface.map(|v| f32::from(v) * (1.0 / 4096.0));
    let (rise, heading) = (launch.rise & 0xfff, launch.heading & 0xfff);
    let flies_for = match sort {
        0xc | 0x17 | 0x2d => 20,
        0xd | 0xe | 0x24 | 0x36 => 30,
        0xf => 90,
        0x10 | 0x11 => 25,
        0x12 | 0x13 => 15,
        0x2c => 80,
        0x2f => 60,
        _ => 1000,
    };
    let mut thing = Thing::new(sort as i32 + FIRST, Kind::Ammunition(Ammunition {
        sort,
        owner: launch.owner,
        state: if kind.burns == 0 { State::Waits(kind.trigger) } else { State::Driven },
        armed: kind.armed,
        done: false,
        life,
        burns: kind.burns,
        driven_for: 0,
        flies_for,
        rolls_for: 0,
        speed,
        rise,
        heading,
        seen_at: place,
        age: 0,
        target: [0; 3],
        quiet_for: 0,
        sinks: false,
        sinks_for: 0,
        is_quiet: false,
        sound: None,
    }), body);
    thing.health = 10;
    thing.last_seen = [place[0], place[2]];
    thing.active = !matches!(sort, 0x15 | 0x16 | 0x17 | 0x2d | sort::GUIDED);
    thing.set_angles([rise, heading, 0]);
    thing.throw(speed as u32, rise, heading);
    let id = world.add(thing);
    set_moving(world, id);
    if matches!(sort, 0x22 | 0x23 | 0x2e | sort::GUIDED) {
        world.battle.shows_event = true;
    }
    enter_cell(world, id);
    add_trail(world, id, sort, heading);
    id
}

/// Smoke, flame or fuse that goes with it.
fn add_trail(world: &mut World, id: ThingId, sort: usize, heading: i32) {
    let mut puff = |number, offset| world.wish(Wish::Puff { number, on: Some(id), offset, rise: 0, heading: 0, mark: number != 0x21 });
    match sort {
        0x15 | 0x16 => puff(0x23, [0; 3]),
        _ if is_thrown(sort) => puff(0x15, [0; 3]),
        sort::GUIDED => {
            let [x, z] = crate::angles::along(-100, heading);
            puff(0x21, [x as i16, -150, z as i16]);
        }
        0x34 | 0x35 => {
            puff(0x1d, [0, 60, 0]);
            world.wish(Wish::SoundOf { number: 8, volume: 100, pitch: 100, thing: id });
        }
        _ => {}
    }
}

enum Last {
    Box([i32; 3]),
    Ball(f32),
    /// Has no width: only its way counts.
    Line,
}

fn first_shape(sort: usize) -> Shape {
    let side = match sort {
        0xc => 100.0,
        0x28 => 32.0,
        _ => 35.0,
    };
    Shape::of_sides(Vector::new(side, side, side))
}

fn last_shape(sort: usize) -> Last {
    match sort {
        0 | 1 | 0x30 => Last::Box([0x40, 0x100, 0x40]),
        2 | 3 | 0xa | 0x14 | 0x2a | 0x2b | 0x2f | 0x31 | 0x33 | 0x35 => Last::Box([0x40, 0x80, 0x40]),
        4..=9 => Last::Box([0x80, 0x140, 0x80]),
        0xb | 0x32 | 0x22 | 0x23 | 0x2e | 0x26..=0x29 => Last::Box([0x40; 3]),
        _ if is_shot(sort) => Last::Line,
        0x15 | 0x16 => Last::Ball(128.0),
        0x34 => Last::Box([0x40, 0xc0, 0x40]),
        _ => Last::Ball(64.0),
    }
}

#[track_caller]
fn ammunition(world: &World, id: ThingId) -> &Ammunition {
    match &world.thing(id).kind {
        Kind::Ammunition(ammunition) => ammunition,
        other => panic!("not ammunition: {other:?}"),
    }
}

#[track_caller]
fn ammunition_mut(world: &mut World, id: ThingId) -> &mut Ammunition {
    match &mut world.thing_mut(id).kind {
        Kind::Ammunition(ammunition) => ammunition,
        other => panic!("not ammunition: {other:?}"),
    }
}

/// Tells a rocket where to go.
pub fn set_target(world: &mut World, id: ThingId, target: [i16; 3]) {
    ammunition_mut(world, id).target = target;
}

/// How a body meets the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    /// Out of what was met.
    pub normal: Vector,
    pub place: Vector,
    pub force: f32,
    pub sort: Touch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    /// Comes to lie on it.
    Rests,
    Hits,
    Leaves,
}

impl Contact {
    /// The game keeps 16 bits of the force.
    pub(crate) fn strength(&self) -> i32 {
        i32::from(whole(self.force) as u16)
    }
}

/// The size of the burst and how far it reaches, for each kind.
static BLASTS: [(i32, i32); 55] = [
    (1536, 2600), (1024, 2600), (2048, 2600), (2048, 2600), (2048, 2600), (2048, 2600), (2048, 3900), (1024, 3900),
    (2048, 6500), (2048, 5200), (2048, 3900), (1024, 1300), (1024, 0), (1024, 0), (1024, 0), (1024, 0),
    (1024, 0), (1024, 0), (1024, 0), (1024, 0), (1024, 0), (512, 0), (512, 0), (512, 0),
    (1024, 2600), (1024, 2600), (512, 0), (512, 0), (512, 0), (1536, 3900), (1024, 2600), (1024, 2600),
    (1024, 2600), (1024, 1300), (2048, 5200), (2048, 3900), (1024, 0), (2048, 0), (1024, 3900), (1024, 3900),
    (1024, 3900), (1024, 2600), (2048, 3900), (1024, 2600), (1024, 0), (512, 0), (1024, 3900), (1024, 2600),
    (1024, 2600), (2048, 2600), (1024, 1300), (1024, 1300), (2048, 6500), (2048, 5200), (1024, 0),
];

/// Size and reach of the burst.
pub(crate) fn blast(sort: usize) -> (i32, i32) {
    BLASTS[sort]
}

pub(crate) fn trigger(sort: usize) -> Trigger {
    KINDS[sort].trigger
}

/// Whether it points to where it flies.
pub(crate) fn turns_with_its_way(sort: usize) -> bool {
    matches!(sort, 0x0..=0x17 | 0x22..=0x24 | 0x2a..=0x33 | 0x36)
}

/// What its kind does to those it hits, in 128ths of health.
pub(crate) fn damage(sort: usize) -> i32 {
    KINDS[sort].damage
}

pub(crate) fn sort_of(world: &World, id: ThingId) -> usize {
    ammunition(world, id).sort
}

/// Is hurt itself.
pub fn hurt(world: &mut World, id: ThingId, damage: i32) {
    let trigger = KINDS[ammunition(world, id).sort].trigger;
    if matches!(trigger, Trigger::Touch | Trigger::AnyHurt) {
        ammunition_mut(world, id).state = State::Bursts;
    } else {
        let thing = world.thing_mut(id);
        thing.health = (thing.health - damage).max(0);
    }
}

/// Changes the rise by hand. It does not get past straight up and down.
pub fn steer_up(ammunition: &mut Ammunition, by: i32) {
    ammunition.rise &= 0xfff;
    let rise = ammunition.rise + by;
    if !(0x400..=0xc00).contains(&rise) {
        ammunition.rise = rise & 0xfff;
    }
}

pub fn steer_around(ammunition: &mut Ammunition, by: i32) {
    ammunition.heading = (ammunition.heading + by) & 0xfff;
}

/// Meets the ground.
pub fn hit_ground(world: &mut World, id: ThingId, contact: Contact) {
    /// Kinds of ground that may be water.
    const SOFT: [u8; 2] = [4, 11];
    let place = world.thing(id).place();
    let strength = contact.strength();
    let Ammunition { sort, done, .. } = *ammunition(world, id);
    let trigger = KINDS[sort].trigger;
    if done {
        return;
    }
    free_owner(world, id);
    if is_outside(world.thing(id).place()) {
        let thing = world.thing_mut(id);
        let [x, z] = thing.last_seen;
        (thing.body.place.x, thing.body.place.z) = (f32::from(x), f32::from(z));
        mission::moved(world, id);
    }
    let [x, _, z] = world.thing(id).place();
    let tile = world.ground.tile(x, z);
    if let Some(mine) = tile.mine {
        set_off_mine(world, x, z, mine);
    }
    let [x, _, z] = world.thing(id).place();
    if SOFT.contains(&tile.kind) && world.is_water(x, z) {
        let skips = strength >= 150
            && contact.sort != Touch::Rests
            && !matches!(sort, 0xc..=0x17 | 0x2c..=0x2e)
            && !matches!(trigger, Trigger::Ground | Trigger::AnyHurt);
        if !skips {
            return drown(world, id, place);
        }
        if contact.sort != Touch::Leaves {
            let pitch = (world.random.draw() & 0x3f) as u8 + 90;
            world.sound_at(0x12, 60, pitch, place);
            world.burst(13, place, 1000, 1, 2);
            push(world.thing_mut(id), (strength / 5) as u32, 0x400, 0);
        }
        if ammunition(world, id).state == State::Waits(Trigger::Touch) {
            return;
        }
    }
    let ammunition = ammunition_mut(world, id);
    if ammunition.state == State::Waits(Trigger::Touch) || matches!(trigger, Trigger::Ground | Trigger::AnyHurt) {
        ammunition.state = State::Bursts;
    }
    if sort == sort::ROLLER {
        ammunition.rolls_for = 0;
        world.thing_mut(id).stop_falling();
    } else if is_laid(sort) {
        if matches!(sort, 0x26..=0x29) {
            world.wish(Wish::EndTrail(id));
        }
        lay(world, id);
    }
    if is_shot(sort) {
        let place = world.thing(id).place();
        world.sound_at(0x1c, 100, 100, place);
    } else if is_thrown(sort) {
        bounce_sound(world, id, strength, place);
    }
}

/// The pig that fired it can be hit again once it has left the barrel.
fn free_owner(world: &mut World, id: ThingId) {
    if let Some(owner) = ammunition(world, id).owner {
        if pig::pig_mut(world, owner).open_for > 0 {
            pig::become_solid(world, owner);
        }
    }
}

fn is_outside([x, y, z]: [i16; 3]) -> bool {
    let inside = -0x3dff..=0x3dff;
    !inside.contains(&x) || !inside.contains(&z) || y < -0x7ffe || y == 0x7fff
}

/// A mine under the tile goes off.
fn set_off_mine(world: &mut World, x: i16, z: i16, big: bool) {
    let middle = |v: i16| ((i32::from(v) + 0x4000) / 0x200 * 0x200 - 0x3f00) as i16;
    let (x, z) = (middle(x), middle(z));
    let place = [x, world.ground.height(x, z) as i16, z];
    world.sound_at(0x28, 100, 100, place);
    let sort = if big { 0x29 } else { 0x28 };
    let mine = create(world, Launch { sort, owner: None, life: 0, place, rise: 0, heading: 0, strength: 0 });
    world.ground.tile_mut(x, z).mine = None;
    ammunition_mut(world, mine).target = place;
    release(world, mine);
}

/// Falls into water and is lost.
fn drown(world: &mut World, id: ThingId, place: [i16; 3]) {
    let pitch = (world.random.draw() & 0x1f) as u8 + 95;
    world.sound_at(0x19, 80, pitch, place);
    world.burst(14, place, 1000, 1, 2);
    let ammunition = ammunition_mut(world, id);
    (ammunition.sinks, ammunition.sinks_for, ammunition.armed) = (true, 25, false);
    let sort = ammunition.sort;
    set_resting(world, id);
    let body = &mut world.thing_mut(id).body;
    body.stop();
    body.hollow = true;
    if sort == sort::BURNING_GAS {
        if pig::end_effects(world) {
            world.view(View::Pig, false);
        }
    } else if sort == sort::GUIDED {
        if let Some(owner) = ammunition_mut(world, id).owner.take() {
            world.thing_mut(owner).raise(180);
            pig::pig_mut(world, owner).shot = None;
            crate::motion::fall(world, owner);
        }
    }
    if let Some(sound) = ammunition_mut(world, id).sound.take() {
        world.wish(Wish::EndSound(sound));
    }
    world.wish(Wish::EndTrail(id));
    if matches!(sort, 0x22 | 0x23 | 0x2e | sort::GUIDED) {
        world.battle.shows_event = false;
    }
}

/// Stays where it came down, upright on the ground.
fn lay(world: &mut World, id: ThingId) {
    world.thing_mut(id).body.stop();
    set_resting(world, id);
    let [x, _, z] = world.thing(id).place();
    let ground = world.ground.height(x, z) as i16;
    let thing = world.thing_mut(id);
    thing.set_angles([0; 3]);
    let Shape::Box { half, .. } = thing.body.shape else { panic!("a mine without a box") };
    thing.set_height(ground.wrapping_add(crate::math::short(half.y)));
}

fn bounce_sound(world: &mut World, id: ThingId, strength: i32, place: [i16; 3]) {
    if strength <= 10 || ammunition(world, id).quiet_for <= 3 {
        return;
    }
    let pitch = (world.random.draw() & 0x3f) as u8 + 100;
    world.sound_at(0x1e, (strength / 10).min(60) as i16, pitch, place);
    ammunition_mut(world, id).quiet_for = 0;
}

/// Adds a speed to the one a body has. Angles in the game's steps.
pub(crate) fn push(thing: &mut Thing, speed: u32, rise: i32, heading: i32) {
    if speed == 0 {
        return;
    }
    let turn = Matrix::about_y(-radians_in_one(heading)) * Matrix::about_z(radians_in_one(rise));
    thing.body.speed = turn * Vector::new(speed as f32, 0.0, 0.0) + thing.body.speed;
}

/// Meets another thing with the given force.
pub fn hit_thing(world: &mut World, id: ThingId, other: ThingId, contact: Contact) {
    let place = world.thing(id).place();
    let strength = contact.strength();
    let Ammunition { sort, done, .. } = *ammunition(world, id);
    let Sort { trigger, damage, .. } = KINDS[sort];
    if done {
        return;
    }
    free_owner(world, id);
    if sort == sort::TORCH {
        world.thing_mut(id).body.stop();
    }
    if ammunition(world, id).state == State::Bursts {
        return;
    }
    let mut is_firm = true;
    let bursts = match &world.thing(other).kind {
        Kind::Pig(_) => false,
        Kind::Ammunition(other) => {
            is_firm = false;
            match other.sort {
                0x15 | 0x16 => sort != sort::CLUSTER[0],
                0x26..=0x29 => is_shot(sort) || matches!(sort, 0x15..=0x17 | 0x2d),
                _ => false,
            }
        }
        Kind::Effect(effect) => {
            is_firm = false;
            matches!(effect.number, 0x41..=0x63) && sort == sort::GUIDED
        }
        _ => {
            if is_shot(sort) || matches!(sort, 0x15..=0x17 | 0x2d) {
                world.hurt(other, damage);
            }
            if is_shot(sort) {
                world.sound_at(0x1b, 100, 100, place);
            } else if is_thrown(sort) {
                bounce_sound(world, id, strength, place);
            }
            false
        }
    };
    let ammunition = ammunition_mut(world, id);
    if bursts
        || is_firm && (ammunition.state == State::Waits(Trigger::Touch) || sort::CLUSTER.contains(&sort))
        || matches!(trigger, Trigger::Ground | Trigger::AnyHurt)
    {
        ammunition.state = State::Bursts;
    }
    if is_firm && is_laid(sort) {
        world.thing_mut(id).body.stop();
        set_resting(world, id);
        world.thing_mut(id).set_angles([0; 3]);
        if matches!(sort, 0x26..=0x29) {
            world.wish(Wish::EndTrail(id));
        }
    }
}

/// The one who fired it presses the button: it bursts, or lets go of what it carries. Whether it is still armed.
pub fn release(world: &mut World, id: ThingId) -> bool {
    let Ammunition { sort, state, armed, .. } = *ammunition(world, id);
    let can_be = !matches!(state, State::Bursts | State::Driven) && (armed || matches!(sort, 0x28 | 0x29));
    if can_be && sort == sort::GUIDED {
        if let Some(owner) = ammunition(world, id).owner {
            part(world, id, owner);
        }
        ammunition_mut(world, id).armed = false;
        world.thing_mut(id).active = true;
        world.battle.shows_event = false;
        world.wish(Wish::EndTrail(id));
        world.wish(Wish::Puff { number: 0x14, on: Some(id), offset: [0; 3], rise: 0, heading: 0, mark: true });
    } else if can_be {
        free_owner(world, id);
        if let Some(next) = world.thing(id).tied_to {
            release(world, next);
        }
        ammunition_mut(world, id).state = State::Bursts;
        world.thing_mut(id).gone = true;
    }
    ammunition(world, id).armed
}

/// The rider jumps off, and the machine flies on without him.
fn part(world: &mut World, id: ThingId, rider: ThingId) {
    let thing = world.thing_mut(id);
    thing.fall();
    let place = thing.place();
    world.burst(6, place, 1000, 1, 2);
    let ammunition = ammunition_mut(world, id);
    ammunition.heading = (ammunition.heading - 0x800) & 0xfff;
    let Ammunition { speed, rise, heading, .. } = *ammunition;
    let [x, z] = crate::angles::along(0x164, heading);
    let thing = world.thing_mut(id);
    thing.body.place.x = f32::from(place[0].wrapping_add(x as i16));
    thing.body.place.z = f32::from(place[2].wrapping_add(z as i16));
    thing.throw((speed / 2) as u32, rise & 0xfff, heading);
    crate::motion::float(world, rider, true);
    pig::pig_mut(world, rider).shot = None;
    let ammunition = ammunition_mut(world, id);
    ammunition.owner = None;
    ammunition.driven_for = ammunition.burns / 2;
    ammunition.state = State::Driven;
}

/// Tells all pigs near it to be afraid, or to stop.
pub fn frighten(world: &mut World, id: ThingId, on: bool) {
    const NEAR: i32 = 0x400;
    if ammunition(world, id).done {
        return;
    }
    let place = world.thing(id).place();
    let shooter = world.battle.player.pig;
    for pig in world.pigs.clone() {
        let its = world.thing(pig).place();
        let is_near = (0..3).all(|i| (i32::from(its[i]) - i32::from(place[i])).abs() < NEAR);
        if on && (Some(pig) == shooter || !is_near) {
            continue;
        }
        pig::pig_mut(world, pig).afraid = on;
    }
}
