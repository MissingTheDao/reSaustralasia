//! What a mission wants from its things. The game has no scripts: every thing has at most one order, and orders of one group
//! belong together.

use crate::math::{short, whole};
use crate::pickup::{self, Plan, Sort, NEVER};
use crate::pig::Pig;
use crate::thing::{cell, enter_cell, leave_cell, Kind};
use crate::world::{ThingId, Wish, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    pub code: u16,
    pub group: u8,
    /// Depends on the code: what is in a crate, points, or the group that is waited for.
    pub argument: u8,
    pub count: u8,
    /// Column and row of a tile.
    pub target: [i32; 2],
}

/// The codes. Those up to 4 are carried out when the thing is gone, those of a group when the last of it is.
mod code {
    pub const CRATE_WHEN_GONE: u16 = 1;
    pub const MEDAL_WHEN_GONE: u16 = 2;
    pub const POINTS_WHEN_GONE: u16 = 4;
    pub const CRATE_WHEN_THERE: u16 = 7;
    pub const MEDAL_WHEN_THERE: u16 = 8;
    pub const NOTHING_WHEN_THERE: u16 = 9;
    pub const CRATE_AFTER_GROUP: u16 = 13;
    pub const MEDAL_AFTER_GROUP: u16 = 14;
    pub const POINTS_AFTER_GROUP: u16 = 16;
    pub const OTHERS_AFTER_GROUP: u16 = 18;
    pub const WAKE_GROUP: [u16; 2] = [20, 21];
    pub const WAKE_AFTER_GROUP: [u16; 2] = [22, 23];
}

/// Contents of a crate that holds health.
pub const HEALTH: u8 = 0xff;

const CRATE: i32 = 0x14;
const HEALTH_CRATE: i32 = 0x15;
const MEDAL: i32 = 0x17;

/// Remarks of the pig.
mod remark {
    pub const WEAPONS: i32 = 4;
    pub const HEALTH: i32 = 5;
    pub const MEDAL: i32 = 6;
    pub const POINTS_LOST: i32 = 7;
    pub const WEAPONS_FOUND: i32 = 8;
    pub const MEDAL_FOUND: i32 = 9;
}

impl Order {
    pub fn new(code: u16, group: u8, argument: u8, count: u8, [x, z]: [i16; 2]) -> Order {
        Order { code, group, argument, count, target: [x, z].map(tile_of) }
    }

    fn holds_health(&self) -> bool {
        self.argument == HEALTH
    }

    /// The middle of the target.
    fn middle(&self) -> [i16; 2] {
        self.target.map(|tile| (tile * 0x200 - 0x3f00) as i16)
    }
}

fn tile_of(v: i16) -> i32 {
    (i32::from(v) + 0x4000) >> 9
}

/// The gift an order speaks of.
fn gift(order: Order, is_medal: bool) -> (i32, Sort, i32) {
    if is_medal {
        (MEDAL, Sort::Medal, i32::from(order.argument))
    } else if order.holds_health() {
        (HEALTH_CRATE, Sort::Health, 0)
    } else {
        (CRATE, Sort::Weapons, i32::from(order.argument))
    }
}

fn make_gift(world: &mut World, order: Order, is_medal: bool, [x, z]: [i16; 2], comes_in: i8) -> ThingId {
    let (number, sort, contents) = gift(order, is_medal);
    let height = world.ground.height(x, z) as i16;
    pickup::create(world, Plan {
        number,
        sort,
        floats: true,
        contents,
        count: i32::from(order.count),
        returns_in: NEVER,
        comes_in,
        waits: comes_in == 0,
        place: [x, height, z],
        angle: 0,
    })
}

fn remark(world: &mut World, about: i32) {
    if !world.battle.talks() {
        world.comment_by_lot(about);
    }
}

/// A thing has come to another tile: its order may be to be there, and it may belong to another square of the net.
pub fn moved(world: &mut World, id: ThingId) {
    let thing = world.thing(id);
    if let Kind::Pig(pig) = &thing.kind {
        if pig.finds_mines() {
            crate::mines::search(world, id, true);
        }
    }
    let thing = world.thing(id);
    let [x, _, z] = thing.place();
    if thing.cell != u16::MAX {
        if let Some(order) = thing.order {
            if (code::CRATE_WHEN_THERE..=code::NOTHING_WHEN_THERE).contains(&order.code) && is_there(world, id, order) {
                arrive(world, order, [x, z]);
                world.thing_mut(id).order = None;
            }
        }
        if world.thing(id).cell != cell(x, z) {
            leave_cell(world, id);
            enter_cell(world, id);
        }
    }
    world.thing_mut(id).last_seen = [x, z];
}

/// On the tile of its order, and on the ground there. Of the pigs only the one whose turn it is counts.
fn is_there(world: &World, id: ThingId, order: Order) -> bool {
    let thing = world.thing(id);
    let [x, y, z] = thing.place();
    if [x, z].map(tile_of) != order.target {
        return false;
    }
    let crate::body::Shape::Box { half, .. } = thing.body.shape else { panic!("a thing with an order has no box") };
    let ground = i32::from(world.ground.height(x, z) as i16);
    i32::from(y) < ground + 0x20 + whole(half.y) as i32
        && (!matches!(thing.kind, Kind::Pig(_)) || world.battle.player.pig == Some(id))
}

fn arrive(world: &mut World, order: Order, place: [i16; 2]) {
    let is_medal = match order.code {
        code::CRATE_WHEN_THERE => false,
        code::MEDAL_WHEN_THERE => true,
        _ => return,
    };
    let gift = make_gift(world, order, is_medal, place, 50);
    world.hold_turn();
    remark(world, match is_medal {
        true => remark::MEDAL_FOUND,
        false if order.holds_health() => remark::HEALTH,
        false => remark::WEAPONS_FOUND,
    });
    world.battle.waits_for_fall = true;
    let Kind::Pickup(gift) = &mut world.thing_mut(gift).kind else { unreachable!() };
    gift.watched = true;
    if let Some(pig) = world.battle.player.pig {
        crate::motion::gesture(world, pig, 14);
    }
}

/// A thing is gone, or was taken: carries out its order.
pub fn gone(world: &mut World, id: ThingId) {
    let Some(order) = world.thing(id).order else { return };
    let was_last = || {
        !world.order.iter().any(|&other| other != id && world.thing(other).order.is_some_and(|o| o.group == order.group))
    };
    match order.code {
        code::CRATE_WHEN_GONE | code::MEDAL_WHEN_GONE => leave_gift(world, order, order.code == code::MEDAL_WHEN_GONE),
        code::POINTS_WHEN_GONE => take_points(world, order),
        code::CRATE_AFTER_GROUP..=code::OTHERS_AFTER_GROUP if was_last() => match order.code {
            code::CRATE_AFTER_GROUP | code::MEDAL_AFTER_GROUP => {
                leave_gift(world, order, order.code == code::MEDAL_AFTER_GROUP)
            }
            code::POINTS_AFTER_GROUP => take_points(world, order),
            _ => {}
        },
        c if code::WAKE_GROUP.contains(&c) || code::WAKE_AFTER_GROUP.contains(&c) && was_last() => {
            wake(world, id, order.argument);
        }
        _ => {}
    }
    world.thing_mut(id).order = None;
}

/// Something is to come down at the target.
fn leave_gift(world: &mut World, order: Order, is_medal: bool) {
    make_gift(world, order, is_medal, order.middle(), 0);
    world.hold_turn();
    remark(world, match is_medal {
        true => remark::MEDAL,
        false if order.holds_health() => remark::HEALTH,
        false => remark::WEAPONS,
    });
}

fn take_points(world: &mut World, order: Order) {
    let pig = current_pig(world);
    pig.points = pig.points.wrapping_sub(i16::from(order.argument));
    remark(world, remark::POINTS_LOST);
}

fn current_pig(world: &mut World) -> &mut Pig {
    let pig = world.battle.player.pig.expect("nobody's turn");
    crate::pig::pig_mut(world, pig)
}

/// Everything in a group appears; what lies in it comes down from the air above the thing that is gone.
fn wake(world: &mut World, id: ThingId, group: u8) {
    /// How far above it.
    const DROP: i16 = 0xc00;
    let height = short(world.thing(id).body.place.y).wrapping_add(DROP);
    for other in world.order.clone() {
        let training = world.battle.training;
        let thing = world.thing_mut(other);
        if thing.order.is_none_or(|order| order.group != group) {
            continue;
        }
        if let Kind::Pickup(pickup) = &mut thing.kind {
            pickup.waits = true;
            let teaches = training && pickup.sort != Sort::Health;
            thing.order = None;
            thing.set_height(height);
            if teaches {
                pickup::teach_before_taking(world, other);
            }
            current_pig(world).load.0.clear();
        } else {
            thing.active = true;
            thing.body.hollow = false;
        }
    }
}

/// The training camp explains the first mine that is laid where one can see it.
pub fn see_mine(world: &mut World) {
    const EXPLAINS: i32 = 2;
    if world.battle.lesson.hint || world.battle.voice == EXPLAINS {
        return;
    }
    world.wish(Wish::Message { text: crate::world::Text::Plain(0xe6), time: 1000, priority: 5 });
    world.wish(Wish::Speech { number: 0x15 });
    world.battle.lesson.hint = true;
}
