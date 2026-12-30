//! What happens in the battle when a turn begins: crates that come back, pigs that come back to life, gifts for a computer that
//! does nothing.

use crate::arrivals::come_down;
use crate::pickup::{self, Plan, Sort, NEVER};
use crate::pig::{pig_mut, Item, Load, Pig};
use crate::stage::State;
use crate::thing::Kind;
use crate::turns::{alive, end_battle, state_of};
use crate::world::{ThingId, View, Wish, World};

/// Crates that come down by chance, apart from those of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Supplies {
    /// The first turn with one, `None` for never.
    pub from: Option<i32>,
    /// One turn in so many has one.
    pub chance: i32,
    /// No more than so many come in a battle, and none while so many crates lie about.
    pub most: i32,
    pub most_about: i32,
    pub dropped: i32,
}

impl Default for Supplies {
    fn default() -> Self {
        Supplies { from: None, chance: -1, most: 0, most_about: 20, dropped: 0 }
    }
}

pub(crate) fn begin_events(world: &mut World) {
    if world.battle.ends_after.is_some_and(|last| last < world.battle.round) {
        crate::turns::next_side(world);
        end_battle(world);
        world.stage.begins_turn = false;
    }
    if world.stage.state == State::Over {
        return;
    }
    encourage(world);
    if !std::mem::replace(&mut world.stage.scores_shown, true) {
        show_scores(world);
    }
    drop_crates(world);
    bring_back_pigs(world);
    drop_supplies(world);
}

/// A computer that has passed its turn some times in a row gets something to do something with: a crate comes down where its
/// pig stands.
fn encourage(world: &mut World) {
    /// How often it has to pass for each gift, and what is in it.
    const GIFTS: [(i16, i32, i32); 4] = [(4, 0x1d, Item::ENDLESS), (3, 0x39, 2), (3, 0x32, Item::ENDLESS), (2, PLANES, 5)];
    /// The call for help from planes.
    const PLANES: i32 = 0x3a;
    let seat = &world.stage.players[world.stage.at_play];
    if world.battle.crates_return || world.stage.state != State::NextPlayer || !seat.by_computer {
        return;
    }
    let Some(id) = seat.pig else { return };
    let pig = pig_mut(world, id);
    let (passes, given, kinds) = (pig.passes, pig.gifts, pig.load.0.len());
    if kinds >= Load::ROOM || world.pickups.len() as i32 >= world.battle.supplies.most_about {
        return;
    }
    let Some(&(wanted, contents, count)) = usize::try_from(given).ok().and_then(|given| GIFTS.get(given)) else { return };
    if passes != wanted {
        return;
    }
    let place = world.thing(id).place();
    let returns_in = world.battle.turn as i16;
    drop_from_above(world, Sort::Weapons, contents, count, returns_in, place);
    let pig = pig_mut(world, id);
    (pig.gifts, pig.passes) = (given + 1, 0);
    if contents == PLANES {
        world.stage.planes_called = true;
    }
}

fn drop_from_above(world: &mut World, sort: Sort, contents: i32, count: i32, returns_in: i16, place: [i16; 3]) -> ThingId {
    let number = match sort {
        Sort::Health => 0x15,
        Sort::MoreWeapons => 0x16,
        _ => 0x14,
    };
    pickup::create(world, Plan { number, sort, floats: true, contents, count, returns_in, comes_in: 0, waits: false, place, angle: 0 })
}

/// Every round begins with the table of points. After the last regular one hardly any health is left to anybody.
fn show_scores(world: &mut World) {
    const LITTLE: i32 = 0x80;
    if !world.battle.training {
        world.wish(Wish::Scores { time: 400, priority: 3 });
    }
    if world.battle.last_round != Some(world.battle.round) {
        return;
    }
    for id in world.pigs.clone() {
        let has_owner = pig_mut(world, id).owner.is_some();
        let thing = world.thing_mut(id);
        if has_owner && thing.health > 0 {
            thing.health = LITTLE;
        }
    }
}

/// Something comes from the sky, and the camera shows it.
fn show_arrival(world: &mut World, id: ThingId, view: View) {
    world.stage.pigs_float = true;
    world.look_at(Some(id));
    world.view(view, view == View::Portrait);
    world.battle.shows_event = true;
}

/// The crates whose turn it is come down.
fn drop_crates(world: &mut World) {
    for id in world.pickups.clone() {
        let Kind::Pickup(crate_) = &world.thing(id).kind else { continue };
        if crate_.returns_in == NEVER || i32::from(crate_.returns_in) > world.battle.turn {
            continue;
        }
        pickup::drop(world, id);
        show_arrival(world, id, View::Target);
    }
}

/// Pigs come back to life as long as their side does not have too many.
fn bring_back_pigs(world: &mut World) {
    const MOST: usize = 7;
    const NOT_YET: u16 = u16::MAX;
    for id in world.pigs.clone() {
        let pig = pig_mut(world, id);
        let (number, owner) = (pig.number, pig.owner);
        let Some(owner) = owner else { continue };
        let is_due = number != NOT_YET && i32::from(number as i16) <= world.battle.turn;
        if state_of(world, id) != Pig::DEAD || !is_due || alive(world, owner) >= MOST {
            continue;
        }
        come_down(world, id);
        show_arrival(world, id, View::Portrait);
        let word = (world.random.draw() & 3) + 0x18;
        world.wish(Wish::Brag(word));
    }
}

/// A crate with something in it by chance. It is meant for dry land, but the original asks the question the wrong way round:
/// it only comes down where the ground is none that has water, and there is some nevertheless.
fn drop_supplies(world: &mut World) {
    const WIDTH: i32 = 0x6000;
    const HIGH: i16 = 0xc00;
    let Some(from) = world.battle.supplies.from else { return };
    let supplies = world.battle.supplies;
    if world.battle.turn < from || supplies.dropped >= supplies.most || world.random.below(supplies.chance) != 0 {
        return;
    }
    if world.pickups.len() as i32 >= supplies.most_about {
        return;
    }
    let x = (world.random.below(WIDTH) - WIDTH / 2) as i16;
    let z = (world.random.below(WIDTH) - WIDTH / 2) as i16;
    let is_soft = matches!(world.ground.tile(x, z).kind, 4 | 11);
    if is_soft || !world.is_water(x, z) {
        return;
    }
    let sort = if world.random.draw() & 3 == 0 { Sort::Health } else { Sort::MoreWeapons };
    let place = [x, (world.ground.height(x, z) as i16).wrapping_add(HIGH), z];
    let id = drop_from_above(world, sort, pickup::ANY, pickup::ANY, NEVER, place);
    world.battle.supplies.dropped += 1;
    if !world.stage.pigs_float {
        show_arrival(world, id, View::Target);
    }
}
