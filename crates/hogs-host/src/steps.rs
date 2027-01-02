//! When the battle takes its steps, and how far a picture lies between two of them. The battle knows no other time than its steps, so
//! that it is the same on every PC and can be played again.

use std::time::Duration;

use hogs_sim::battle_step::STEP_TIME;

const STEP: Duration = Duration::from_millis(STEP_TIME as u64);
/// Behind by more than this the battle is not hurried after the clock: it was held up by something else than itself.
const MOST_AT_ONCE: u32 = 5;

#[derive(Debug, Clone, Default)]
pub struct Steps {
    /// Time that has gone by and has not become a step yet.
    waiting: Duration,
}

impl Steps {
    /// How many steps are due after so much more time.
    pub fn after(&mut self, passed: Duration) -> u32 {
        self.waiting += passed;
        let due = (self.waiting.as_nanos() / STEP.as_nanos()) as u32;
        if due > MOST_AT_ONCE {
            self.waiting = Duration::ZERO;
            return MOST_AT_ONCE;
        }
        self.waiting -= STEP * due;
        due
    }

    /// The next step can not be taken yet. It is due at once when it can, and until then the picture lies where the last one left everything.
    pub fn hold(&mut self) {
        self.waiting = STEP;
    }

    /// Where the picture lies: 0 where the step before the last one left everything, 1 where the last one did.
    pub fn part(&self) -> f32 {
        self.waiting.as_secs_f32() / STEP.as_secs_f32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_follow_the_time_and_not_the_pictures() {
        let ms = Duration::from_millis;
        for picture in [3, 7, 16, 40, 41, 100] {
            let mut steps = Steps::default();
            let count: u32 = (0..1000).map(|_| steps.after(ms(picture))).sum();
            assert_eq!(count, picture as u32 * 1000 / 40, "pictures of {picture} ms");
        }
        let mut steps = Steps::default();
        assert_eq!(steps.after(ms(10)), 0);
        assert_eq!(steps.part(), 0.25);
        assert_eq!(steps.after(ms(10_000)), MOST_AT_ONCE, "the PC was asleep");
        assert_eq!((steps.part(), steps.after(ms(39))), (0.0, 0));
        steps.hold();
        assert_eq!((steps.part(), steps.after(ms(0)), steps.part()), (1.0, 1, 0.0));
    }
}
