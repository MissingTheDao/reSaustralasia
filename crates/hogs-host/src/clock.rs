//! Where the time comes from. The original asks the PC for the time again and again within one pass, and every answer has a say in what
//! happens. So the game gets its time only from here, and a recording keeps every single answer.

use std::time::Instant;

/// Milliseconds since some moment, as the original's clock counts them: it goes round after 49 days.
pub trait Clock {
    fn now(&mut self) -> u32;
}

/// The clock of the PC.
pub struct RealClock {
    start: Instant,
}

impl RealClock {
    /// Starts at 1: the original takes a time of 0 for "never asked".
    pub fn start() -> Self {
        RealClock { start: Instant::now() }
    }
}

impl Clock for RealClock {
    fn now(&mut self) -> u32 {
        self.start.elapsed().as_millis() as u32 + 1
    }
}

/// For tests, and for a game tied to its steps: the time stands still until it is moved on.
#[derive(Debug, Clone, Copy)]
pub struct FixedClock(pub u32);

impl Clock for FixedClock {
    fn now(&mut self) -> u32 {
        self.0
    }
}

/// Hands on another clock and notes its answers.
pub struct RecordingClock<C> {
    clock: C,
    tape: TimeTape,
}

/// All answers of a clock, each as the distance to the one before: a byte for most.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeTape {
    bytes: Vec<u8>,
    last: u32,
}

impl TimeTape {
    fn push(&mut self, time: u32) {
        let mut distance = time.wrapping_sub(self.last);
        self.last = time;
        while distance >= 0x80 {
            self.bytes.push(distance as u8 | 0x80);
            distance >>= 7;
        }
        self.bytes.push(distance as u8);
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl<C: Clock> RecordingClock<C> {
    pub fn new(clock: C) -> Self {
        RecordingClock { clock, tape: TimeTape::default() }
    }

    pub fn finish(self) -> TimeTape {
        self.tape
    }
}

impl<C: Clock> Clock for RecordingClock<C> {
    fn now(&mut self) -> u32 {
        let time = self.clock.now();
        self.tape.push(time);
        time
    }
}

/// Gives the answers of a recording again. When a replay asks more or less often than the recording, it has gone another way: then
/// [`PlayedClock::check_end`] or the next question fails.
pub struct PlayedClock<'a> {
    left: &'a [u8],
    last: u32,
    overrun: bool,
}

impl<'a> PlayedClock<'a> {
    pub fn new(tape: &'a [u8]) -> Self {
        PlayedClock { left: tape, last: 0, overrun: false }
    }

    fn next(&mut self) -> Option<u32> {
        let mut distance = 0u32;
        for i in 0..5 {
            let (&byte, rest) = self.left.split_first()?;
            self.left = rest;
            distance |= u32::from(byte & 0x7f) << (7 * i);
            if byte < 0x80 {
                return Some(self.last.wrapping_add(distance));
            }
        }
        None
    }

    /// Whether every answer was used and none was missing.
    pub fn check_end(&self) -> Result<(), String> {
        match (self.overrun, self.left.len()) {
            (true, _) => Err("the replay asked for the time more often than the recording".into()),
            (_, 0) => Ok(()),
            (_, n) => Err(format!("{n} bytes of the recorded times were not used")),
        }
    }

    pub fn is_at_end(&self) -> bool {
        self.overrun || self.left.is_empty()
    }
}

impl Clock for PlayedClock<'_> {
    /// Past the end the time stands still, and the replay counts as failed.
    fn now(&mut self) -> u32 {
        match self.next() {
            Some(time) => self.last = time,
            None => self.overrun = true,
        }
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Listed(Vec<u32>);

    impl Clock for Listed {
        fn now(&mut self) -> u32 {
            self.0.remove(0)
        }
    }

    #[test]
    fn a_tape_gives_every_answer_again() {
        let times = [1, 1, 41, 200, 70_000, u32::MAX, 5];
        let mut recording = RecordingClock::new(Listed(times.to_vec()));
        assert_eq!(times.map(|_| recording.now()), times);
        let tape = recording.finish();
        let mut played = PlayedClock::new(tape.bytes());
        assert!(played.check_end().is_err(), "nothing used yet");
        assert_eq!(times.map(|_| played.now()), times);
        assert_eq!(played.check_end(), Ok(()));
        assert_eq!(played.now(), 5);
        assert!(played.check_end().is_err(), "one question too many");
    }

    #[test]
    fn a_broken_tape_is_noticed() {
        for tape in [&[0x80][..], &[0xff; 9]] {
            let mut played = PlayedClock::new(tape);
            played.now();
            assert!(played.check_end().is_err());
        }
    }
}
