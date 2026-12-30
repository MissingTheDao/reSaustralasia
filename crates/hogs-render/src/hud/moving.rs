//! Things on the screen that move: they change with every step of the battle, and pictures between two steps show them in
//! between. The original draws one picture for every step.

/// A number that has a value for each step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Glide {
    before: f32,
    now: f32,
}

impl Glide {
    pub fn at_rest(value: f32) -> Glide {
        Glide { before: value, now: value }
    }

    /// The value of the next step. Has to be told in every step, also when nothing changes.
    pub fn step(&mut self, value: f32) {
        (self.before, self.now) = (self.now, value);
    }

    pub fn now(&self) -> f32 {
        self.now
    }

    /// `part` of the way from the last step to this one.
    pub fn at(&self, part: f32) -> f32 {
        self.before + (self.now - self.before) * part
    }

    pub fn is_zero(&self) -> bool {
        self.before == 0.0 && self.now == 0.0
    }
}

/// How far an instrument is from its place while it comes in or goes: out of 100, for each step of its way. It goes a little
/// too far and swings back.
const WAY: [i32; 21] = [100, 100, 100, 95, 90, 87, 85, 78, 70, 65, 60, 30, 10, 5, 0, 3, 5, 2, 0, 0, 0];

pub fn way(step: i32) -> i32 {
    WAY[step.clamp(0, WAY.len() as i32 - 1) as usize]
}

/// An instrument that comes in from below and leaves the same way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slide {
    steps: i32,
    below: Glide,
}

impl Slide {
    const LAST: i32 = 19;
    /// This far below its place it is not seen.
    const AWAY: f32 = 200.0;

    /// Away.
    pub fn new() -> Slide {
        Slide { steps: 0, below: Glide::at_rest(Slide::AWAY) }
    }

    pub fn step(&mut self, is_wanted: bool) {
        self.steps = (self.steps + if is_wanted { 1 } else { -1 }).clamp(0, Slide::LAST);
        self.below.step(way(self.steps) as f32 * (Slide::AWAY / 100.0));
    }

    pub fn at(&self, part: f32) -> f32 {
        self.below.at(part)
    }

    pub fn is_seen(&self) -> bool {
        self.steps > 0 || self.below.at(0.0) < Slide::AWAY
    }
}

impl Default for Slide {
    fn default() -> Slide {
        Slide::new()
    }
}

/// From one angle to another the shorter way round.
pub fn between_angles(before: i32, now: i32, part: f32) -> f32 {
    let by = (now - before + 0x800).rem_euclid(0x1000) - 0x800;
    before as f32 + by as f32 * part
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instrument_swings_into_its_place() {
        let mut slide = Slide::new();
        assert!(!slide.is_seen());
        let ways: Vec<f32> = (0..20).map(|_| { slide.step(true); slide.at(1.0) }).collect();
        assert_eq!(ways[..4], [200.0, 200.0, 190.0, 180.0]);
        assert_eq!(ways[11..], [20.0, 10.0, 0.0, 6.0, 10.0, 4.0, 0.0, 0.0, 0.0]);
        slide.step(false);
        assert_eq!((slide.at(1.0), slide.is_seen()), (0.0, true));
        (0..20).for_each(|_| slide.step(false));
        assert!(!slide.is_seen());
    }

    #[test]
    fn angles_go_the_shorter_way() {
        assert_eq!(between_angles(0xff0, 0x10, 0.5), 4096.0);
        assert_eq!(between_angles(0x10, 0xff0, 0.5), 0.0);
        assert_eq!(between_angles(100, 200, 0.25), 125.0);
    }
}
