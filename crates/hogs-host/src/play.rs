//! A battle being played, whoever plays it: a person, a recording or nobody.

use std::io::Write;

use hogs_formats::Files;
use hogs_sim::battle_step;
use hogs_sim::campaign::load;
use hogs_sim::firing::move_figures;
use hogs_sim::game::{Game, Shell};
use hogs_sim::stage::Outcome;
use hogs_sim::world::{World};

use crate::recording::{Beginning, Heard, Recorder, Replay, Stop};

/// Nobody presses anything and nothing is heard.
pub struct Nobody;

impl Shell for Nobody {
    fn keys(&mut self, _: usize, _: bool) -> (u32, u32) {
        (0, 0)
    }
    fn alarm(&mut self, _: i32, _: i32) -> i32 {
        -1
    }
}

/// The battle as it stands before its first step.
pub fn open(files: &dyn Files, beginning: &Beginning) -> Result<World, String> {
    let mut world = load(files, &beginning.choice)?;
    world.computers.walk = beginning.computers_walk;
    world.faults.repairs = beginning.repairs;
    world.battle.has_speech = beginning.has_speech;
    world.stage.volumes = beginning.volumes;
    Ok(world)
}

/// Everything a step of the battle does. What it wants to be seen and heard is in the world's wishes, until the next one.
pub fn step(world: &mut World, shell: &mut dyn Shell) -> Outcome {
    world.wishes.clear();
    let outcome = battle_step::step(world, &mut Game { shell });
    move_figures(world);
    outcome
}

/// See [`battle_step::answer_in_pause`].
pub fn answer_in_pause(world: &mut World, shell: &mut dyn Shell) -> Outcome {
    world.wishes.clear();
    battle_step::answer_in_pause(world, &mut Game { shell })
}

/// A battle that is written down while it is played.
pub struct Play<W: Write> {
    pub world: World,
    recorder: Recorder<W>,
}

impl<W: Write> Play<W> {
    pub fn begin(files: &dyn Files, beginning: &Beginning, out: W) -> Result<Self, String> {
        let world = open(files, beginning)?;
        let recorder = Recorder::begin(out, beginning).map_err(|e| format!("the play can not be recorded: {e}"))?;
        Ok(Play { world, recorder })
    }

    pub fn step(&mut self, heard: &Heard, shell: &mut dyn Shell) -> Result<Outcome, String> {
        self.recorder.step(&mut self.world, heard, shell, step).map_err(|e| format!("the play can not be recorded: {e}"))
    }

    /// The menu of a pause gets the keys between two steps.
    pub fn answer(&mut self, heard: &Heard, shell: &mut dyn Shell) -> Result<Outcome, String> {
        self.recorder.answer(&mut self.world, heard, shell, answer_in_pause).map_err(|e| format!("the play can not be recorded: {e}"))
    }

    pub fn end(self) -> Result<World, String> {
        self.recorder.end().map_err(|e| format!("the end of the play can not be recorded: {e}"))?;
        Ok(self.world)
    }
}

/// Plays a recording through without a picture. `each` sees the battle after every step.
pub fn play_back(files: &dyn Files, recording: &[u8], mut each: impl FnMut(&World, Outcome)) -> Result<(World, u32, Stop), String> {
    let (beginning, mut replay) = Replay::read(recording).map_err(|stop| format!("{stop:?}"))?;
    let mut world = open(files, &beginning)?;
    loop {
        let step = if replay.is_answer_next() { answer_in_pause } else { step };
        match replay.step(&mut world, step) {
            Ok(outcome) => each(&world, outcome),
            Err(stop) => return Ok((world, replay.steps, stop)),
        }
    }
}
