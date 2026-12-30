use hogs_host::clock::{Clock, FixedClock, PlayedClock, RecordingClock};
use hogs_host::pacing::{Battle, Flow, Pacing, StepResult, STEP};

/// Writes down what is asked of it.
struct Noted {
    log: Vec<String>,
    flow: Flow,
    falls_behind: bool,
    results: Vec<StepResult>,
}

impl Noted {
    fn new() -> Self {
        Noted { log: Vec::new(), flow: Flow::Runs, falls_behind: false, results: Vec::new() }
    }

    fn take(&mut self) -> String {
        std::mem::take(&mut self.log).join(" ")
    }
}

impl Battle for Noted {
    fn flow(&self) -> Flow {
        self.flow
    }
    fn step(&mut self, hundredths: u32) -> StepResult {
        self.log.push(format!("step@{hundredths}"));
        if self.results.is_empty() { StepResult::GoesOn } else { self.results.remove(0) }
    }
    fn step_things(&mut self) {
        self.log.push("things".into());
    }
    fn may_fall_behind(&self) -> bool {
        self.falls_behind
    }
    fn after_steps(&mut self) {
        self.log.push("after".into());
    }
    fn picture(&mut self) {
        self.log.push("picture".into());
    }
}

/// Answers from a list, one for each question.
struct Listed(Vec<u32>);

impl Clock for Listed {
    fn now(&mut self) -> u32 {
        self.0.remove(0)
    }
}

fn pass(pacing: &mut Pacing, battle: &mut Noted, times: &[u32]) -> StepResult {
    let mut clock = Listed(times.to_vec());
    let result = pacing.pass(&mut clock, true, battle);
    assert!(clock.0.is_empty(), "asked fewer times than expected");
    result
}

#[test]
fn takes_the_steps_that_are_due() {
    let (mut p, mut b) = (Pacing::default(), Noted::new());
    pass(&mut p, &mut b, &[1000, 1001]);
    assert_eq!(b.take(), "step@0 things after picture", "the first pass always has a step");
    pass(&mut p, &mut b, &[1030]);
    assert_eq!(b.take(), "", "too early: no step and no picture");
    pass(&mut p, &mut b, &[1125, 1126, 1127, 1128]);
    assert_eq!(b.take(), "step@12 things step@12 things step@12 things after picture", "1040, 1080 and 1120 were due");
}

#[test]
fn a_slow_step_brings_more_steps() {
    let (mut p, mut b) = (Pacing::default(), Noted::new());
    pass(&mut p, &mut b, &[1000, 1045, 1050]);
    assert_eq!(b.take(), "step@0 things step@0 things after picture");
    b.falls_behind = true;
    pass(&mut p, &mut b, &[1300, 1301]);
    assert_eq!(b.take(), "step@25 things after picture", "missed steps are dropped");
    pass(&mut p, &mut b, &[1340]);
    assert_eq!(b.take(), "", "the next one is due 40 ms after the last question");
}

#[test]
fn a_pause_stops_things_and_time() {
    let (mut p, mut b) = (Pacing::default(), Noted::new());
    pass(&mut p, &mut b, &[1000, 1000]);
    b.take();
    b.flow = Flow::Paused;
    pass(&mut p, &mut b, &[1040, 1040]);
    assert_eq!(b.take(), "step@0 after picture");
    b.flow = Flow::Halted;
    assert_eq!(p.pass(&mut Listed(vec![9000]), false, &mut b), StepResult::GoesOn);
    assert_eq!(b.take(), "", "in the background nothing at all");
    b.flow = Flow::Runs;
    pass(&mut p, &mut b, &[9001, 9001]);
    assert_eq!(b.take(), "step@0 things after picture", "nothing to make up for");
}

#[test]
fn the_end_of_a_battle() {
    use StepResult::{Decided, GoesOn, Left};
    for (results, end) in [(vec![Decided], Decided), (vec![Left, Decided], Left), (vec![Decided, Left], Left), (vec![Decided, GoesOn], Decided)] {
        let (mut p, mut b) = (Pacing::default(), Noted::new());
        pass(&mut p, &mut b, &[1000, 1000]);
        b.take();
        b.results = results;
        assert_eq!(pass(&mut p, &mut b, &[1080, 1080, 1080]), end);
        assert!(b.take().ends_with("things after"), "no picture of a battle that is over");
    }
}

#[test]
fn the_endings_with_a_picture() {
    use StepResult::{Decided, GoesOn, WithPicture};
    for (results, end, shown) in [(vec![GoesOn, WithPicture(1)], WithPicture(1), true), (vec![WithPicture(0), GoesOn], GoesOn, true), (vec![Decided, WithPicture(0)], Decided, false)] {
        let (mut p, mut b) = (Pacing::default(), Noted::new());
        pass(&mut p, &mut b, &[1000, 1000]);
        b.take();
        b.results = results;
        assert_eq!(pass(&mut p, &mut b, &[1080, 1080, 1080]), end);
        assert_eq!(b.take().ends_with("picture"), shown);
    }
}

#[test]
fn a_clock_that_jumps_back() {
    let (mut p, mut b) = (Pacing::default(), Noted::new());
    pass(&mut p, &mut b, &[1000, 1000]);
    pass(&mut p, &mut b, &[500]);
    assert_eq!(p.hundredths(), 4);
}

#[test]
fn tied_to_the_steps_every_pass_is_one_step() {
    let (mut p, mut b) = (Pacing::default(), Noted::new());
    let mut clock = FixedClock(STEP);
    for i in 0..1000 {
        p.pass(&mut clock, true, &mut b);
        assert_eq!(b.take(), format!("step@{} things after picture", 4 * i));
        clock.0 += STEP;
    }
}

#[test]
fn a_recording_plays_the_same_battle() {
    // A PC whose passes and steps take now short, now long.
    struct Uneven(u32, u32);
    impl Clock for Uneven {
        fn now(&mut self) -> u32 {
            self.1 = self.1.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            self.0 += self.1 >> 16 & 31;
            self.0
        }
    }
    let run = |clock: &mut dyn FnMut() -> u32, passes: usize| {
        struct Asked<'a>(&'a mut dyn FnMut() -> u32);
        impl Clock for Asked<'_> {
            fn now(&mut self) -> u32 {
                (self.0)()
            }
        }
        let (mut p, mut b) = (Pacing::default(), Noted::new());
        for _ in 0..passes {
            p.pass(&mut Asked(clock), true, &mut b);
        }
        (p, b.take())
    };
    let mut recording = RecordingClock::new(Uneven(7, 1));
    let first = run(&mut || recording.now(), 2000);
    let tape = recording.finish();
    let mut played = PlayedClock::new(tape.bytes());
    assert_eq!(run(&mut || played.now(), 2000), first);
    assert_eq!(played.check_end(), Ok(()));
    let mut other = PlayedClock::new(tape.bytes());
    run(&mut || other.now(), 1999);
    assert!(other.check_end().is_err(), "a replay that is a pass short is noticed");
}
