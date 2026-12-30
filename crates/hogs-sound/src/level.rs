//! How loud, from which side and how high a sound is heard.

use hogs_sim::angles::{distance, heading_and_rise};

/// Where one listens from: the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Listener {
    pub place: [i16; 3],
    pub heading: i32,
}

/// What the player's settings leave of a sound, out of 100: all sounds, and its own kind among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volumes {
    pub all: i16,
    pub kind: i16,
}

/// Loudness and side are in hundredths of a decibel, as sound cards of that time took them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tone {
    pub loudness: i32,
    /// How much quieter the left side is; below zero the right one.
    pub side: i32,
    /// Pictures of the sound in a second.
    pub frequency: u32,
}

/// Nothing is heard at this loudness, and at this side only one speaker.
pub const NOTHING: i32 = 10_000;

/// The loudness of a volume. What is below a tenth of the full volume is not heard at all.
pub fn loudness(volume: i16, volumes: Volumes) -> i32 {
    const LEAST: i32 = 10;
    const FOR_EACH: i32 = 35;
    let volume = i32::from(volume.clamp(0, 100));
    let heard = i32::from(volumes.all) * volume / 100 * i32::from(volumes.kind) / 100;
    if heard < LEAST { -NOTHING } else { (heard - 100) * FOR_EACH }
}

/// The side of a sound, from -100 for the left one. Far out it comes from one speaker only.
pub fn side(pan: i16) -> i32 {
    const FOR_EACH: i32 = 40;
    const FAR_OUT: i32 = 3500;
    let side = i32::from(pan.clamp(-100, 100)) * FOR_EACH;
    if side.abs() > FAR_OUT { side.signum() * NOTHING } else { side }
}

/// A sound's own frequency is its pitch of 100.
pub fn frequency(own: u32, pitch: i32) -> u32 {
    (own as f32 * 0.01 * pitch as f32).clamp(100.0, 100_000.0) as u32
}

/// While somebody speaks everything that begins or changes is a quarter quieter.
pub fn below_speech(volume: i16, speaks: bool) -> i16 {
    if speaks && volume > 0 { (i32::from(volume) * 3 / 4).max(1) as i16 } else { volume }
}

impl Listener {
    /// Volume and side of what is heard from a place. What is not heard comes from no side.
    pub fn hear(&self, place: [i16; 3], volume: i16) -> (i16, i16) {
        let heard = self.volume_from(place, volume);
        (heard, if heard < 1 { 0 } else { self.pan_to(place) })
    }

    /// The same when a sound begins: then it has its side already, also if it is too far away to be heard.
    pub fn hear_first(&self, place: [i16; 3], volume: i16) -> (i16, i16) {
        (self.volume_from(place, volume), if volume < 1 { 0 } else { self.pan_to(place) })
    }

    /// What the way to a place leaves of a volume. Further away than half a map nothing is heard.
    fn volume_from(&self, place: [i16; 3], volume: i16) -> i16 {
        const FADES: u32 = 26_844;
        const ALL: u32 = 10_000;
        let away = distance(self.place, place);
        let lost = (away.wrapping_mul(away) as u32 / FADES).min(ALL);
        (i32::from(volume) * ((ALL - lost) / 100) as i32 / 100) as i16
    }

    /// The way to a place, clockwise from straight ahead: 4096 is once round. Height does not count.
    pub fn direction_of(&self, place: [i16; 3]) -> i32 {
        const HALF_TURN: i32 = 0x800;
        (HALF_TURN - self.angle_to(place)) & 0xfff
    }

    /// The same as the original counts it: from right behind, and over the right side to the front.
    fn angle_to(&self, place: [i16; 3]) -> i32 {
        const HALF_TURN: i32 = 0x800;
        let [direction, _] = heading_and_rise(self.place, place);
        (direction - self.heading - HALF_TURN) & 0xfff
    }

    /// From which side a place is heard, -100 to 100.
    fn pan_to(&self, place: [i16; 3]) -> i16 {
        let sine = (f64::from(self.angle_to(place)) * std::f64::consts::TAU / 4096.0).sin();
        (sine * 100.0) as f32 as i16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: Volumes = Volumes { all: 100, kind: 100 };

    #[test]
    fn volumes() {
        assert_eq!((loudness(100, FULL), loudness(50, FULL), loudness(10, FULL)), (0, -1750, -3150));
        assert_eq!((loudness(9, FULL), loudness(-5, FULL), loudness(200, FULL)), (-NOTHING, -NOTHING, 0));
        // Every one of the three is cut to a whole number: 80 % of 80 % of 99 is 63.
        assert_eq!(loudness(99, Volumes { all: 80, kind: 80 }), (63 - 100) * 35);
    }

    #[test]
    fn sides() {
        assert_eq!([0, 50, -50, 87, 88, 100, -88].map(side), [0, 2000, -2000, 3480, NOTHING, NOTHING, -NOTHING]);
    }

    #[test]
    fn frequencies() {
        assert_eq!([100, 50, 130, 97].map(|pitch| frequency(22_050, pitch)), [22_050, 11_025, 28_665, 21_388]);
        assert_eq!((frequency(5000, 1), frequency(44_100, 32_000)), (100, 100_000));
    }

    #[test]
    fn speech_comes_first() {
        assert_eq!([100, 45, 2, 1, 0].map(|volume| below_speech(volume, true)), [75, 33, 1, 1, 0]);
        assert_eq!(below_speech(100, false), 100);
    }

    #[test]
    fn by_distance() {
        let here = Listener::default();
        assert_eq!(here.volume_from([0; 3], 80), 80);
        // 8192 squared is a quarter of the way to silence: 25.00 % are lost, and what is left is cut to a whole percent.
        assert_eq!(here.volume_from([8192, 0, 0], 100), 75);
        assert_eq!(here.volume_from([0, 0, 16_384], 100), 0);
        assert_eq!(Listener { place: [-16_000; 3], heading: 0 }.volume_from([16_000; 3], 100), 0);
    }

    #[test]
    fn a_sound_begins_with_its_side() {
        let (here, far) = (Listener::default(), [0, 0, 16_384]);
        assert_eq!((here.hear(far, 100), here.hear_first(far, 100), here.hear_first(far, 0)), ((0, 0), (0, -100), (0, 0)));
    }

    #[test]
    fn by_direction() {
        let here = Listener::default();
        assert_eq!([[1000, 0, 0], [-1000, 0, 0]].map(|place| here.pan_to(place)), [0, 0]);
        assert_eq!([[0, 0, 1000], [0, 500, -1000]].map(|place| here.pan_to(place)), [-100, 100]);
        assert_eq!(Listener { heading: 0x400, ..here }.pan_to([1000, 0, 0]), 100);
    }
}
