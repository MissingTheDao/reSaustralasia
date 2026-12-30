//! How pigs come into the battle and go out of its lists: from the sky, out of hiding, for good.

use crate::angles::distance;
use crate::handling::take_in;
use crate::motion::{self, Act};
use crate::pig::{pig_mut, Pig};
use crate::scenery;
use crate::thing::{set_moving, Kind};
use crate::vehicle;
use crate::world::{ThingId, Wish, World};

/// A pig that waits for its next life comes down on its parachute.
pub fn come_down(world: &mut World, id: ThingId) {
    const HIGH: i16 = 0xa00;
    let pig = pig_mut(world, id);
    if pig.state != Pig::DEAD {
        return;
    }
    let owner = pig.owner;
    if let (Some(start), Some(owner)) = (pig.start.take(), owner) {
        // Its place is free again for the next one.
        if let Some(start) = world.starts.iter_mut().filter(|start| start.side == owner).nth(start) {
            start.is_taken = false;
        }
    }
    pig_mut(world, id).number = u16::MAX;
    let thing = world.thing_mut(id);
    thing.active = true;
    thing.body.hollow = false;
    thing.body.stop();
    set_moving(world, id);
    world.thing_mut(id).raise(HIGH);
    world.wish(Wish::Sound { number: 9, volume: 70, pan: 0, pitch: 100, place: None, sort: 0 });
    motion::float(world, id, true);
}

/// Lets go of the parachute and falls the rest of the way.
pub fn drop_chute(world: &mut World, id: ThingId) {
    const IN_THE_AIR: usize = 9;
    let pig = pig_mut(world, id);
    if !pig.floats || pig.chute == 0 {
        return;
    }
    motion::start_legs(world, id, Act::endless(IN_THE_AIR));
    let thing = world.thing_mut(id);
    thing.fall();
    thing.body.release(crate::body::Pull::Parachute);
    pig_mut(world, id).chute = 0;
}

/// Before a pig is taken out of the world nobody may know it any more: its shot, what it sits in, the plane that carries it.
pub fn ends(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    let (shot, inside) = (pig.shot, pig.inside);
    if let Some(shot) = shot {
        if let Kind::Ammunition(shot) = &mut world.thing_mut(shot).kind {
            shot.owner = None;
        }
    }
    if let Some(shell) = inside {
        vehicle::part(world, shell, id);
    }
    for thing in world.order.clone() {
        if let Kind::Vehicle(vehicle) = &mut world.thing_mut(thing).kind {
            vehicle.passenger = vehicle.passenger.filter(|&passenger| passenger != id);
        }
    }
}

/// The pigs the map has marked begin the battle in the nearest building or vehicle, if there is one not too far away.
pub fn shelter_pigs(world: &mut World) {
    const FAR: i32 = 0x1000;
    let is_building = |world: &World, id: ThingId| matches!(world.thing(id).kind, Kind::Building(_));
    let is_vehicle = |world: &World, id: ThingId| matches!(world.thing(id).kind, Kind::Vehicle(_));
    let mut shells: Vec<ThingId> = world.order.iter().copied().filter(|&id| is_building(world, id) || is_vehicle(world, id)).collect();
    // Of two that are equally near a building counts.
    shells.sort_by_key(|&id| is_vehicle(world, id));
    for id in world.pigs.clone() {
        if !pig_mut(world, id).sheltered {
            continue;
        }
        let place = world.thing(id).place();
        let (mut nearest, mut found) = (FAR, None);
        for &shell in &shells {
            let away = distance(place, world.thing(shell).place());
            if away < nearest {
                (nearest, found) = (away, Some(shell));
            }
        }
        let Some(shell) = found else {
            pig_mut(world, id).sheltered = false;
            continue;
        };
        let state = Pig::ABOARD[usize::from(is_building(world, shell))];
        let thing = world.thing_mut(id);
        thing.body.hollow = true;
        thing.active = false;
        let pig = pig_mut(world, id);
        (pig.inside, pig.state) = (Some(shell), state);
        take_in(world, shell, id);
    }
}

/// The computer's pigs that have a disguise with them begin the battle in it, unless they begin it inside of something.
pub fn disguise_pigs(world: &mut World) {
    const DISGUISE: i32 = 0x37;
    for id in world.pigs.clone() {
        let pig = pig_mut(world, id);
        if !pig.by_computer || pig.sheltered {
            continue;
        }
        let mut i = 0;
        while let Some(item) = pig_mut(world, id).load.0.get(i) {
            if item.weapon == DISGUISE {
                scenery::disguise(world, id);
            }
            i += 1;
        }
    }
}
