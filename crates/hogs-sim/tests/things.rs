//! Things in a small world of our own. What these tests expect was worked out by hand from the rules, not taken from a run
//! of the original.

use hogs_sim::ammunition::{self, Contact, Launch, State, Touch, Trigger};
use hogs_sim::body::{Body, Pull, Shape};
use hogs_sim::ground::{Ground, Tile, SIDE};
use hogs_sim::math::Vector;
use hogs_sim::mission::{self, Order};
use hogs_sim::pickup::{self, Pickup, Plan, Sort, ANY, NEVER};
use hogs_sim::pig::{Item, Pig};
use hogs_sim::random::Random;
use hogs_sim::thing::{Kind, Thing};
use hogs_sim::world::{Order as Camera, Text, ThingId, View, Wish, World};

/// Flat ground, 100 high.
fn world() -> World {
    let mut world = World::new(Ground { heights: vec![50; SIDE * SIDE], tiles: vec![Tile::default(); SIDE * SIDE] });
    world.water = hogs_sim::water::Water::everywhere().into();
    world
}

fn crate_at(world: &mut World, change: impl Fn(&mut Plan)) -> ThingId {
    let mut plan = Plan {
        number: 0x14,
        sort: Sort::Weapons,
        floats: false,
        contents: 5,
        count: 2,
        returns_in: NEVER,
        comes_in: 0,
        waits: false,
        place: [1000, 100, -2000],
        angle: 0,
    };
    change(&mut plan);
    pickup::create(world, plan)
}

fn pig(world: &mut World) -> ThingId {
    let mut body = Body::stiff(60.0, Shape::of_sides(Vector::new(170.0, 170.0, 170.0)));
    body.place = Vector::new(1000.0, 185.0, -2000.0);
    let mut thing = Thing::new(0, Kind::Pig(Pig::default()), body);
    thing.health = 0x1000;
    let id = world.add(thing);
    world.battle.player.pig = Some(id);
    id
}

fn as_pickup(world: &World, id: ThingId) -> &Pickup {
    let Kind::Pickup(pickup) = &world.thing(id).kind else { panic!() };
    pickup
}

fn as_pig(world: &World, id: ThingId) -> &Pig {
    let Kind::Pig(pig) = &world.thing(id).kind else { panic!() };
    pig
}

fn sounds(world: &World) -> Vec<i32> {
    world.wishes.iter().filter_map(|wish| match wish {
        Wish::Sound { number, .. } => Some(*number),
        _ => None,
    }).collect()
}

#[test]
fn a_crate_is_taken_once() {
    let mut world = world();
    let (id, taker) = (crate_at(&mut world, |_| ()), pig(&mut world));
    pickup::hit_thing(&mut world, id, taker);
    assert_eq!(as_pig(&world, taker).load.0, [Item { weapon: 5, count: 2, usable: true }]);
    assert!(world.thing(id).gone);
    assert!(world.wishes.contains(&Wish::Message { text: Text::Times(101, 2), time: 1000, priority: 3 }));
    // It is still there until its next step, but empty.
    let wishes = world.wishes.len();
    pickup::hit_thing(&mut world, id, taker);
    assert_eq!((world.wishes.len(), as_pig(&world, taker).load.0[0].count), (wishes, 2));
}

#[test]
fn a_full_pig_takes_no_weapons_but_health() {
    let mut world = world();
    let taker = pig(&mut world);
    let Kind::Pig(full) = &mut world.thing_mut(taker).kind else { panic!() };
    full.load.0 = (1..=15).map(|weapon| Item { weapon, count: 1, usable: true }).collect();
    let weapons = crate_at(&mut world, |_| ());
    pickup::hit_thing(&mut world, weapons, taker);
    assert!(!world.thing(weapons).gone);
    let health = crate_at(&mut world, |plan| (plan.sort, plan.count) = (Sort::Health, 7));
    pickup::hit_thing(&mut world, health, taker);
    assert!(world.thing(health).gone);
    assert_eq!(world.thing(taker).health, 0x1000 + (7 << 7));
}

#[test]
fn a_crate_of_the_unknown_draws_twice() {
    let mut world = world();
    let (id, taker) = (crate_at(&mut world, |plan| (plan.contents, plan.count) = (ANY, ANY)), pig(&mut world));
    let mut random = Random::default();
    pickup::hit_thing(&mut world, id, taker);
    // 41 % 10 = 1: one of them. 18467 % 31 = 22: the 23rd in the row, which begins 6, 5, 8.
    assert_eq!([random.draw() % 10, random.draw() % 31], [1, 22]);
    assert_eq!(as_pig(&world, taker).load.0, [Item { weapon: 35, count: 1, usable: true }]);
    assert_eq!(world.random, random);
}

#[test]
fn drums_burn_before_they_blow_up() {
    let mut world = world();
    let id = crate_at(&mut world, |plan| (plan.sort, plan.number) = (Sort::Drum, 0x18));
    pickup::hurt(&mut world, id, 0xa00 - 0x80);
    assert_eq!(world.thing(id).countdown, 0);
    pickup::hurt(&mut world, id, 1);
    // 41 & 15 = 9, and 25 more.
    assert_eq!((world.thing(id).countdown, world.thing(id).health), (34, 0));
    for left in (0..34).rev() {
        assert!(!world.thing(id).gone);
        pickup::step(&mut world, id);
        assert_eq!(world.thing(id).countdown, left);
    }
    assert!(world.thing(id).gone);
    assert!(world.wishes.iter().any(|wish| matches!(wish, Wish::Burst { number: 0x59, damage: 9600, .. })));
}

#[test]
fn medals_bear_everything_and_dance() {
    let mut world = world();
    let id = crate_at(&mut world, |plan| (plan.sort, plan.number) = (Sort::Medal, 0x17));
    pickup::hurt(&mut world, id, i32::MAX);
    assert_eq!(world.thing(id).health, 0xf00);
    let start = world.thing(id).place();
    let mut top = start[1];
    for _ in 0..50 + 150 + 1 {
        pickup::step(&mut world, id);
        top = top.max(world.thing(id).place()[1]);
    }
    assert_eq!(top - start[1], 25 * 3);
    assert_eq!(world.thing(id).place(), start);
    assert_eq!((as_pickup(&world, id).dance, as_pickup(&world, id).swing), (-50, 0x40));
}

#[test]
fn a_parachute_brakes_for_45_steps() {
    let mut world = world();
    let id = crate_at(&mut world, |plan| plan.floats = true);
    let chute = as_pickup(&world, id).parachute.unwrap();
    assert_eq!(world.moving, [id]);
    assert_eq!(world.order, [id, chute]);
    assert_eq!(world.thing(id).body.pulls, [Pull::Parachute]);
    for _ in 0..44 {
        pickup::step(&mut world, id);
    }
    assert_eq!(world.thing(id).body.pulls, [Pull::Parachute]);
    pickup::step(&mut world, id);
    assert_eq!(world.thing(id).body.pulls, [Pull::Gravity]);
    assert!(world.thing(chute).gone && as_pickup(&world, id).parachute.is_none());
    // Every step turns it by 64 of 4096. Each time the angle is read back it may come out one less or one more.
    let angle = world.thing(id).angles()[1];
    assert!((45 * 64 - 45..=45 * 64 + 45).contains(&angle), "{angle}");
}

#[test]
fn a_crate_comes_down_when_the_mission_wants_it() {
    let mut world = world();
    let id = crate_at(&mut world, |plan| plan.waits = true);
    assert!(!world.thing(id).active && world.thing(id).body.hollow && world.moving.is_empty());
    assert_eq!(world.thing(id).place()[1], 100 + 0xa00);
    world.only_notes = true;
    assert!(pickup::drop_waiting(&mut world));
    assert!(world.wishes.ends_with(&[Wish::Camera(Camera::LookAt(Some(id))), Wish::Camera(Camera::View { way: View::Target.number(), at_once: false })]));
    assert!(!pickup::drop_waiting(&mut world));
    pickup::hit_ground(&mut world, id, Vector::new(1000.0, 100.0, -2000.0));
    assert!(world.moving.is_empty() && !as_pickup(&world, id).floats);
    assert_eq!(as_pickup(&world, id).landed, 125);
}

#[test]
fn water_swallows_a_crate() {
    let mut world = world();
    let id = crate_at(&mut world, |_| ());
    *world.ground.tile_mut(1000, -2000) = Tile { kind: 4, water: true, ..Tile::default() };
    pickup::hit_ground(&mut world, id, Vector::new(1000.0, 100.0, -2000.0));
    for _ in 0..24 {
        pickup::step(&mut world, id);
        assert!(!world.thing(id).gone);
    }
    pickup::step(&mut world, id);
    assert!(world.thing(id).gone);
    assert_eq!(world.thing(id).place()[1], 100 - 25 * 0x30);
}

#[test]
fn a_crate_at_the_far_edge_is_put_to_the_other_side() {
    let mut world = world();
    let id = crate_at(&mut world, |plan| plan.place = [0x3500, 100, 0x3500]);
    world.thing_mut(id).body.moving = true;
    pickup::step(&mut world, id);
    // Along z the original goes wrong. This is what the switch for it will have to change.
    assert_eq!(world.thing(id).place(), [0x3000, 100, -0x3000]);
}

fn shot(world: &mut World, sort: usize) -> ThingId {
    ammunition::create(world, Launch { sort, owner: None, life: 0, place: [0, 500, 0], rise: 0, heading: 0, strength: 0x1000 })
}

fn state(world: &World, id: ThingId) -> State {
    let Kind::Ammunition(ammunition) = &world.thing(id).kind else { panic!() };
    ammunition.state
}

const GROUND: Contact = Contact { normal: Vector::new(0.0, 1.0, 0.0), place: Vector::ZERO, force: 200.0, sort: Touch::Hits };

#[test]
fn shots_burst_where_they_are_to() {
    let mut world = world();
    let bullet = shot(&mut world, 0xc);
    assert_eq!(world.thing(bullet).body.speed, Vector::new(300.0, 0.0, 0.0));
    assert_eq!(state(&world, bullet), State::Waits(Trigger::Touch));
    ammunition::hit_ground(&mut world, bullet, GROUND);
    assert_eq!(state(&world, bullet), State::Bursts);
    let grenade = shot(&mut world, 0x18);
    ammunition::hit_ground(&mut world, grenade, GROUND);
    // For its first steps it is in the hands of the throw.
    assert_eq!(state(&world, grenade), State::Driven);
    let mine = shot(&mut world, 0x28);
    assert_eq!(state(&world, mine), State::Waits(Trigger::Fuse));
    ammunition::hit_ground(&mut world, mine, GROUND);
    assert_eq!(state(&world, mine), State::Waits(Trigger::Fuse));
    // It lies on the ground with its lower side, still and upright.
    assert_eq!(world.thing(mine).place(), [0, 100 + 32, 0]);
    assert!(!world.thing(mine).body.moving);
}

#[test]
fn a_mine_in_the_ground_goes_off() {
    let mut world = world();
    world.ground.tile_mut(0, 0).mine = Some(false);
    let bullet = shot(&mut world, 0xc);
    ammunition::hit_ground(&mut world, bullet, GROUND);
    let mine = *world.order.last().unwrap();
    assert!(world.thing(mine).gone && world.thing(mine).number == 0x184 + 0x28);
    assert_eq!(world.thing(mine).place(), [0x100, 100, 0x100]);
    assert_eq!(world.ground.tile(0, 0).mine, None);
    assert_eq!(sounds(&world), [0x28, 0x1c]);
}

#[test]
fn fast_things_skip_on_water() {
    let mut world = world();
    *world.ground.tile_mut(0, 0) = Tile { kind: 11, water: true, ..Tile::default() };
    let skipping = shot(&mut world, 0x18);
    let speed = world.thing(skipping).body.speed;
    ammunition::hit_ground(&mut world, skipping, GROUND);
    // A fifth of the force, straight up.
    let gained = world.thing(skipping).body.speed - speed;
    assert!((gained.y - 40.0).abs() < 1e-3 && gained.x.abs() < 1e-3);
    let sinking = shot(&mut world, 0x18);
    ammunition::hit_ground(&mut world, sinking, Contact { force: 149.0, ..GROUND });
    assert!(world.thing(sinking).body.hollow && !world.moving.contains(&sinking));
}

#[test]
fn the_last_of_a_group_brings_the_crate() {
    let mut world = world();
    let order = Order::new(13, 3, 9, 1, [0, 0]);
    let [first, second] = [(); 2].map(|_| crate_at(&mut world, |_| ()));
    for id in [first, second] {
        world.thing_mut(id).order = Some(order);
    }
    mission::gone(&mut world, first);
    assert_eq!(world.pickups.len(), 2);
    world.remove(first);
    mission::gone(&mut world, second);
    let gift = *world.pickups.last().unwrap();
    let Pickup { contents, waits, home, .. } = *as_pickup(&world, gift);
    assert_eq!((contents, waits, home), (9, true, [0x100, 100, 0x100]));
}

#[test]
fn a_thing_changes_its_square_of_the_net() {
    let mut world = world();
    let id = crate_at(&mut world, |plan| plan.place = [-0x4000, 100, 0x3fff]);
    assert_eq!(world.thing(id).cell, 15 * 16);
    world.thing_mut(id).body.place = Vector::new(0.0, 100.0, 0.0);
    mission::moved(&mut world, id);
    assert_eq!((world.thing(id).cell, world.cells[8 * 17].as_slice()), (8 * 17, [id].as_slice()));
    assert!(world.cells[15 * 16].is_empty());
}
