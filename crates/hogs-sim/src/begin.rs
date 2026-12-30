//! A battle before its first step: what it begins with, whatever map it is. The map's things come with [`crate::setup`].

use crate::stage::{Keys, Pace, Stage, State};
use crate::world::{Battle, Lesson, World};

/// What was chosen before the battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Plan {
    /// Number of the map, and the kind of land it lies in.
    pub mission: i32,
    pub landscape: i32,
    pub training: bool,
    /// Beginners get simple weapons only.
    pub simple_weapons: bool,
    /// How many bring a squad. One alone plays against the pigs of the map.
    pub sides: i32,
}

/// Everything about the course of the battle starts anew. Its players, their pigs and the map stay as they are.
pub fn begin(world: &mut World, plan: &Plan) {
    /// Hundredths of a second, all a little less than whole ones.
    const TURN: i32 = 4498;
    const TEN_SECONDS: i32 = 998;
    const DEATH: i32 = 298;
    if world.wind.is_none() {
        world.wind = Some(world.random.draw() & 0xfff);
    }
    let old = std::mem::take(&mut world.stage);
    world.stage = Stage {
        players: old.players,
        volumes: old.volumes,
        state: State::GetReady,
        before: State::Normal,
        interrupted: State::Normal,
        // Whatever is held down while the battle is loaded does not count as pressed.
        keys: Keys { now: 0, before: u32::MAX },
        quiet_for: [-1; 3],
        pace: Pace::Usual,
        turn_length: TURN,
        next_turn_length: TURN,
        usual_turn_length: TURN,
        start_wait: TEN_SECONDS,
        over_wait: 2 * TEN_SECONDS + 2,
        nobody_wait: TEN_SECONDS / 2 - 1,
        ready_wait: TEN_SECONDS,
        select_length: TEN_SECONDS,
        death_length: DEATH,
        hurt_length: DEATH,
        scores_shown: true,
        hurry: 1,
        view_before: crate::camera::way::READY,
        ..Stage::default()
    };
    world.stage.pause.state_before = State::Normal;
    let old = world.battle;
    world.battle = Battle {
        // Planes are counted by themselves.
        has_plane: world.battle.has_plane,
        sides: plan.sides,
        trap_chance: -1,
        shows_mines: plan.training,
        simple_weapons: plan.simple_weapons,
        training: plan.training,
        lesson: Lesson { part: 0, hint: true, since: 0, done: true },
        mission: plan.mission,
        landscape: plan.landscape,
        health_scale: old.health_scale,
        has_everything: old.has_everything,
        has_speech: old.has_speech,
        voice: old.voice,
        small_bursts: old.small_bursts,
        ..Battle::default()
    };
    world.time = Default::default();
}
