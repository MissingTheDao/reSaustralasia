//! How the movements of a pig go on from step to step, and what follows when one is over.

use crate::ammunition;
use crate::beats::{advance_legs, advance_trunk, begin_anew, idle};
use crate::jumping::{self, can_be_broken_off, stand_up, take_off};
use crate::motion::{self, Act};
use crate::pig::{self, pig_mut, Pig};
use crate::pig_step::{is_at_play, sinks_into, Told};
use crate::weapons;
use crate::world::{ThingId, Wish, World};

/// Movements count in 4096ths; the last one is the end.
const WHOLE: i32 = 0x1000;

const JET_PACK: i32 = 0x32;

/// How far the movement of the legs has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Progress {
    GoesOn,
    /// It has come to its end and begins once more.
    Again,
    /// It has been made as often as it was asked for.
    Over,
}

fn advance(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    let by = i32::from(pig.act.step) * pig.legs.pace;
    advance_legs(world, id, by);
}

/// Begins the movement once more if its end was reached.
fn turn_over(pig: &mut Pig) -> Progress {
    let is_past = pig.act.at >= WHOLE;
    let at = pig.act.at & (WHOLE - 1);
    if is_past {
        pig.act.at = at;
        if pig.act.times != Act::ENDLESS {
            pig.act.times -= 1;
        }
        if pig.act.times == 0 {
            return Progress::Over;
        }
    }
    pig.legs.time = at;
    if is_past { Progress::Again } else { Progress::GoesOn }
}

/// One step of the movement the legs make.
pub(crate) fn go_on(world: &mut World, id: ThingId) -> Progress {
    advance(world, id);
    turn_over(pig_mut(world, id))
}

/// The same, and with every new beginning come the beats and another face.
pub(crate) fn go_on_afresh(world: &mut World, id: ThingId) -> Progress {
    let progress = go_on(world, id);
    if progress != Progress::GoesOn {
        begin_anew(world, id);
    }
    progress
}

/// One step of a movement that is only made once. Whether it is over.
fn go_on_once(world: &mut World, id: ThingId) -> bool {
    advance(world, id);
    let pig = pig_mut(world, id);
    if pig.act.at < WHOLE {
        pig.legs.time = pig.act.at & (WHOLE - 1);
        return false;
    }
    begin_anew(world, id);
    true
}

/// The arms take the weapon out or put it away.
pub(crate) fn draw(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    let by = i32::from(pig.trunk_act.step) * pig.trunk.pace;
    advance_trunk(world, id, by);
    let pig = pig_mut(world, id);
    let at = pig.trunk_act.at;
    let is_over = match pig.trunk_act.step {
        1 => at >= WHOLE,
        -1 => at < 0,
        _ => false,
    };
    if !is_over {
        pig.trunk.time = at & (WHOLE - 1);
        return;
    }
    if pig.has_drawn {
        pig.can_aim = weapons::hold(pig.weapon).lets_aim;
        pig::renew_aim(world, id);
        idle(world, id);
    } else {
        (pig.is_firing, pig.can_aim) = (false, false);
        (pig.holds, pig.chute) = (0, 0);
        motion::start_trunk(world, id, Act::NONE);
        idle(world, id);
        if is_at_play(world, id) {
            world.drop_weapon();
        }
    }
    let pig = pig_mut(world, id);
    (pig.trunk_heard, pig.is_firing) = (0, false);
}

/// Crouches before a jump.
pub(crate) fn crouch(world: &mut World, id: ThingId) {
    if go_on_afresh(world, id) == Progress::Over {
        let pig = pig_mut(world, id);
        (pig.leap.takes_off, pig.has_finished) = (false, true);
        take_off(world, id);
    }
}

/// Flies in a jump. A little above the ground it gets another push ahead; after a second it is a fall.
pub(crate) fn rise(world: &mut World, id: ThingId) {
    const PUSHED_AT: i32 = 3;
    const PUSH: u32 = 0x30;
    const LONG: i32 = 25;
    world.busy = true;
    let leap = &mut pig_mut(world, id).leap;
    leap.steps += 1;
    let (steps, push, heading) = (leap.steps, leap.push, leap.heading);
    if steps == PUSHED_AT && push != 0 {
        ammunition::push(world.thing_mut(id), PUSH, 0, heading);
    }
    if steps > LONG {
        let number = (world.random.draw() & 1) + 0x59;
        world.wish(Wish::SoundFrom { number, volume: 100, pitch: 100, thing: id });
        motion::fall(world, id);
    }
    go_on_afresh(world, id);
}

/// Comes back to its feet after a jump. An order cuts that short.
pub(crate) fn land(world: &mut World, id: ThingId, has_orders: bool) {
    world.busy = true;
    if has_orders {
        let pig = pig_mut(world, id);
        pig.leap.lands = false;
        if pig.state != Pig::DIES {
            pig.state = 0;
        }
    } else if go_on_once(world, id) {
        stand_up(world, id);
    }
}

/// Turns over and over until its body rests.
pub(crate) fn tumble(world: &mut World, id: ThingId) {
    if !world.thing(id).body.moving {
        jumping::get_up(world, id, true);
    }
    advance(world, id);
    let spins = pig_mut(world, id).spins;
    if spins != 0 {
        let looks = world.thing(id).angles()[1];
        world.thing_mut(id).set_angles([0, (looks + spins) & 0xfff, 0]);
    }
    if turn_over(pig_mut(world, id)) != Progress::GoesOn {
        begin_anew(world, id);
    }
}

/// Gets up after a tumble. An order cuts that short, too. Then it has its weapon in its hands again.
pub(crate) fn get_on_its_feet(world: &mut World, id: ThingId, has_orders: bool) {
    if pig_mut(world, id).pellets != 0 {
        world.busy = true;
    }
    if !has_orders && go_on_afresh(world, id) != Progress::Over {
        return;
    }
    let pig = pig_mut(world, id);
    if !has_orders {
        pig.legs.time = pig.act.at;
    }
    (pig.is_carried, pig.has_finished) = (false, true);
    if !has_orders {
        idle(world, id);
    }
    show_weapon(world, id);
}

fn show_weapon(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    if !pig.has_drawn {
        return;
    }
    let weapon = pig.weapon;
    pig.holds = weapons::hold(weapon).model;
    if weapon == JET_PACK {
        pig.chute = Pig::ROCKET_PACK;
    }
    if pig.can_aim && !pig::is_aimed_without_arms(weapon) {
        pig::aim(world, id, 0);
    }
}

/// Pulls at the parachute.
pub(crate) fn open_chute(world: &mut World, id: ThingId) {
    if go_on_afresh(world, id) == Progress::Over {
        pig_mut(world, id).has_finished = true;
        motion::float(world, id, true);
    }
}

pub(crate) fn float_down(world: &mut World, id: ThingId) {
    world.busy = true;
    go_on_afresh(world, id);
}

/// Has come down with the parachute. An order cuts it short, and then nothing puts the parachute away.
pub(crate) fn land_from_chute(world: &mut World, id: ThingId, has_orders: bool) {
    world.busy = true;
    if has_orders {
        let pig = pig_mut(world, id);
        // Even if it was dying.
        (pig.state, pig.comes_down, pig.has_finished) = (0, false, true);
    } else if go_on_once(world, id) {
        jumping::fold_chute(world, id);
    }
}

pub(crate) fn fold_chute(world: &mut World, id: ThingId) {
    world.busy = true;
    if go_on_afresh(world, id) == Progress::Over {
        let pig = pig_mut(world, id);
        (pig.folds_chute, pig.has_finished) = (false, true);
        idle(world, id);
    }
}

/// Stands there, or is moved by [`crate::walking::obey`]. Only movements for waiting go on by themselves.
pub(crate) fn on_its_feet(world: &mut World, id: ThingId, told: Told) {
    /// Afraid pigs only make this one.
    const WAVES: usize = 0x21;
    /// The bits of a drawn number that have to be 0 before a pig that has stopped does something else.
    const RARELY: i32 = 0x31;
    let pig = pig_mut(world, id);
    if pig.has_drawn && !pig.has_finished && pig.weapon != JET_PACK && !pig.charges {
        return;
    }
    let (on_ground, act, afraid) = (pig.on_ground, pig.act, pig.afraid);
    let is_in_water = on_ground && sinks_into(world, id).is_some();
    if !act.movement.is_some_and(can_be_broken_off) {
        if !is_in_water && told.before == 0 && told.now == 0 && world.random.draw() & RARELY == 0 {
            idle(world, id);
        }
        return;
    }
    if act.times < 1 {
        return;
    }
    if is_in_water {
        if told.now == 0 {
            tread_water(world, id);
        }
    } else if afraid && act.movement != Some(WAVES) {
        idle(world, id);
    } else {
        match go_on(world, id) {
            Progress::GoesOn => {}
            Progress::Again => begin_anew(world, id),
            Progress::Over => idle(world, id),
        }
    }
}

/// Swims on the spot, a little slower than when it gets on.
fn tread_water(world: &mut World, id: ThingId) {
    let by = pig_mut(world, id).legs.pace * 3 / 4;
    go_round(world, id, by);
}

/// Goes on by so much, and round and round without counting how often.
pub(crate) fn go_round(world: &mut World, id: ThingId, by: i32) {
    advance_legs(world, id, by);
    let pig = pig_mut(world, id);
    let is_past = pig.act.at >= WHOLE;
    if is_past {
        pig.act.at &= WHOLE - 1;
    }
    pig.legs.time = pig.act.at & (WHOLE - 1);
    if is_past {
        begin_anew(world, id);
    }
}
