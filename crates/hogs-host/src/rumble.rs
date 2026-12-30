//! How the pad shakes. The game for the PC still has the patterns of the one for the PlayStation, counts them through and does
//! nothing with them; here they reach the motors.

/// What the two motors do in one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Motors {
    /// The heavy one, 0 to 255.
    pub strong: u8,
    /// The light one can only be on or off.
    pub weak: bool,
}

const PATTERNS: usize = 19;
/// Steps there is room for in a pattern.
const STEPS: usize = 25;
/// Rows of numbers begin at places that can be divided by eight.
const TABLE: usize = (PATTERNS * STEPS).next_multiple_of(8);

/// Gets stronger with the strength of a shot, and stays as strong as that until the shot goes off.
const GATHERS: usize = 17;
/// A gun turns: only while nothing else shakes the pad.
const TURNS: usize = 0;

/// The patterns, from the program of the game.
pub struct Patterns {
    weak: Vec<u8>,
    strong: Vec<u8>,
    lengths: Vec<u8>,
}

impl Patterns {
    /// How many bytes [`Patterns::read`] needs, from the first one of the light motor on.
    pub const BYTES: usize = 2 * TABLE + PATTERNS;

    pub fn read(bytes: &[u8]) -> Result<Patterns, String> {
        if bytes.len() < Self::BYTES {
            return Err(format!("patterns of the pad: {} bytes instead of {}", bytes.len(), Self::BYTES));
        }
        let (weak, rest) = bytes.split_at(TABLE);
        let (strong, lengths) = rest.split_at(TABLE);
        let lengths = &lengths[..PATTERNS];
        if weak.iter().any(|&on| on > 1) || lengths.iter().any(|&length| length == 0 || usize::from(length) > STEPS) {
            return Err("patterns of the pad: not there".to_string());
        }
        Ok(Patterns { weak: weak.to_vec(), strong: strong.to_vec(), lengths: lengths.to_vec() })
    }

    fn motors(&self, pattern: usize, step: usize) -> Motors {
        let at = pattern * STEPS + step;
        Motors { strong: self.strong[at], weak: self.weak[at] != 0 }
    }
}

/// The shaking of one player's pad.
pub struct Rumble {
    patterns: Patterns,
    /// Which pattern it is, and the step of it that comes next.
    runs: Option<(usize, usize)>,
}

/// A pattern is only pushed out by one that counts as much or more.
fn weight(pattern: usize) -> i32 {
    match pattern {
        2..=6 | 9 | 16 | GATHERS => 2,
        8 | 10 | 18 => 1,
        _ => 0,
    }
}

impl Rumble {
    pub fn new(patterns: Patterns) -> Rumble {
        Rumble { patterns, runs: None }
    }

    /// A pattern begins, if nothing more important is going on.
    pub fn begin(&mut self, pattern: i32) {
        let Some(pattern) = usize::try_from(pattern).ok().filter(|&pattern| pattern < PATTERNS) else { return };
        let is_free = self.runs.is_none_or(|(runs, _)| pattern != TURNS && weight(runs) <= weight(pattern));
        if is_free {
            self.runs = Some((pattern, 0));
        }
    }

    pub fn end(&mut self) {
        self.runs = None;
    }

    /// What the motors do from now on. Once for every step of the battle, after its wishes.
    pub fn step(&mut self) -> Motors {
        let Some((pattern, step)) = self.runs else { return Motors::default() };
        let length = usize::from(self.patterns.lengths[pattern]);
        let step = if step < length {
            step
        } else if pattern == GATHERS {
            length - 1
        } else {
            self.runs = None;
            return Motors::default();
        };
        self.runs = Some((pattern, step + 1));
        self.patterns.motors(pattern, step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pattern lasts two steps, with its number and then a hundred more for the heavy motor. The light one runs in the first.
    fn rumble() -> Rumble {
        let mut bytes = vec![0; Patterns::BYTES];
        for pattern in 0..PATTERNS {
            bytes[pattern * STEPS] = 1;
            bytes[TABLE + pattern * STEPS] = pattern as u8;
            bytes[TABLE + pattern * STEPS + 1] = pattern as u8 + 100;
            bytes[2 * TABLE + pattern] = 2;
        }
        Rumble::new(Patterns::read(&bytes).unwrap())
    }

    fn strong(rumble: &mut Rumble) -> u8 {
        rumble.step().strong
    }

    #[test]
    fn runs_through_once() {
        let mut r = rumble();
        assert_eq!(r.step(), Motors::default());
        r.begin(7);
        assert_eq!([r.step(), r.step(), r.step()], [Motors { strong: 7, weak: true }, Motors { strong: 107, weak: false }, Motors::default()]);
        r.begin(19);
        r.begin(-1);
        assert_eq!(r.step(), Motors::default());
    }

    #[test]
    fn a_shot_gathers_strength() {
        let mut r = rumble();
        r.begin(17);
        assert_eq!([(); 4].map(|_| strong(&mut r)), [17, 117, 117, 117]);
        r.end();
        assert_eq!(strong(&mut r), 0);
    }

    #[test]
    fn what_counts_more() {
        let mut r = rumble();
        r.begin(8);
        r.begin(7);
        assert_eq!(strong(&mut r), 8, "a blow counts more than a step");
        r.begin(10);
        assert_eq!(strong(&mut r), 10);
        r.end();
        r.begin(0);
        assert_eq!(strong(&mut r), 0);
        r.begin(0);
        assert_eq!(strong(&mut r), 100, "a gun that turns does not begin again and again");
    }

    #[test]
    fn refuses_other_bytes() {
        assert!(Patterns::read(&[0; 10]).is_err());
        assert!(Patterns::read(&vec![0; Patterns::BYTES]).is_err(), "no pattern without a length");
        assert!(Patterns::read(&vec![2; Patterns::BYTES]).is_err());
    }
}
