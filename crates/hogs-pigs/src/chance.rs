//! Chance from a counter: the n-th number of a row depends on the row and on n only.

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The `n`-th number of the row, from 1 on: 0 up to, but not, 1.
pub fn nth(seed: u64, n: u64) -> f64 {
    (mix(n.wrapping_add(seed.wrapping_mul(1_000_003)).wrapping_mul(0x9e37_79b9_7f4a_7c15)) >> 11) as f64 * 2f64.powi(-53)
}

pub struct Row {
    seed: u64,
    n: u64,
}

impl Row {
    pub fn new(seed: u64) -> Row {
        Row { seed: seed * 16 + 15, n: 0 }
    }

    fn unit(&mut self) -> f64 {
        self.n += 1;
        nth(self.seed, self.n)
    }

    pub fn within(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }

    /// Bell curve about 0.
    pub fn bell(&mut self, width: f64) -> f64 {
        let a = self.unit();
        width * (-2.0 * (1.0 - a).ln()).sqrt() * (std::f64::consts::TAU * self.unit()).cos()
    }

    pub fn one_of(&mut self, [a, b]: [f32; 2]) -> f32 {
        if self.unit() < 0.5 { a } else { b }
    }

    pub fn many<T>(&mut self, n: usize, mut one: impl FnMut(&mut Row) -> T) -> Vec<T> {
        (0..n).map(|_| one(self)).collect()
    }
}
