//! The row of random numbers the battle draws from. Whoever asks changes what the next one gets, so the order of asking is
//! part of the game.

/// The C library's generator the game was built with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Random(pub u32);

impl Default for Random {
    /// The state of a program that has not chosen a seed.
    fn default() -> Self {
        Random(1)
    }
}

impl Random {
    /// The next number, 0 to 32767.
    pub fn draw(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.0 >> 16 & 0x7fff) as i32
    }

    /// One of `count` numbers from 0.
    pub fn below(&mut self, count: i32) -> i32 {
        self.draw() % count
    }
}

#[cfg(test)]
mod tests {
    use super::Random;

    #[test]
    fn the_known_beginning_of_the_row() {
        let mut random = Random::default();
        assert_eq!([(); 5].map(|_| random.draw()), [41, 18467, 6334, 26500, 19169]);
        assert_eq!(Random(0).draw(), 38);
    }
}
