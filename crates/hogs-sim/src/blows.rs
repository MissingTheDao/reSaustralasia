//! Blows and stabs: what the hoof, the knife, the bayonet, the sabre and the electric prod do to those in front of a pig.

use crate::angles::heading_and_rise;
use crate::firing::pose_now;
use crate::motion;
use crate::pig::{pig_mut, Pig};
use crate::scenery;
use crate::thing::{set_moving, Kind};
use crate::world::{ThingId, View, Wish, World};

/// The weapons that are not fired.
pub mod weapon {
    pub const HOOF: i32 = 1;
    pub const KNIFE: i32 = 2;
    pub const BAYONET: i32 = 3;
    pub const SABRE: i32 = 4;
    pub const PROD: i32 = 5;
}

/// The hand that strikes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    /// The one that holds a weapon.
    Armed,
    /// The other one. It strikes like a bare hoof whatever the pig carries.
    Free,
}

impl Hand {
    fn bone(self) -> usize {
        match self {
            Hand::Armed => 5,
            Hand::Free => 8,
        }
    }
}

/// How one of them strikes.
struct Blow {
    /// Where it ends, seen from the hand.
    tip: [i16; 3],
    sound: i32,
    /// The cloud where somebody is hit.
    cloud: Option<i32>,
    /// Health it takes, as the player sees it, and the speed the victim flies off with.
    damage: i32,
    force: u32,
}

fn blow(weapon: i32) -> Blow {
    const HOOF_POINT: [i16; 3] = [0, 0, 100];
    const LONG: [i16; 3] = [32, 40, 460];
    const THUD: i32 = 0x51;
    const CUT: i32 = 0x20;
    let blow = |tip, sound, cloud, damage, force| Blow { tip, sound, cloud: Some(cloud), damage, force };
    match weapon {
        weapon::HOOF => blow(HOOF_POINT, THUD, 0x37, 15, 100),
        weapon::KNIFE => blow([200, 16, 70], CUT, 0x37, 15, 125),
        weapon::BAYONET => blow(LONG, CUT, 0x36, 10, 75),
        weapon::SABRE => blow([420, 24, 120], 0x22, 0x38, 25, 150),
        weapon::PROD => blow(LONG, CUT, 0x39, 25, 200),
        // Nothing asks for it with another weapon; the original has these numbers left.
        _ => Blow { tip: HOOF_POINT, sound: THUD, cloud: None, damage: 0, force: 0 },
    }
}

/// How far to the side a pig strikes, in the game's steps.
const WIDTH: i32 = 0x300;

/// The part of a turn from one direction to another, by the shorter way.
pub(crate) fn turn_between(from: i32, to: i32) -> i32 {
    let signed = |angle: i32| if angle > 0x800 { angle - 0x1000 } else { angle };
    match signed(from) - signed(to) {
        turn if turn < -0x800 => turn + 0x1000,
        turn => signed(turn),
    }
}

/// The pig strikes with one hand. All who are near its weapon and in front of it are hit, everybody once in a blow.
pub fn strike(world: &mut World, id: ThingId, hand: Hand) {
    pose_now(world, id);
    let looks = world.thing(id).angles()[1];
    let pig = pig_mut(world, id);
    let weapon = if hand == Hand::Free { weapon::HOOF } else { pig.weapon };
    let blow = blow(weapon);
    let bone = pig.stance.bones[hand.bone()];
    let end = if hand == Hand::Free { blow.tip.map(|v| -v) } else { blow.tip };
    let (tip, middle, start) = (bone.point(end), bone.point(end.map(|v| v / 2)), bone.point([0; 3]));
    let signed = if looks > 0x800 { looks - 0x1000 } else { looks };
    world.wish(Wish::Puff { number: 0x10, on: None, offset: tip, rise: 0x400, heading: ((signed - 0x400) & 0xfff) as i16, mark: true });
    let way = [tip, middle, start];
    for victim in world.pigs.clone() {
        let pig = pig_mut(world, victim);
        let is_out = matches!(pig.state, Pig::GONE | Pig::DEAD) || Pig::ABOARD.contains(&pig.state) || pig.was_struck;
        if is_out || victim == id || !is_reached(world, id, victim, looks, way) {
            continue;
        }
        hit_pig(world, victim, weapon, &blow, tip, id);
        shake(world, id, 0x10);
        if let Some(number) = blow.cloud {
            world.wish(Wish::Puff { number, on: None, offset: tip, rise: 0, heading: 0, mark: true });
        }
    }
    if world.battle.training {
        strike_targets(world, id, looks, way, &blow);
    }
}

/// Near one of the three places of the weapon in every direction, though not always near the same one, and in front.
fn is_reached(world: &World, id: ThingId, other: ThingId, looks: i32, way: [[i16; 3]; 3]) -> bool {
    /// Less than this along `x`, `y` and `z`.
    const NEAR: [i32; 3] = [0xaa, 0x168, 0xaa];
    let its = world.thing(other).place();
    let is_near = |axis: usize| way.iter().any(|at| (i32::from(its[axis]) - i32::from(at[axis])).abs() < NEAR[axis]);
    let [heading, _] = heading_and_rise(world.thing(id).place(), its);
    (0..3).all(is_near) && turn_between(looks, heading).abs() < WIDTH
}

fn hit_pig(world: &mut World, victim: ThingId, weapon: i32, blow: &Blow, tip: [i16; 3], id: ThingId) {
    if pig_mut(world, victim).is_disguised {
        // A tree takes the blow, and squeals.
        world.sound_at(0x1a, 100, 100, tip);
        let pitch = (world.random.draw() & 0x1f) as u8 + 90;
        squeal(world, victim, 40, pitch);
        return;
    }
    world.sound_at(blow.sound, 100, 100, tip);
    let [heading, _] = heading_and_rise(world.thing(id).place(), world.thing(victim).place());
    let pitch = (world.random.draw() & 0xf) as u8 + 100;
    squeal(world, victim, 90, pitch);
    if !world.camera.follows_pig {
        world.look_at(Some(victim));
        world.view(View::Pig, false);
    }
    knock_down(world, victim, weapon, heading);
    pig_mut(world, victim).was_struck = true;
}

/// One of two squeals of a pig that is hurt.
pub(crate) fn squeal(world: &mut World, id: ThingId, volume: i16, pitch: u8) {
    let number = (world.random.draw() & 1) + 0x59;
    world.wish(Wish::SoundFrom { number, volume, pitch, thing: id });
}

/// The pad shakes in the hands of the person who plays this pig.
pub(crate) fn shake(world: &mut World, id: ThingId, pattern: i32) {
    let pig = pig_mut(world, id);
    if let (Some(player), false) = (pig.owner, pig.by_computer) {
        world.wish(Wish::Shake { player, pattern });
    }
}

/// The training camp has dummies and other targets to strike at.
fn strike_targets(world: &mut World, id: ThingId, looks: i32, way: [[i16; 3]; 3], blow: &Blow) {
    const DAMAGE: i32 = 10 << 7;
    let is_target = |thing: &crate::thing::Thing| {
        matches!(thing.kind, Kind::Scenery(_)) && matches!(thing.number - scenery::sort::FIRST, 0x43..=0x45 | 0x4b)
    };
    let targets: Vec<ThingId> = world.order.iter().copied().filter(|&other| is_target(world.thing(other))).collect();
    for target in targets {
        if world.thing(target).active && is_reached(world, id, target, looks, way) {
            world.sound_at(blow.sound, 100, 100, way[0]);
            world.hurt(target, DAMAGE);
            shake(world, id, 0x10);
        }
    }
}

/// A blow takes health and sends the pig flying.
pub fn knock_down(world: &mut World, id: ThingId, weapon: i32, heading: i32) {
    /// Upwards, in the game's steps.
    const RISE: i32 = 0x200;
    let Blow { damage, force, .. } = blow(weapon);
    world.hurt(id, damage << 7);
    let pig = pig_mut(world, id);
    pig.strain = pig.strain.wrapping_add(force as i32);
    if pig.is_disguised {
        scenery::undisguise(world, id);
    }
    if !shares_pad_with_striker(world, id) {
        shake(world, id, 7);
    }
    set_moving(world, id);
    let thing = world.thing_mut(id);
    thing.body.stop();
    thing.throw(force, RISE, heading);
    motion::fall(world, id);
    let mouth = world.random.below(3) + 2;
    let pig = pig_mut(world, id);
    motion::set_eyes(pig, 1);
    motion::set_mouth(pig, mouth);
}

/// Whether the victim's player holds the pad of the one at play, or is that player. The pad does not shake twice.
fn shares_pad_with_striker(world: &mut World, id: ThingId) -> bool {
    let owner = pig_mut(world, id).owner;
    let players = &world.stage.players;
    let striker = &players[world.stage.at_play];
    let Some(owner) = owner else { return true };
    owner == world.stage.at_play || !striker.by_computer && players[owner].pad == striker.pad
}
