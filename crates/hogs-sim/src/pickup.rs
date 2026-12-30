//! Crates, drums and medals: they lie about or come down by parachute, are taken by pigs and vehicles, or blow up.

use crate::body::{Body, Pull, Shape};
use crate::clouds::Known;
use crate::math::Vector;
use crate::pig::{self, Item, Load};
use crate::thing::{enter_cell, hang_parachute, loosen_above, set_moving, set_resting, Kind, Thing};
use crate::world::{Text, ThingId, View, Wish, World};

#[derive(Debug, Clone, PartialEq)]
pub struct Pickup {
    pub sort: Sort,
    /// Hangs on its parachute, or is to.
    pub floats: bool,
    pub parachute: Option<ThingId>,
    /// Steps since it was taken, -1 before that.
    pub taken_for: i8,
    /// Steps until it comes down.
    pub comes_in: i8,
    /// Steps since it came to the ground, counted down.
    pub landed: i8,
    /// Comes down when the mission wants it.
    pub waits: bool,
    /// The battle waits for it to reach the ground.
    pub watched: bool,
    pub trapped: bool,
    /// The weapon in it, or [`ANY`].
    pub contents: i32,
    pub count: i32,
    /// The turn it comes back in, or [`NEVER`].
    pub returns_in: i16,
    /// How a medal turns: where it is, how fast, and the step of its dance.
    pub angle: i32,
    pub swing: i32,
    pub dance: i32,
    /// Steps until the parachute stops being a brake.
    pub brakes: i32,
    /// Where it comes back to.
    pub home: [i16; 3],
    /// Steps it goes on sinking for.
    pub sinks: i16,
}

/// The contents are drawn when the crate is opened.
pub const ANY: i32 = -1;
pub const NEVER: i16 = -1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Weapons,
    Health,
    MoreWeapons,
    Medal,
    Drum,
    GasDrum,
}

/// Number of the first pickup in the list of all things.
const FIRST: i32 = 0x14;
/// How far above its home a crate begins to fall.
const DROP: i16 = 0xa00;
/// Smallest health that still holds a crate together.
const FRAGILE: i32 = 0x80;
/// Nothing gets farther out than this.
const BORDER: i16 = 0x3e00;
/// Where a floating crate is held back.
const FENCE: i16 = 0x3000;

/// What is drawn for a crate with [`ANY`] weapon in it.
const DRAWN: [i32; 31] = [
    6, 5, 8, 9, 10, 14, 15, 16, 17, 18, 20, 21, 22, 24, 25, 26, 28, 29, 31, 32, 33, 34, 35, 36, 37, 38, 50, 56, 57, 58, 59,
];

/// What stands in for a weapon in the beginners' game.
fn simple(weapon: i32) -> i32 {
    match weapon {
        0x17..=0x1a | 0x22 | 0x39..=0x3b => 0x10,
        0x14 => 10,
        other => other,
    }
}

impl Sort {
    pub fn of_number(number: i32) -> Option<Sort> {
        use Sort::*;
        [Weapons, Health, MoreWeapons, Medal, Drum, GasDrum].get(usize::try_from(number - FIRST).ok()?).copied()
    }

    fn has_weapons(self) -> bool {
        matches!(self, Sort::Weapons | Sort::MoreWeapons)
    }

    pub(crate) fn is_drum(self) -> bool {
        matches!(self, Sort::Drum | Sort::GasDrum)
    }

    fn health(self) -> i32 {
        if self.is_drum() { 0xa00 } else { 0xf00 }
    }

    fn sides(self) -> [i32; 3] {
        match self {
            Sort::Weapons | Sort::MoreWeapons => [0xc0, 0xc0, 0x100],
            Sort::Health => [0x80, 0x80, 0x100],
            Sort::Medal => [0xc0, 0x180, 0xc0],
            Sort::Drum | Sort::GasDrum => [0x100, 0x180, 0x100],
        }
    }
}

/// What a new pickup is to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// Number in the list of all things.
    pub number: i32,
    pub sort: Sort,
    pub floats: bool,
    pub contents: i32,
    pub count: i32,
    pub returns_in: i16,
    pub comes_in: i8,
    pub waits: bool,
    pub place: [i16; 3],
    pub angle: i32,
}

fn pickup(world: &World, id: ThingId) -> &Pickup {
    match &world.thing(id).kind {
        Kind::Pickup(pickup) => pickup,
        other => panic!("not a pickup: {other:?}"),
    }
}

fn pickup_mut(world: &mut World, id: ThingId) -> &mut Pickup {
    match &mut world.thing_mut(id).kind {
        Kind::Pickup(pickup) => pickup,
        other => panic!("not a pickup: {other:?}"),
    }
}

pub fn create(world: &mut World, plan: Plan) -> ThingId {
    let Plan { sort, place, .. } = plan;
    let here = plan.returns_in == NEVER && plan.comes_in == 0 && !plan.waits;
    let mut body = Body::upright(60.0, Shape::of_sides(Vector::new(128.0, 128.0, 128.0)));
    body.resize(sort.sides());
    body.pull(Pull::Gravity);
    (body.grip, body.bounce) = (0.6, 0.1);
    body.place = Vector::of(place);
    let mut thing = Thing::new(plan.number, Kind::Pickup(Pickup {
        sort,
        floats: plan.floats,
        parachute: None,
        taken_for: -1,
        comes_in: plan.comes_in,
        landed: 0,
        waits: plan.waits,
        watched: false,
        trapped: false,
        contents: if world.battle.simple_weapons { simple(plan.contents) } else { plan.contents },
        count: plan.count,
        returns_in: plan.returns_in,
        angle: 0,
        swing: 0x40,
        dance: -50,
        brakes: 0,
        home: place,
        sinks: 0,
    }), body);
    thing.health = sort.health();
    thing.set_angles([0, plan.angle & 0xfff, 0]);
    let id = world.add(thing);
    if here && plan.floats {
        let chute = hang_parachute(world, place);
        pickup_mut(world, id).parachute = Some(chute);
    }
    if sort.has_weapons() && plan.contents == ANY && plan.count == ANY {
        let chance = world.battle.trap_chance;
        if chance != -1 && world.random.below(chance) == 0 {
            pickup_mut(world, id).trapped = true;
        }
    }
    enter_cell(world, id);
    if !here {
        let thing = world.thing_mut(id);
        thing.raise(DROP);
        thing.body.hollow = true;
    } else {
        world.thing_mut(id).active = true;
        if plan.floats {
            open_parachute(world, id);
        }
    }
    id
}

/// Lets it sink instead of fall.
fn open_parachute(world: &mut World, id: ThingId) {
    set_moving(world, id);
    let body = &mut world.thing_mut(id).body;
    body.release(Pull::Gravity);
    body.pull(Pull::Parachute);
    body.settles = false;
    pickup_mut(world, id).brakes = 45;
    world.wish(Wish::Sound { number: 9, volume: 70, pan: 0, pitch: 100, place: None, sort: 0 });
}

/// The last thing it does before it is taken out of the battle.
pub fn leave(world: &mut World, id: ThingId) {
    crate::mission::gone(world, id);
    loosen_above(world, id, true);
    world.look_away_from(id);
}

/// Puts it back to its home, high up and unseen, to come down again in a later turn.
fn send_home(world: &mut World, id: ThingId) {
    let turn = (world.battle.sides * 5 + world.battle.turn + (world.random.draw() & 7)) as i16;
    let thing = world.thing_mut(id);
    let Kind::Pickup(pickup) = &mut thing.kind else { panic!("not a pickup") };
    pickup.floats = true;
    pickup.sinks = 0;
    pickup.comes_in = 0;
    pickup.waits = false;
    pickup.taken_for = -1;
    pickup.returns_in = turn;
    pickup.brakes = 0;
    let [x, y, z] = pickup.home;
    let sort = pickup.sort;
    thing.health = sort.health();
    thing.body.place = Vector::of([x, y.wrapping_add(DROP), z]);
    thing.body.hollow = true;
    thing.active = false;
    set_resting(world, id);
    world.thing_mut(id).body.stop();
    world.look_away_from(id);
}

/// It is used up: comes back later, or is gone for good.
fn spend(world: &mut World, id: ThingId) {
    if world.battle.crates_return {
        send_home(world, id);
    } else {
        world.thing_mut(id).gone = true;
    }
}

/// Hurts it. Crates break, drums burn for a while before they blow up, medals bear everything.
pub fn hurt(world: &mut World, id: ThingId, damage: i32) {
    let sort = pickup(world, id).sort;
    if sort == Sort::Medal {
        return;
    }
    let thing = world.thing_mut(id);
    thing.health -= damage;
    if thing.health >= FRAGILE {
        return;
    }
    thing.health = 0;
    if !sort.is_drum() {
        blow_up(world, id);
        spend(world, id);
    } else if thing.countdown == 0 {
        world.wish(Wish::Puff { number: 0x13, on: Some(id), offset: [0; 3], rise: 0, heading: 0, mark: true });
        world.thing_mut(id).countdown = (world.random.draw() & 0xf) as i8 + 25;
    }
}

pub fn step(world: &mut World, id: ThingId) {
    let thing = world.thing_mut(id);
    let Kind::Pickup(pickup) = &mut thing.kind else { panic!("not a pickup") };
    if !thing.active && pickup.comes_in == 0 {
        return;
    }
    if pickup.sinks > 0 {
        pickup.sinks -= 1;
        let is_down = pickup.sinks == 0;
        thing.raise(-0x30);
        world.busy = true;
        if is_down {
            if world.battle.crates_return {
                world.thing_mut(id).body.stop();
                set_resting(world, id);
            }
            spend(world, id);
        }
        return;
    }
    if thing.body.moving && !hold_back(&mut thing.body) {
        blow_up(world, id);
        spend(world, id);
        return;
    }
    let Kind::Pickup(pickup) = &mut thing.kind else { unreachable!() };
    if pickup.taken_for != -1 {
        pickup.taken_for += 1;
        if pickup.taken_for > 12 {
            thing.gone = true;
        }
    }
    if pickup.comes_in > 0 {
        pickup.comes_in -= 1;
        let comes_now = pickup.comes_in == 0;
        world.busy = true;
        if comes_now {
            drop(world, id);
            world.look_at(Some(id));
            world.view(View::Target, false);
        }
    } else if !pickup.waits {
        if pickup.floats && thing.active {
            float(world, id);
        } else if pickup.sort == Sort::Medal {
            dance(world, id);
        }
    }
    let thing = world.thing_mut(id);
    let Kind::Pickup(pickup) = &mut thing.kind else { unreachable!() };
    if pickup.landed > 0 {
        pickup.landed -= 1;
    }
    let (sort, is_dead) = (pickup.sort, thing.health == 0);
    if thing.countdown <= 0 {
        return;
    }
    world.busy = true;
    if sort.is_drum() && is_dead {
        burn(world, id, sort);
    }
    let thing = world.thing_mut(id);
    thing.countdown -= 1;
    if thing.countdown != 0 {
        return;
    }
    if sort.is_drum() {
        blow_up(world, id);
        spend(world, id);
    } else {
        set_moving(world, id);
    }
}

/// Keeps a moving body over the map. `false`: it is out already.
fn hold_back(body: &mut Body) -> bool {
    let [x, y, z] = body.place.whole();
    let inside = -BORDER + 1..BORDER;
    if !inside.contains(&x) || !inside.contains(&z) || y <= -0x7fff || y == 0x7fff {
        return false;
    }
    if !(-FENCE..=FENCE).contains(&x) {
        body.place.x = f32::from(x.clamp(-FENCE, FENCE));
    }
    // A slip of the original: on this side, too, the body comes out at the other end of the map.
    if !(-FENCE..=FENCE).contains(&z) {
        body.place.z = f32::from(-FENCE);
    }
    true
}

/// One step on the parachute: it turns, and the parachute above it.
fn float(world: &mut World, id: ThingId) {
    let thing = world.thing_mut(id);
    let angle = (thing.angles()[1] + 0x40) & 0xfff;
    thing.set_angles([0, angle, 0]);
    let place = Vector::of(thing.place());
    let Kind::Pickup(pickup) = &mut thing.kind else { panic!("not a pickup") };
    let chute = pickup.parachute;
    let brakes_end = pickup.brakes == 1;
    if pickup.brakes > 0 {
        pickup.brakes -= 1;
    }
    if let Some(chute) = chute {
        let chute = world.thing_mut(chute);
        chute.body.place = place;
        chute.set_angles([0, angle, 0]);
    }
    if brakes_end {
        let thing = world.thing_mut(id);
        thing.body.release(Pull::Parachute);
        thing.fall();
        let_go(world, id);
    }
}

/// The parachute flies off.
fn let_go(world: &mut World, id: ThingId) {
    if let Some(chute) = pickup_mut(world, id).parachute.take() {
        world.thing_mut(chute).gone = true;
    }
}

/// A medal stands, spins faster and rises, and slows down and sinks again.
fn dance(world: &mut World, id: ThingId) {
    let [x, height, z] = world.thing(id).place();
    let ground = world.ground.height(x, z) as i16;
    let thing = world.thing_mut(id);
    let Kind::Pickup(pickup) = &mut thing.kind else { panic!("not a pickup") };
    let mut lift = 0;
    let step = pickup.dance;
    pickup.dance += 1;
    match step {
        ..=-1 | 50..=99 => {}
        0..=49 => {
            pickup.swing += 6;
            lift = if step > 24 { 3 } else { 0 };
        }
        100..=149 => {
            pickup.swing -= 6;
            lift = if step < 125 { -3 } else { 0 };
        }
        _ => {
            pickup.swing = 0x40;
            pickup.dance = -50;
        }
    }
    pickup.angle = (pickup.angle + pickup.swing) & 0xfff;
    let angle = (pickup.angle - 0x400) & 0xfff;
    if lift != 0 {
        thing.raise(lift);
    } else if step >= 150 && height < ground {
        thing.set_height(ground);
    }
    thing.body.set_rotation(crate::math::Matrix::of_angles_y_last([angle, 0, 0]));
}

/// A drum before it blows up: it shakes, and now and then something flies out of it.
fn burn(world: &mut World, id: ThingId, sort: Sort) {
    if sort == Sort::Drum {
        let shake = [(); 3].map(|_| (world.random.draw() & 0x1f) as i16 - 0x10);
        let thing = world.thing_mut(id);
        let place = thing.place();
        thing.body.place = Vector::of([0, 1, 2].map(|i| place[i].wrapping_add(shake[i])));
    }
    if world.random.draw() & 7 != 0 {
        return;
    }
    let place = world.thing(id).place();
    let heading = (world.random.draw() & 0xfff) as i16;
    let height = ((world.random.draw() & 0xff) as i16 - 0x80).wrapping_add(place[1]);
    world.wish(Wish::Puff { number: 10, on: None, offset: [place[0], height, place[2]], rise: 0, heading, mark: true });
    let pitch = (world.random.draw() & 0xf) as u8 + 95;
    world.sound_at(0x1b, 80, pitch, place);
}

/// Blows it up. It is out of the battle then.
fn blow_up(world: &mut World, id: ThingId) {
    let sort = pickup(world, id).sort;
    let thing = world.thing_mut(id);
    let place = thing.place();
    thing.active = false;
    thing.body.hollow = true;
    set_resting(world, id);
    match sort {
        Sort::Drum => world.burst(0x59, place, 0x800, 2400, 9600),
        Sort::GasDrum => world.burst(0x5e, place, 0x200, 0, 1920),
        _ => world.burst(0x57, place, 0x400, 1600, 3840),
    }
    if sort.is_drum() {
        let pitch = (world.random.draw() & 0xf) as u8;
        world.sound_at(12, 100, pitch + 95, place);
        let pitch = (world.random.draw() & 0xf) as u8;
        world.sound_at(8, 50, pitch + 105, place);
    } else {
        world.sound_at(12, 80, 100, place);
    }
    world.disturb_computer();
}

/// Gives what is in it to a pig.
fn give(world: &mut World, id: ThingId, taker: ThingId) {
    let Pickup { sort, contents, count, .. } = *pickup(world, id);
    let training = world.battle.training;
    let is_shown = Some(taker) == world.battle.player.pig && !training;
    if training {
        teach_after_taking(world, id);
    }
    match sort {
        Sort::Weapons | Sort::MoreWeapons => give_weapon(world, taker, contents, count, is_shown),
        Sort::Health => {
            let chance = world.random.draw() & 0xf;
            let mut points = match (contents, chance) {
                (ANY, ..10) => 10,
                (ANY, 10..15) => 20,
                (ANY, _) => 50,
                _ => count,
            };
            if training {
                points = 50;
            }
            pig::heal(world, taker, points << 7);
            if is_shown {
                let Kind::Pig(pig) = &world.thing(taker).kind else { panic!("a taker that is no pig") };
                let text = Text::With(172, pig.name + 0x30);
                show(world, text);
            }
        }
        Sort::Medal => {
            let Kind::Pig(pig) = &mut world.thing_mut(taker).kind else { panic!("a taker that is no pig") };
            pig.points = pig.points.wrapping_add(1);
            pig::sound_of_taking(world, taker);
        }
        Sort::Drum | Sort::GasDrum => {}
    }
    world.disturb_computer();
}

fn show(world: &mut World, text: Text) {
    world.wish(Wish::Message { text, time: 1000, priority: 3 });
}

fn give_weapon(world: &mut World, taker: ThingId, contents: i32, count: i32, is_shown: bool) {
    let (mut weapon, mut count) = (contents, count);
    if weapon == ANY {
        count = match world.random.below(10) {
            ..7 => 1,
            7..9 => 2,
            _ => 3,
        };
        weapon = DRAWN[world.random.below(DRAWN.len() as i32) as usize];
    }
    if world.battle.simple_weapons {
        weapon = simple(weapon);
    }
    if world.battle.training {
        count = Item::ENDLESS;
    }
    let text = if count == Item::ENDLESS { Text::Plain(name_of(weapon)) } else { Text::Times(name_of(weapon), count) };
    let mut has_it = false;
    let kinds = load_of(world, taker).0.len();
    for i in 0..kinds {
        let item = &mut load_of(world, taker).0[i];
        if item.weapon != weapon {
            continue;
        }
        has_it = true;
        let was_endless = item.count == Item::ENDLESS;
        if !was_endless {
            item.count = if count == Item::ENDLESS { count } else { item.count + count };
        }
        if is_shown {
            show(world, text);
        }
        if !was_endless {
            pig::sound_of_taking(world, taker);
        }
    }
    // The original says so even when it has just added to what was there.
    if kinds >= Load::ROOM {
        if is_shown {
            show(world, Text::Plain(171));
        }
        let place = world.thing(taker).place();
        world.sound_at(0x4f, 50, 100, place);
    } else if !has_it {
        let load = load_of(world, taker);
        load.0.push(Item { weapon, count, usable: true });
        load.sort();
        if is_shown {
            show(world, text);
        }
        pig::sound_of_taking(world, taker);
    }
}

fn load_of(world: &mut World, pig: ThingId) -> &mut Load {
    match &mut world.thing_mut(pig).kind {
        Kind::Pig(pig) => &mut pig.load,
        other => panic!("not a pig: {other:?}"),
    }
}

/// Number of the text with a weapon's name.
pub(crate) fn name_of(weapon: i32) -> i32 {
    match weapon {
        0..=0x2c => weapon + 96,
        0x2d..=0x31 => [106, 110, 127, 125, 124][weapon as usize - 0x2d],
        0x32..=0x42 => weapon + 91,
        _ => panic!("weapon {weapon} has no name"),
    }
}

/// The sergeant's words when the thing for a lesson comes down.
pub fn teach_before_taking(world: &mut World, id: ThingId) {
    let Pickup { contents, count, .. } = *pickup(world, id);
    let (words, done) = match (contents, count) {
        (7, _) => (Some((215, 6)), false),
        (11, _) => (Some((219, 10)), false),
        (0x13, 5) => (Some((221, 12)), false),
        (0x13, 10) => (Some((224, 15)), false),
        (0x13, _) => (None, false),
        (0x1d, _) => (Some((231, 22)), true),
        (0x25, _) => (Some((226, 17)), true),
        _ => return,
    };
    if let Some(words) = words {
        say(world, words);
    }
    let since = world.battle.clock;
    let lesson = &mut world.battle.lesson;
    (lesson.part, lesson.since, lesson.done) = (0, since, done);
}

/// The sergeant's words when it is taken.
fn teach_after_taking(world: &mut World, id: ThingId) {
    let Pickup { sort, contents, count, .. } = *pickup(world, id);
    let since = world.battle.clock;
    if sort == Sort::Health {
        let words = match count {
            10 => (227, 18),
            15 => (228, 19),
            20 => (232, 23),
            25 => (233, 24),
            _ => return,
        };
        say(world, words);
        let lesson = &mut world.battle.lesson;
        if matches!(count, 15 | 25) {
            (lesson.since, lesson.done) = (since, false);
        }
        if matches!(count, 15 | 20) {
            lesson.hint = false;
        }
        return;
    }
    if !sort.has_weapons() {
        return;
    }
    let words = match (contents, count) {
        (3, _) => Some((212, 3)),
        (7, _) => Some((217, 8)),
        (11, _) => Some((220, 11)),
        (0x13, 5) => Some((222, 13)),
        (0x13, 10) => Some((225, 16)),
        (0x1d, _) => Some((234, 25)),
        (0x25, _) => Some((229, 20)),
        _ => None,
    };
    if let Some(words) = words {
        say(world, words);
    }
    world.battle.lesson.done = true;
}

fn say(world: &mut World, (text, speech): (i32, i32)) {
    world.wish(Wish::Message { text: Text::Plain(text), time: 1000, priority: 5 });
    world.wish(Wish::Speech { number: speech });
}

/// Begins the way down.
pub(crate) fn drop(world: &mut World, id: ThingId) {
    let thing = world.thing_mut(id);
    thing.active = true;
    thing.body.hollow = false;
    open_parachute(world, id);
    let place = world.thing(id).place();
    let chute = hang_parachute(world, place);
    let pickup = pickup_mut(world, id);
    pickup.parachute = Some(chute);
    pickup.returns_in = NEVER;
    pickup.floats = true;
}

/// Drops all that wait for the mission's word. Whether there was one.
pub fn drop_waiting(world: &mut World) -> bool {
    let waiting: Vec<_> = world.pickups.iter().copied().filter(|&id| pickup(world, id).waits).collect();
    for (i, &id) in waiting.iter().enumerate() {
        drop(world, id);
        if i == 0 {
            world.look_at(Some(id));
            world.view(View::Target, false);
        }
        pickup_mut(world, id).waits = false;
    }
    !waiting.is_empty()
}

/// It has come down, on the ground or on something.
fn land(world: &mut World, id: ThingId) {
    let_go(world, id);
    let thing = world.thing_mut(id);
    thing.body.release(Pull::Parachute);
    thing.body.settles = true;
    let place = thing.place();
    world.burst(6, place, 1000, 1, 2);
    world.sound_at(0x1e, 30, 100, place);
    let pickup = pickup_mut(world, id);
    pickup.floats = false;
    pickup.landed = 125;
}

fn is_awaited_no_more(world: &mut World, id: ThingId) {
    if std::mem::take(&mut pickup_mut(world, id).watched) {
        world.battle.waits_for_fall = false;
    }
}

/// Meets the ground at `contact`.
pub fn hit_ground(world: &mut World, id: ThingId, contact: Vector) {
    /// Kinds of ground that swallow what falls on them.
    const SOFT: [u8; 2] = [4, 11];
    let thing = world.thing_mut(id);
    thing.body.clear = false;
    let [x, _, z] = thing.place();
    let kind = world.ground.tile(x, z).kind;
    let contact = contact.whole();
    if pickup(world, id).floats {
        land(world, id);
        world.thing_mut(id).fall();
    }
    world.thing_mut(id).body.stop();
    set_resting(world, id);
    is_awaited_no_more(world, id);
    if SOFT.contains(&kind) && world.is_water(contact[0], contact[2]) {
        let pitch = (world.random.draw() & 0x1f) as u8 + 95;
        world.sound_at(0x19, 80, pitch, contact);
        world.burst(14, contact, 1000, 1, 2);
        pickup_mut(world, id).sinks = 25;
        loosen_above(world, id, true);
        world.thing_mut(id).body.hollow = true;
    }
}

/// Meets another thing: a pig takes it, a vehicle takes it or sets it off.
pub fn hit_thing(world: &mut World, id: ThingId, other: ThingId) {
    is_awaited_no_more(world, id);
    let thing = world.thing_mut(id);
    thing.body.clear = false;
    let place = thing.place();
    let Pickup { sort, floats, trapped, .. } = *pickup(world, id);
    let known = Known::new(world, other);
    if floats {
        land_on(world, id, other);
    }
    let Some(other) = known.now(world) else { return };
    if floats && matches!(world.thing(other).kind, Kind::Pig(_) | Kind::Vehicle(_)) && !sort.is_drum() {
        return;
    }
    if world.thing(id).gone {
        return;
    }
    let taker = match &world.thing(other).kind {
        Kind::Effect(effect) if matches!(effect.number, 0x41..=0x5b | 0x62..=0x63) => {
            let damage = damage_from(world, other, id);
            return hurt(world, id, damage);
        }
        Kind::Pig(_) if sort.is_drum() => return,
        Kind::Vehicle(_) if sort.is_drum() => None,
        Kind::Pig(_) | Kind::Vehicle(_) if trapped => None,
        Kind::Pig(_) => Some(other),
        Kind::Vehicle(_) => driver(world, other),
        _ => return,
    };
    let Some(taker) = taker else {
        blow_up(world, id);
        return spend(world, id);
    };
    let Kind::Pig(pig) = &world.thing(taker).kind else { panic!("a taker that is no pig") };
    let has_room = pig.load.0.len() < Load::ROOM;
    if has_room || sort == Sort::Health || sort == Sort::Medal && !pig.by_computer {
        give(world, id, taker);
        world.burst(15, place, 1000, 1, 2);
    } else if matches!(world.thing(other).kind, Kind::Vehicle(_)) {
        blow_up(world, id);
    } else {
        return;
    }
    spend(world, id);
}

/// The first touch of a crate that still hangs on its parachute.
fn land_on(world: &mut World, id: ThingId, other: ThingId) {
    let sort = pickup(world, id).sort;
    let place = world.thing(id).place();
    let known = Known::new(world, other);
    let_go(world, id);
    world.thing_mut(id).fall();
    land(world, id);
    let Some(other) = known.now(world) else { return };
    let taker = match &world.thing(other).kind {
        Kind::Pig(_) => Some(other),
        Kind::Vehicle(_) => driver(world, other),
        _ => return,
    };
    if sort.is_drum() {
        // It is knocked away.
        let heading = world.random.draw() & 0xfff;
        world.thing_mut(id).throw(0x80, 0x200, heading);
        return world.sound_at(0x1d, 40, 100, place);
    }
    match taker {
        Some(taker) => give(world, id, taker),
        None => blow_up(world, id),
    }
    world.burst(15, place, 1000, 1, 2);
    if world.battle.crates_return {
        world.thing_mut(id).body.stop();
        set_resting(world, id);
    }
    spend(world, id);
}

/// The pig whose turn it is, if it sits in this vehicle.
fn driver(world: &World, vehicle: ThingId) -> Option<ThingId> {
    let Kind::Vehicle(vehicle) = &world.thing(vehicle).kind else { return None };
    world.battle.player.pig.filter(|pig| vehicle.crew.contains(pig))
}

/// What an effect does to a thing: all of it within 512 of its edge, less with the distance.
pub(crate) fn damage_from(world: &World, effect: ThingId, thing: ThingId) -> i32 {
    let (centre, target) = (world.thing(effect), world.thing(thing));
    let Kind::Effect(effect) = centre.kind else { panic!("not an effect") };
    let distance = crate::math::whole((target.body.place - centre.body.place).length()) as i32;
    let beyond = (distance - 0x200).max(0);
    let reach = crate::math::whole(effect.reach as f32 + target.body.shape.radius() - 512.0) as i32;
    if reach <= 0 {
        return effect.damage;
    }
    effect.damage + beyond.wrapping_mul(effect.damage).wrapping_mul(-3) / (reach << 2)
}
