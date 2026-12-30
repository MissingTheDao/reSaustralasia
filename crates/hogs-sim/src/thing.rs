//! What all things of a battle have in common.

use crate::ammunition::Ammunition;
use crate::body::{Body, Pull};
use crate::math::{radians_in_one, short, Matrix, Vector};
use crate::makers::Fish;
use crate::mission::Order;
use crate::pickup::Pickup;
use crate::pig::Pig;
use crate::scenery::Scenery;
use crate::vehicle::{Building, Vehicle};
use crate::world::{ThingId, World};

#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    /// Number of its name in the list of all things.
    pub number: i32,
    pub kind: Kind,
    pub body: Body,
    /// In 128ths of what the player sees.
    pub health: i32,
    /// There, and taking part.
    pub active: bool,
    /// Goes away in its next step.
    pub gone: bool,
    /// Steps until something happens; what it is depends on the kind.
    pub countdown: i8,
    /// Gets its step.
    pub steps: bool,
    /// Never falls when something is taken away under it.
    pub fixed: bool,
    /// What it has to do in the mission.
    pub order: Option<Order>,
    /// The square of the net it was put into.
    pub cell: u16,
    /// `x` and `z` where its last step found it.
    pub last_seen: [i16; 2],
    /// Another thing that ends together with it.
    pub tied_to: Option<ThingId>,
    /// The one that has this one there.
    pub tied_before: Option<ThingId>,
}

/// A place the camera stays at for a while, because a shot ended there. Nobody sees or meets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marker {
    /// Hundredths of a second, and readings of the clock: when it came, and in its last step.
    pub lasts: i32,
    pub since: i32,
    pub now: i32,
    /// The camera looks at it, and since when.
    pub is_seen: bool,
    pub seen_since: i32,
}

// Pigs are by far the largest; there are a few dozen at most, and boxes would only hide the numbers.
#[expect(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Pig(Pig),
    Pickup(Pickup),
    Vehicle(Vehicle),
    Scenery(Scenery),
    Building(Building),
    Fish(Fish),
    /// An effect that hurts by its nearness.
    Effect(Effect),
    Ammunition(Ammunition),
    Marker(Marker),
    /// It does nothing by itself: the camera, or the barrel of a gun.
    Passive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effect {
    pub number: i32,
    pub reach: i32,
    /// How hard it throws what is at its centre.
    pub force: i32,
    pub damage: i32,
    /// 0 until it has reached out.
    pub age: i32,
}

/// Squares of the coarse net: 16 x 16 of them, and one for all that is outside.
pub const CELLS: usize = 0x100;

/// The number of a parachute in the list of all things.
const PARACHUTE: i32 = 0x39;
/// And those of the pieces of bridges.
const BRIDGES: std::ops::Range<i32> = 0x1e..0x28;

/// More bodies than this in motion, and falling scenery is taken away at once.
const MANY_MOVING: usize = 9;

/// The square of the net for a place.
pub fn cell(x: i16, z: i16) -> u16 {
    let inside = -0x4000..0x4000;
    if !inside.contains(&x) || !inside.contains(&z) {
        return CELLS as u16;
    }
    let along = |v: i16| ((i32::from(v) + 0x4000) >> 11) as u16;
    along(x) + along(z) * 16
}

impl Thing {
    pub fn new(number: i32, kind: Kind, body: Body) -> Thing {
        let [x, _, z] = body.place.whole();
        Thing {
            last_seen: [x, z],
            tied_to: None,
            tied_before: None,
            number,
            kind,
            body,
            health: 0,
            active: false,
            gone: false,
            countdown: 0,
            steps: true,
            fixed: false,
            order: None,
            cell: u16::MAX,
        }
    }

    pub fn place(&self) -> [i16; 3] {
        self.body.place.whole()
    }

    /// Puts it to a height in whole numbers.
    pub fn set_height(&mut self, height: i16) {
        self.body.place.y = f32::from(height);
    }

    pub fn raise(&mut self, by: i16) {
        self.set_height(short(self.body.place.y).wrapping_add(by));
    }

    /// The angles about x, y and z. A pig's body never turns; it has a direction to look in.
    pub fn angles(&self) -> [i32; 3] {
        match &self.kind {
            Kind::Pig(pig) => [0, pig.looks, 0],
            _ => self.body.rotation.angles(),
        }
    }

    pub fn set_angles(&mut self, angles: [i32; 3]) {
        if let Kind::Pig(pig) = &mut self.kind {
            pig.looks = angles[1];
            return;
        }
        self.body.set_rotation(Matrix::of_angles(angles));
    }

    /// Speed of the body in a whole number.
    pub fn pace(&self) -> i32 {
        crate::math::whole(self.body.speed.length()) as i32
    }

    /// Sends the body off with the given speed. Angles in the game's steps.
    pub fn throw(&mut self, speed: u32, rise: i32, heading: i32) {
        if speed == 0 {
            return;
        }
        let turn = Matrix::about_y(-radians_in_one(heading)) * Matrix::about_z(radians_in_one(rise));
        self.body.speed = turn * Vector::new(speed as f32, 0.0, 0.0);
    }

    fn gravity(&self) -> Pull {
        if matches!(self.kind, Kind::Pig(_)) { Pull::PigGravity } else { Pull::Gravity }
    }

    pub fn fall(&mut self) {
        self.body.pull(self.gravity());
    }

    pub fn stop_falling(&mut self) {
        self.body.release(self.gravity());
    }
}

/// Puts a thing into the net at the place it has.
pub fn enter_cell(world: &mut World, id: ThingId) {
    let [x, _, z] = world.thing(id).place();
    let cell = cell(x, z);
    world.cells[usize::from(cell)].push(id);
    world.thing_mut(id).cell = cell;
}

/// Takes a thing out of the net.
pub fn leave_cell(world: &mut World, id: ThingId) {
    let cell = std::mem::replace(&mut world.thing_mut(id).cell, u16::MAX);
    if let Some(things) = world.cells.get_mut(usize::from(cell)) {
        things.retain(|&other| other != id);
    }
}

/// Lets the physics move a body from now on, and what lies on it.
pub fn set_moving(world: &mut World, id: ThingId) {
    if world.thing(id).body.moving {
        return;
    }
    if matches!(world.thing(id).kind, Kind::Building(_) | Kind::Marker(_) | Kind::Passive) {
        // These only have a place.
        return;
    }
    let crowded = world.moving.len() > MANY_MOVING;
    let thing = world.thing_mut(id);
    thing.body.steady();
    let is_pickup = matches!(thing.kind, Kind::Pickup(_));
    match &mut thing.kind {
        Kind::Scenery(scenery) if crowded => {
            scenery.breaks = true;
            thing.gone = true;
            return;
        }
        Kind::Effect(_) => return,
        _ if thing.fixed && !is_pickup => return,
        _ => {}
    }
    thing.steps = true;
    thing.body.slow_steps = 0;
    thing.body.moving = true;
    world.moving.insert(0, id);
    if !matches!(world.thing(id).kind, Kind::Ammunition(_)) {
        loosen_above(world, id, true);
    }
    if let Kind::Scenery(scenery) = &mut world.thing_mut(id).kind {
        scenery.rests = false;
    }
}

/// Lets the things that lie on this one, or lean on it, begin their steps soon: they have to look whether they fall.
/// `all`: also scenery that is at rest on scenery.
pub fn loosen_above(world: &mut World, id: ThingId, all: bool) {
    use crate::body::Shape;
    const LIFT: i16 = 32;
    /// Taken from the sides, so that neighbours are not touched.
    const EDGE: f32 = 16.0;
    const WIDE_EDGE: f32 = 80.0;
    let thing = world.thing(id);
    if thing.fixed {
        return;
    }
    // Pieces of bridges hold their neighbours, too. They become larger instead of going up.
    let holds_all = matches!(thing.kind, Kind::Scenery(_)) && BRIDGES.contains(&thing.number);
    let is_scenery = matches!(thing.kind, Kind::Scenery(_));
    let mut body = thing.body.clone();
    let resized = |shape: Shape, by: Vector| match shape {
        Shape::Box { half, .. } => Shape::of_sides((half + by) + (half + by)),
        other => other,
    };
    let edge = |half: f32| if half > 64.0 { WIDE_EDGE } else { EDGE };
    let grow = match body.shape {
        _ if holds_all => Vector::new(32.0, 32.0, 32.0),
        Shape::Box { half, .. } => Vector::new(-edge(half.x), 0.0, -edge(half.z)),
        _ => Vector::ZERO,
    };
    body.shape = resized(body.shape, grow);
    if !holds_all {
        body.place.y = f32::from(short(body.place.y).wrapping_add(LIFT));
    }
    let found = crate::contact::Search { world, me: id, is_burst: false, before: None, lifts: false }.all(&mut body);
    if let Some(surface) = found.surface {
        world.underfoot = surface;
    }
    // Back again. The fraction of the height is lost, and the last bits of the sides.
    body.shape = resized(body.shape, -grow);
    if !holds_all {
        body.place.y = f32::from(short(body.place.y).wrapping_sub(LIFT));
    }
    let height = i32::from(short(body.place.y));
    let mine = &mut world.thing_mut(id).body;
    (mine.shape, mine.place) = (body.shape, body.place);
    for other in found.meetings.iter().filter_map(|meeting| meeting.with) {
        let above = world.thing(other);
        if above.body.moving || !holds_all && i32::from(short(above.body.place.y)) <= height + i32::from(LIFT) {
            continue;
        }
        let stays = match above.kind {
            Kind::Vehicle(_) | Kind::Building(_) => true,
            Kind::Scenery(_) if above.number == PARACHUTE => true,
            Kind::Scenery(scenery) => scenery.rests && !(all && is_scenery),
            Kind::Pig(ref pig) => pig.on_ground,
            _ => false,
        };
        if !stays {
            let after = (world.random.draw() & 7) as i8 + 2;
            let above = world.thing_mut(other);
            above.steps = true;
            above.countdown = after;
        }
    }
}

/// Takes a body out of the physics. Broken scenery goes away instead.
pub fn set_resting(world: &mut World, id: ThingId) {
    let thing = world.thing_mut(id);
    if !thing.body.moving {
        return;
    }
    if matches!(thing.kind, Kind::Scenery(Scenery { ramp: true, .. })) {
        thing.gone = true;
        return;
    }
    thing.body.moving = false;
    world.moving.retain(|&other| other != id);
}

/// A parachute at a place, not yet to be seen or touched.
pub fn hang_parachute(world: &mut World, place: [i16; 3]) -> ThingId {
    crate::scenery::create(world, PARACHUTE, place, 0)
}
