//! One whole step of a battle: the turn first, then the things, then what follows the picture. The game does one for every
//! step's time that has gone by, and the computer lets some happen in the middle of its thoughts.

use crate::by_hand::sway_in_sight;
use crate::round;
use crate::stage::{Outcome, Parts, State};
use crate::world::World;

/// Thousandths of a second from one step to the next.
pub const STEP_TIME: u32 = 40;

/// The battle's time, in thousandths of a second. [`crate::world::Battle::clock`] is made from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Time {
    /// It stands still in pauses.
    pub so_far: u32,
    /// Time that has gone by since a step last came to its end. A step within a step finds the time of the outer one still
    /// here and counts it once more: a battle in which the computer thinks is ahead of the clock on the wall.
    pub since_step: u32,
    /// The computer has had its step in the middle of this one.
    pub has_interrupted: bool,
    /// The battle was just loaded: its first step takes no time.
    pub is_fresh: bool,
}

/// Gives the battle a step while the computer thinks. `step` does it, in a game by [`step_in_thought`].
pub fn interrupt(world: &mut World, step: impl FnOnce(&mut World)) {
    world.computers.is_resting = true;
    world.battle.shows_event = true;
    step(world);
    world.computers.is_resting = false;
    // Also when something was shown before.
    world.battle.shows_event = false;
}

/// A step from within a step. Nobody asks how it ended: the outer one finds the state of the battle changed.
///
/// The original looks at the clock of the machine. The first time the computer asks in a step it always gets one; after that only
/// if it has thought for a step's time meanwhile, which a fast machine never does. So here it gets one, whatever the machine is,
/// and a battle can be repeated.
pub fn step_in_thought<Game: Parts>(world: &mut World, game: &mut Game) {
    if world.time.has_interrupted {
        return;
    }
    // The clock has not moved on since the outer step began.
    take_step(world, game, 0);
    world.time.has_interrupted = true;
}

/// One step of the battle. The game loop calls it once for every [`STEP_TIME`].
///
/// While something is shown the time behind the battle is forgiven: the loop then forgets what it still owes, so that nothing
/// is missed on a slow machine.
pub fn step<Game: Parts>(world: &mut World, game: &mut Game) -> Outcome {
    let time = if std::mem::take(&mut world.time.is_fresh) { 0 } else { STEP_TIME };
    take_step(world, game, time)
}

/// In a pause: only its menu gets the keys, between two steps, so that it answers at once. Neither the clock nor things nor the camera go on.
pub fn answer_in_pause<Game: Parts>(world: &mut World, game: &mut Game) -> Outcome {
    if world.stage.state == State::Paused { world.step_battle(game) } else { Outcome::Frozen }
}

fn take_step<Game: Parts>(world: &mut World, game: &mut Game, time: u32) -> Outcome {
    world.time.has_interrupted = false;
    let outcome = in_order(world, time, &mut |world, piece| match piece {
        Piece::Turn => world.step_battle(game),
        Piece::Things => { round::step(world); Outcome::GoesOn }
        Piece::Sway => { sway_in_sight(world); Outcome::GoesOn }
        Piece::Camera => { crate::camera::step(world); Outcome::GoesOn }
    });
    if world.faults.stopped_by.is_some() { Outcome::Ends(State::Left) } else { outcome }
}

/// What a step consists of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    Turn,
    Things,
    /// The aim behind a telescope. This and the camera are done once for every picture; here every step has one.
    Sway,
    Camera,
}

/// The order of a step, whatever its pieces do, after so much time. Only the turn says how the battle goes on.
pub fn in_order(world: &mut World, time: u32, piece: &mut dyn FnMut(&mut World, Piece) -> Outcome) -> Outcome {
    if !world.faults.stands_still {
        pass_time(world, time);
    }
    let outcome = piece(world, Piece::Turn);
    if world.faults.stands_still {
        return outcome;
    }
    // The turn itself can begin or end a pause: what counts is how it is now.
    if !stands_still(world.stage.state) {
        piece(world, Piece::Things);
    }
    piece(world, Piece::Sway);
    if !matches!(outcome, Outcome::Ends(State::Left | State::Decided)) {
        piece(world, Piece::Camera);
    }
    world.time.since_step = 0;
    outcome
}

/// States in which neither the clock nor the things go on.
fn stands_still(state: State) -> bool {
    matches!(state, State::Paused | State::Resumes | State::FreeCamera)
}

fn pass_time(world: &mut World, by: u32) {
    let time = &mut world.time;
    time.since_step = time.since_step.wrapping_add(by);
    if stands_still(world.stage.state) {
        return;
    }
    time.so_far = time.so_far.wrapping_add(time.since_step);
    // The product passes 32 bits after half a day.
    world.battle.clock = (time.so_far.wrapping_mul(100) / 1000) as i32;
}
