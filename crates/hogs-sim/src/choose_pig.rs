//! At the beginning of a turn a player may choose which of the pigs is to play.

use crate::motion::gesture;
use crate::pig::Pig;
use crate::stage::{keys, Parts, State};
use crate::turns::{next_fit_pig, next_pig, put_pig, squad, state_of};
use crate::use_weapon::begin_turn_of;
use crate::world::{ThingId, View, World};

/// One step of choosing. Any key that would move the pig begins its turn.
pub fn choose_pig(world: &mut World, parts: &mut dyn Parts) -> State {
    if world.stage.keys.pressed(keys::START) {
        return parts.pause(world, false);
    }
    if world.stage.keys.holds(keys::CAMERA) {
        return parts.fly_camera(world);
    }
    let seat = world.stage.at_play;
    if world.stage.keys.pressed(keys::AIM_DOWN) {
        let pig = pig_before(world, seat);
        show(world, pig);
        world.stage.choice_since = world.battle.clock;
    }
    if world.stage.keys.pressed(keys::AIM_UP) {
        let pig = next_pig(world, seat);
        show(world, pig);
        world.stage.choice_since = world.battle.clock;
    }
    if wants_to_begin(world) {
        begin(world, seat);
    }
    world.stage.state
}

/// The one before the pig at play, going round. Unlike the way forward it always passes over pigs that wait for their next
/// life. Alone, a pig stays: where nobody is left the original looks for ever.
fn pig_before(world: &World, seat: usize) -> Option<ThingId> {
    let squad = squad(world, seat);
    let now = world.stage.players[seat].pig;
    let at = squad.iter().position(|&id| Some(id) == now).unwrap_or(0);
    let (before, behind) = squad.split_at(at);
    before.iter().rev().chain(behind.iter().rev()).copied().find(|&id| !matches!(state_of(world, id), Pig::GONE | Pig::DEAD))
}

fn show(world: &mut World, pig: Option<ThingId>) {
    put_pig(world, pig);
    world.look_at(pig);
}

/// A key for walking or turning, the stick held half way, or a new press of the action key.
fn wants_to_begin(world: &World) -> bool {
    const DIRECTIONS: u32 = keys::FORWARD | keys::BACK | keys::LEFT | keys::RIGHT;
    const HALF: i32 = 0x40;
    let [side, back, ..] = world.stage.stick.to_le_bytes().map(|at| i32::from(at as i8));
    let held = world.stage.keys;
    held.holds(DIRECTIONS) || side.abs() > HALF || back.abs() > HALF || held.pressed(keys::ACTION)
}

/// If the one that was chosen cannot do anything it is the turn of the next one that can.
fn begin(world: &mut World, seat: usize) {
    const SALUTE: i32 = 7;
    let pig = world.stage.pig();
    if !world.can_act(pig) {
        let pig = next_fit_pig(world, seat);
        show(world, pig);
    }
    world.stage.go(State::Normal);
    world.narrow(false);
    world.view(View::Ready, true);
    let pig = world.stage.pig();
    gesture(world, pig, SALUTE);
    begin_turn_of(world, pig);
}
