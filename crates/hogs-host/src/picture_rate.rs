//! How many pictures a second.

use hogs_settings::{Setting, Settings};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureRate {
    /// One for each picture of the screen.
    Screen,
    Unlimited,
    PerSecond(u32),
}

impl PictureRate {
    pub fn of(settings: &Settings) -> Self {
        match settings.get(Setting::PictureRate) {
            "screen" => PictureRate::Screen,
            "unlimited" => PictureRate::Unlimited,
            number => PictureRate::PerSecond(number.parse().expect("a test makes sure that all others are numbers")),
        }
    }
}

/// Waits until the next picture is due. A picture that comes late does not make the next ones hurry.
#[derive(Debug)]
pub struct Limiter {
    length: Duration,
    next: Option<Instant>,
}

impl Limiter {
    pub fn new(rate: PictureRate) -> Self {
        let length = match rate {
            PictureRate::PerSecond(n) => Duration::from_secs(1) / n,
            _ => Duration::ZERO,
        };
        Limiter { length, next: None }
    }

    /// How long to wait at `now`, and notes when the picture after this one is due.
    fn step(&mut self, now: Instant) -> Duration {
        let due = self.next.filter(|&next| next > now).unwrap_or(now);
        self.next = Some(due + self.length);
        due - now
    }

    pub fn wait(&mut self) {
        let wait = self.step(Instant::now());
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_settings::Preset;

    #[test]
    fn every_value_of_the_setting_is_understood() {
        let mut settings = Settings::of(Preset::Original).unwrap();
        for value in Setting::PictureRate.values() {
            settings.set(Setting::PictureRate, value).unwrap();
            let rate = PictureRate::of(&settings);
            assert!(rate != PictureRate::PerSecond(0), "{value}");
        }
        settings.set(Setting::PictureRate, "144").unwrap();
        assert_eq!(PictureRate::of(&settings), PictureRate::PerSecond(144));
    }

    #[test]
    fn pictures_come_evenly() {
        let ms = Duration::from_millis;
        let start = Instant::now();
        let mut limiter = Limiter::new(PictureRate::PerSecond(25));
        assert_eq!(limiter.step(start), ms(0));
        assert_eq!(limiter.step(start + ms(10)), ms(30));
        assert_eq!(limiter.step(start + ms(130)), ms(0), "late");
        assert_eq!(limiter.step(start + ms(130)), ms(40), "no hurry afterwards");
        let mut none = Limiter::new(PictureRate::Unlimited);
        assert_eq!([none.step(start), none.step(start)], [ms(0); 2]);
    }
}
