//! When a battle takes its steps. A step is 40 ms long. A pass of the program takes all steps that are due and then shows one picture;
//! when none is due it shows nothing.
//!
//! The original's rule, and what follows from it: the time a battle reckons with (`hundredths`) runs with the clock of the PC, not with
//! the steps, and it is asked for anew after every step. Two PCs do not play the same battle. The program
//! itself therefore goes by [`Steps`](crate::steps::Steps) in both presets; this is kept as the measure for them: with a
//! [`FixedClock`](crate::clock::FixedClock) that moves on by one step before each pass both are the same.

use crate::clock::Clock;

/// Milliseconds.
pub const STEP: u32 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Runs,
    /// Things stand still and the battle's time, too, but its rules go on being asked (menus of the pause).
    Paused,
    /// The pause itself. With the window in the background not even the rules are asked.
    Halted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepResult {
    GoesOn,
    /// Over: left by the player.
    Left,
    /// Over: decided.
    Decided,
    /// Over in one of two more ways, 0 or 1, which get their names with the rules of the battle. Here the last picture is still shown,
    /// and it counts only if no further step was due.
    WithPicture(u8),
}

/// What a pass does with a battle, in this order.
pub trait Battle {
    fn flow(&self) -> Flow;
    /// Sound and the rules. `hundredths` is the battle's time.
    fn step(&mut self, hundredths: u32) -> StepResult;
    /// All things on the map, only while the battle runs.
    fn step_things(&mut self);
    /// While this holds, missed steps are not made up for: a slow PC then slows the battle down.
    fn may_fall_behind(&self) -> bool;
    /// Once in a pass with steps, before the picture. Uses chance numbers of the battle.
    fn after_steps(&mut self);
    fn picture(&mut self);
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pacing {
    /// When the last step was due. 0 before the first.
    last_step: u32,
    /// When the last pass asked for the time. 0 before the first.
    last_pass: u32,
    /// Milliseconds the battle has run.
    elapsed: u32,
    hundredths: u32,
}

impl Pacing {
    /// Goes on from a known moment: the last step due and the last pass on the clock, the time the battle has run, and its hundredths.
    pub fn at(last_step: u32, last_pass: u32, elapsed: u32, hundredths: u32) -> Pacing {
        Pacing { last_step, last_pass, elapsed, hundredths }
    }

    pub fn hundredths(&self) -> u32 {
        self.hundredths
    }

    pub fn pass(&mut self, clock: &mut impl Clock, window_active: bool, battle: &mut impl Battle) -> StepResult {
        let mut now = clock.now();
        if battle.flow() == Flow::Halted && !window_active {
            self.last_pass = now;
            self.last_step = now.wrapping_sub(STEP);
            return StepResult::GoesOn;
        }
        if self.last_pass == 0 {
            self.last_pass = now;
        }
        if battle.flow() == Flow::Runs {
            // A clock that jumped back counts as one step.
            let passed = now.wrapping_sub(self.last_pass);
            self.elapsed = self.elapsed.wrapping_add(if (passed as i32) < 0 { STEP } else { passed });
            self.hundredths = self.elapsed.wrapping_mul(100) / 1000;
        }
        if self.last_step == 0 {
            self.last_step = now.wrapping_sub(STEP);
        }
        let mut result = StepResult::GoesOn;
        if self.is_due(now) {
            let (mut left, mut decided) = (false, false);
            loop {
                // A battle that is over takes the steps that are still due.
                result = battle.step(self.hundredths);
                left |= result == StepResult::Left;
                decided |= result == StepResult::Decided;
                now = clock.now();
                self.last_step = self.last_step.wrapping_add(STEP);
                if battle.flow() == Flow::Runs {
                    battle.step_things();
                }
                if battle.may_fall_behind() {
                    self.last_step = now;
                    break;
                }
                if !self.is_due(now) {
                    break;
                }
            }
            battle.after_steps();
            // The player's leaving counts more than a decision.
            if left {
                result = StepResult::Left;
            } else if decided {
                result = StepResult::Decided;
            } else {
                battle.picture();
            }
        }
        self.last_pass = now;
        result
    }

    fn is_due(&self, now: u32) -> bool {
        now.wrapping_sub(self.last_step) as i32 >= STEP as i32
    }
}
