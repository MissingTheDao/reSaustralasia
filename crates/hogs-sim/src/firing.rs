//! What happens when a pig fires a weapon it holds in its arms.

use crate::ammunition::{self, Launch};
use crate::angles::cos_sin;
use crate::body::Shape;
use crate::bones::Frame;
use crate::math::whole;
use crate::pig::pig_mut;
use crate::thing::Kind;
use crate::world::{ThingId, View, Wish, World};

/// The bone that holds a weapon.
pub(crate) const ARM: usize = 5;

/// Steps a shot flies through the pig that fired it.
pub(crate) const OPEN: i16 = 10;

/// Where a hand holds something, seen from the arm.
pub(crate) const PALM: [i16; 3] = [0, 0, 100];

struct Gun {
    /// The kind of ammunition.
    shot: usize,
    /// Where the barrel ends, seen from the arm.
    barrel: [i16; 3],
    /// Number, pitch and sort.
    sound: Option<(i32, u8, u8)>,
    /// Number of the flash.
    flash: Option<i32>,
    view: Option<View>,
    /// How the pad shakes in a person's hands.
    shake: Option<i32>,
    pellets: usize,
    /// Leaves the hand itself, at the point where the others have the end of the barrel. The hands are empty after the last one.
    is_thrown: bool,
}

fn gun(weapon: i32) -> Option<Gun> {
    const FLASH: i32 = 7;
    const SMALL_FLASH: i32 = 8;
    const BACKFIRE: i32 = 9;
    const SMOKE: i32 = 12;
    const TUBE: [i16; 3] = [146, -28, 256];
    let gun = |shot, barrel, sound, flash, view| Gun { shot, barrel, sound: Some(sound), flash: Some(flash), view: Some(view), shake: None, pellets: 1, is_thrown: false };
    let held = |shot, barrel, sound, flash| Gun { view: None, shake: Some(2), ..gun(shot, barrel, sound, flash, View::Bullet) };
    let thrown = |shot| Gun { sound: None, flash: None, shake: Some(0x10), is_thrown: true, ..gun(shot, PALM, (0, 0, 0), 0, View::Throw) };
    Some(match weapon {
        6 => gun(0xc, [44, 32, 230], (0x2a, 100, 2), FLASH, View::Bullet),
        7 => gun(0xd, [44, 36, 350], (0x2b, 100, 2), FLASH, View::Bullet),
        8 => held(0xe, [44, 36, 350], (0x2b, 100, 0), FLASH),
        9 => held(0x10, [64, 46, 356], (0x27, 100, 0), SMALL_FLASH),
        10 => held(0x11, [44, 24, 650], (0x26, 85, 0), SMALL_FLASH),
        11 => gun(0xf, [32, 68, 450], (0x2b, 90, 2), FLASH, View::Bullet),
        12 | 13 => Gun { pellets: 10, ..gun(weapon as usize + 6, [28, 36, 376], (0x2d, 100, 2), BACKFIRE, View::Bullet) },
        14 => Gun { shot: 0x17, barrel: [82, 24, 470], sound: None, flash: None, view: None, shake: Some(9), pellets: 1, is_thrown: false },
        15 => gun(0x2e, TUBE, (0x2c, 100, 2), BACKFIRE, View::Bullet),
        16 => gun(0x22, TUBE, (0x2c, 110, 2), SMOKE, View::Ready),
        17 => gun(0x24, [44, 36, 350], (0x2b, 100, 2), FLASH, View::Bullet),
        18 => gun(0x36, [44, 36, 350], (0x2b, 100, 2), FLASH, View::Bullet),
        0x1c => gun(0x2a, TUBE, (0x29, 100, 2), SMOKE, View::Throw),
        0x1d => gun(0xa, TUBE, (0x24, 100, 2), SMOKE, View::Throw),
        0x1e => gun(0x1e, TUBE, (0x24, 100, 2), SMOKE, View::Throw),
        0x1f => gun(0, TUBE, (0x29, 95, 2), SMOKE, View::Throw),
        0x20 => gun(1, TUBE, (0x29, 95, 2), SMOKE, View::Throw),
        // Grenades of several sorts and gas, and the ball that heals.
        0x13 => thrown(0x18),
        0x14 => thrown(0x19),
        0x15 => thrown(0x1d),
        0x16 => thrown(0x1f),
        0x18 => thrown(0x1a),
        0x19 => thrown(0x1b),
        0x1a => thrown(0x1c),
        0x1b => thrown(0x20),
        0x21 => thrown(0x25),
        0x22 => gun(0x23, TUBE, (0x2c, 90, 2), SMOKE, View::Homing),
        _ => return None,
    })
}

/// Turn and place of a pig as its bones want them: the models hang upside down.
fn frame(world: &World, id: ThingId) -> Frame {
    let thing = world.thing(id);
    let Kind::Pig(pig) = &thing.kind else { panic!("only pigs have bones") };
    let (cos, sin) = cos_sin(pig.looks);
    let (cos, sin) = (cos as f32, sin as f32);
    let Shape::Box { half, .. } = thing.body.shape else { panic!("a pig without a box") };
    let [x, y, z] = thing.place();
    let feet = i32::from(y) - whole(half.y) as i32 + 65;
    Frame { turn: [[cos, 0.0, sin], [0.0, -1.0, 0.0], [-sin, 0.0, cos]], place: [f32::from(x), feet as f32, f32::from(z)] }
}

/// Moves the figures of all pigs on for the next picture. The original does this while it draws, once for every picture; here it
/// is done once for every step of the battle, and pictures between two steps mix what came before and after.
pub fn move_figures(world: &mut World) {
    let figures = world.figures.movements.clone();
    let skeleton = world.figures.skeleton;
    for id in world.pigs.clone() {
        let frame = frame(world, id);
        let pig = pig_mut(world, id);
        pig.stance.legs.picture = pig.legs.picture();
        pig.stance.trunk.picture = pig.trunk.picture();
        pig.stance.pose(&figures, &skeleton, &frame);
    }
}

/// Puts a pig's bones where they belong in this very step.
pub fn pose_now(world: &mut World, id: ThingId) {
    let frame = frame(world, id);
    let figures = world.figures.movements.clone();
    let skeleton = world.figures.skeleton;
    let pig = pig_mut(world, id);
    pig.stance.legs.picture = pig.legs.picture();
    pig.stance.trunk.picture = pig.trunk.picture();
    pig.stance.pose_at_once(&figures, &skeleton, &frame);
}

/// Uses the weapon in hand: rifles, guns, tubes and what is thrown here, the others in [`crate::throws`].
pub fn fire(world: &mut World, id: ThingId, weapon: i32) {
    let Some(gun) = gun(weapon) else { return crate::throws::use_other(world, id, weapon) };
    pose_now(world, id);
    let place = world.thing(id).place();
    let heading = world.thing(id).angles()[1];
    let pig = pig_mut(world, id);
    let (rise, strength) = (pig.rise & 0xfff, pig.strength);
    let arm = pig.stance.bones[ARM];
    // The shot leaves from beside the arm, the flash is at the end of the barrel.
    let [x, y, _] = gun.barrel;
    let end = arm.point(gun.barrel);
    let start = if gun.is_thrown { end } else { arm.point([x, y, 0]) };
    pig.open_for = OPEN;
    world.thing_mut(id).body.hollow = true;
    if let Some((number, pitch, sort)) = gun.sound {
        world.wish(Wish::Sound { number, volume: 100, pan: 0, pitch, place: Some(place), sort });
    }
    for pellet in 1..=gun.pellets {
        let mut angles = [heading, rise];
        if gun.pellets > 1 {
            for angle in &mut angles {
                *angle += (world.random.draw() & 0x1f) - 0x10;
            }
        }
        // Of many pellets only the last one belongs to the pig.
        let is_last = pellet == gun.pellets;
        let [heading, rise] = angles;
        let owner = is_last.then_some(id);
        let shot = ammunition::create(world, Launch { sort: gun.shot, owner, life: 0, place: start, rise, heading, strength });
        if is_last {
            let pig = pig_mut(world, id);
            pig.shot = Some(shot);
            let target = pig.target;
            if gun.view == Some(View::Homing) {
                ammunition::set_target(world, shot, target);
            }
            if let Some(view) = gun.view {
                world.look_at(Some(shot));
                world.view(view, false);
            }
        }
    }
    if gun.is_thrown {
        let pig = pig_mut(world, id);
        if pig.shots == 0 {
            (pig.holds, pig.has_drawn) = (0, false);
        }
    }
    if let Some(pattern) = gun.shake {
        crate::blows::shake(world, id, pattern);
    }
    if let Some(number) = gun.flash {
        world.wish(Wish::Puff { number, on: None, offset: end, rise: rise as i16, heading: heading as i16, mark: true });
    }
}
