//! Vehicles and buildings, so far who is in them and where their guns point.

use crate::angles::heading_and_rise;
use crate::body::{Body, Shape};
use crate::contact::Search;
use crate::makers::{self, Flight};
use crate::math::{short, Vector};
use crate::pig::{pig_mut, Load, Pig};
use crate::thing::{set_moving, Kind};
use crate::weapons;
use crate::world::{ThingId, Wish, World};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Vehicle {
    /// The pig it takes to another place.
    pub passenger: Option<ThingId>,
    /// Where a plane goes, and how far in each step.
    pub target: [i16; 3],
    pub way: [i16; 3],
    pub crew: Vec<ThingId>,
    /// 0 to 4. The first and the last carry pigs as others carry shells.
    pub sort: i32,
    /// 3 for a wreck. The others are not settled.
    pub state: i32,
    pub load: Load,
    pub gun: Gun,
    /// The sound of its engine, and how loud that gets.
    pub sound: Option<i32>,
    pub loudness: i16,
    /// How many pigs fit in.
    pub seats: i32,
    /// Width, height and length of what its wheels stand on.
    pub frame: [i32; 3],
    pub turret: Option<ThingId>,
    /// Keeps a burst away from what is behind it.
    pub shields: bool,
    /// What it was told in the step before.
    pub told_before: u16,
    /// What drives it, and what raises its gun.
    pub motors: [Motor; 2],
    /// Its motor sounds as in water.
    pub is_wet: bool,
    /// Steps it has been in deep water.
    pub in_water: i32,
    /// It was driven and has not come to rest on its wheels yet.
    pub unsettled: bool,
    /// By how much it turns in each step while an explosion throws it, 0 before that is drawn.
    pub whirls: i32,
    /// How it leans when it is driven or turned, and rocks in water. Only seen.
    pub sway: Sway,
    /// What it stands on: other things, or the ground.
    pub on_things: bool,
    pub on_ground: bool,
    pub speed: i32,
    pub heading: i32,
    pub goal: [i16; 3],
    pub flight: Option<Flight>,
}

/// Angles by which a vehicle is drawn askew: from driving and turning, and from the waves, which rock it to and fro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sway {
    pub driving: i16,
    pub turning: i16,
    pub waves: [i16; 2],
    pub rocks_back: [bool; 2],
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Building {
    pub crew: Vec<ThingId>,
    pub sort: i32,
    /// 1 once it begins to fall.
    pub falls: i32,
    pub load: Load,
    pub gun: Gun,
    pub seats: i32,
    pub tile: [u8; 2],
    pub turret: Option<ThingId>,
    /// What it was told in the step before, and what turns it and raises its gun.
    pub told_before: u16,
    pub motors: [Motor; 2],
}

/// Is heard while it runs, louder and higher for the first second, and dies away after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Motor {
    pub runs_for: u16,
    pub rests_for: u16,
    pub sound: Option<i32>,
}

/// Where a gun points, and what it was last told: up and down have a bit each, and by how much.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gun {
    pub rise: i16,
    pub told: u16,
    pub up: i32,
    pub down: i32,
    pub left: i32,
    pub right: i32,
    /// Only vehicles go anywhere.
    pub ahead: i32,
    pub back: i32,
}

impl Gun {
    pub(crate) const UP: u16 = 0x10;
    pub(crate) const DOWN: u16 = 0x20;
    pub(crate) const AHEAD: u16 = 1;
    pub(crate) const BACK: u16 = 2;
    pub(crate) const LEFT: u16 = 4;
    pub(crate) const RIGHT: u16 = 8;

    /// What it is told in a step holds for that step only.
    pub(crate) fn forget(&mut self) -> u16 {
        (self.up, self.down, self.left, self.right, self.ahead, self.back) = (0, 0, 0, 0, 0, 0);
        std::mem::take(&mut self.told)
    }

    fn turn(&mut self, by: i32, reach: std::ops::RangeInclusive<i16>) {
        self.rise = self.rise.wrapping_add(by as i16).max(*reach.start()).min(*reach.end());
        if by > 0 {
            self.told |= Gun::UP;
            self.up = by;
        } else {
            self.told |= Gun::DOWN;
            self.down = by;
        }
    }
}

#[track_caller]
pub fn vehicle_mut(world: &mut World, id: ThingId) -> &mut Vehicle {
    match &mut world.thing_mut(id).kind {
        Kind::Vehicle(vehicle) => vehicle,
        other => panic!("not a vehicle: {other:?}"),
    }
}

#[track_caller]
pub fn building_mut(world: &mut World, id: ThingId) -> &mut Building {
    match &mut world.thing_mut(id).kind {
        Kind::Building(building) => building,
        other => panic!("not a building: {other:?}"),
    }
}

/// Raises or lowers its gun.
pub fn aim(world: &mut World, id: ThingId, by: i32) {
    if by == 0 {
        return;
    }
    let pig = world.battle.player.pig.expect("nobody's turn");
    let can_aim = weapons::hold(pig_mut(world, pig).weapon).can_aim;
    let (gun, reach) = match &mut world.thing_mut(id).kind {
        Kind::Vehicle(vehicle) => (&mut vehicle.gun, 0..=if matches!(vehicle.sort, 1 | 3) { 0x400 } else { 0 }),
        Kind::Building(building) => (&mut building.gun, match building.sort { 0 => 0..=0x200, 3 => -0x200..=0x200, _ => 0..=0 }),
        other => panic!("no gun on {other:?}"),
    };
    if can_aim { gun.turn(by, reach) } else { gun.rise = 0 }
    makers::carry_gun(world, id);
}

/// Turns by hand what a pig sits in.
pub fn turn(world: &mut World, id: ThingId, by: i32) {
    match &mut world.thing_mut(id).kind {
        Kind::Vehicle(vehicle) => {
            let gun = &mut vehicle.gun;
            match by / 2 {
                0 => {}
                by if by > 0 => (gun.told, gun.right) = (gun.told | Gun::RIGHT, by),
                by => (gun.told, gun.left) = (gun.told | Gun::LEFT, by),
            }
        }
        Kind::Building(_) => crate::guns::turn_building(world, id, by),
        _ => {}
    }
}

/// Brings the gun to where it is when a weapon is taken out, or puts it down.
pub fn set_aim(world: &mut World, id: ThingId, out: bool, weapon: i32) {
    const READY: i32 = 0x200;
    let (rise, stays_down) = match &world.thing(id).kind {
        Kind::Vehicle(vehicle) => (vehicle.gun.rise, false),
        Kind::Building(building) => (building.gun.rise, matches!(weapon, 0x2d | 0x2e)),
        _ => return,
    };
    aim(world, id, if out && !stays_down { READY } else { 0 } - i32::from(rise));
}

/// A pig is no longer in it.
pub fn part(world: &mut World, id: ThingId, pig: ThingId) {
    if !world.exists(id) {
        return;
    }
    match &mut world.thing_mut(id).kind {
        Kind::Vehicle(vehicle) => {
            if vehicle.crew.is_empty() {
                return;
            }
            if let (0 | 4, Some(seats)) = (vehicle.sort, vehicle.load.0.first_mut()) {
                if seats.count > 0 {
                    seats.count -= 1;
                }
            }
            let Some(seat) = vehicle.crew.iter().position(|&other| other == pig) else { return };
            vehicle.crew.remove(seat);
            // The engine would stop with the last one, but the last one always sits in front, and there nobody asks.
            if seat > 0 && vehicle.crew.is_empty() {
                if let Some(sound) = vehicle.sound {
                    world.wish(Wish::EndSound(sound));
                }
            }
        }
        Kind::Building(building) => {
            if let Some(seat) = building.crew.iter().position(|&other| other == pig) {
                building.crew.remove(seat);
            }
        }
        other => panic!("nobody is in {other:?}"),
    }
}

/// A pig that is in a vehicle or building stands where that is from now on, and what it touches there makes room.
pub fn get_out(world: &mut World, id: ThingId) {
    const EDGE: i32 = 0x20;
    const SLIDE: i32 = 0x1a;
    const IN_WATER: i32 = 6;
    crate::firing::pose_now(world, id);
    world.battle.waits_for_fall = false;
    let pig = pig_mut(world, id);
    let was_vehicle = pig.state == Pig::ABOARD[0];
    (pig.state, pig.inside, pig.is_firing) = (0, None, false);
    world.thing_mut(id).body.hollow = false;
    if was_vehicle {
        let thing = world.thing(id);
        let [x, y, z] = thing.place();
        let Shape::Box { half, .. } = thing.body.shape else { panic!("a pig without a box") };
        let stands = (world.ground.height(x, z) as i16).wrapping_add(short(half.y));
        if i32::from(y) < i32::from(stands) + EDGE {
            world.thing_mut(id).set_height(stands);
            if world.ground.is_wall(x, z) {
                world.busy = true;
                pig_mut(world, id).slides_for = SLIDE;
            }
        }
        if world.is_water(x, z) {
            crate::motion::swim(world, id);
            pig_mut(world, id).swims_for = IN_WATER;
        } else {
            push_apart(world, Some(id));
            world.hold_turn();
        }
    } else if push_apart(world, Some(id)) {
        world.hold_turn();
    }
    let at_play = world.battle.player.pig.expect("nobody's turn");
    if at_play == id {
        world.drop_weapon();
    } else if was_vehicle {
        pig_mut(world, at_play).has_finished = true;
        crate::pig::take_weapon(world, id, 0);
    }
}

/// Is in it now, and is neither seen nor touched. `aboard`: its state in one of these.
pub fn get_in(world: &mut World, id: ThingId, aboard: i32) {
    let shell = crate::pig::shell(world, id);
    let pig = pig_mut(world, id);
    let Some(shell) = shell else {
        // What it climbs into is gone. Whoever is hit on the way in is put out at once, so this should not come to pass; the original
        // would stop with a fault. The pig stays outside.
        pig.is_firing = false;
        world.thing_mut(id).body.hollow = false;
        if world.is_at_play(id) {
            world.drop_weapon();
        }
        return;
    };
    pig.state = aboard;
    let heading = world.thing(shell).angles()[1];
    let thing = world.thing_mut(id);
    (thing.active, thing.body.hollow) = (false, true);
    thing.set_angles([0, heading, 0]);
    if world.is_at_play(id) {
        world.drop_weapon();
    } else if aboard == Pig::ABOARD[0] {
        let at_play = world.battle.player.pig.expect("nobody's turn");
        pig_mut(world, at_play).has_finished = true;
        crate::pig::take_weapon(world, id, 0);
    }
}

/// Pigs that stand in something are thrown out of it, and those with nothing below them fall. Whether any did. The disguise
/// of `newcomer` does not count.
pub fn push_apart(world: &mut World, newcomer: Option<ThingId>) -> bool {
    /// So much may overlap, and so far down there has to be something.
    const SLACK: f32 = 32.0;
    const SPEED: u32 = 0x20;
    const STEEP: i32 = 0x200;
    let search = |world: &mut World, id: ThingId, mut body: Body| -> Vec<Option<ThingId>> {
        let found = Search { world, me: id, is_burst: false, before: None, lifts: false }.all(&mut body);
        if let Some(surface) = found.surface {
            world.underfoot = surface;
        }
        found.meetings.into_iter().map(|meeting| meeting.with).collect()
    };
    let mut any = false;
    for id in world.pigs.clone() {
        let pig = pig_mut(world, id);
        if matches!(pig.state, Pig::DEAD | 3 | 4 | Pig::DIES | Pig::LEAVES | Pig::GONE) || pig.is_disguised {
            continue;
        }
        let place = world.thing(id).place();
        let body = world.thing(id).body.clone();
        if search(world, id, body.clone()).is_empty() {
            let mut lower = body;
            lower.place.y -= SLACK;
            if search(world, id, lower).is_empty() {
                crate::motion::fall(world, id);
                any = true;
            }
            continue;
        }
        let Shape::Box { half, .. } = body.shape else { panic!("a pig without a box") };
        let mut smaller = body;
        let sides = half - Vector::new(SLACK, SLACK, SLACK);
        smaller.shape = Shape::of_sides(sides + sides);
        let touched = search(world, id, smaller);
        world.thing_mut(id).body.shape = Shape::of_sides(half + half);
        let disguise = newcomer.and_then(|newcomer| pig_mut(world, newcomer).disguise);
        for other in touched.into_iter().flatten() {
            let its = world.thing(other).place();
            let (thrown, rise, heading) = match world.thing(other).kind {
                Kind::Pig(_) => {
                    set_moving(world, other);
                    let is_same = its[0] == place[0] && its[2] == place[2];
                    let heading = if is_same { world.random.draw() & 0xfff } else { heading_and_rise(place, its)[0] };
                    (other, STEEP, heading)
                }
                Kind::Ammunition(_) => continue,
                _ if disguise == Some(other) => continue,
                _ => {
                    set_moving(world, id);
                    let [heading, rise] = if its == place { [world.random.draw() & 0xfff, STEEP] } else { heading_and_rise(its, place) };
                    (id, rise, heading)
                }
            };
            world.thing_mut(thrown).throw(SPEED, rise, heading);
            any = true;
            world.sound_at(0x5a, 100, 100, its);
        }
    }
    any
}
