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

/// A row for each name.
pub fn seed_of(name: &str) -> u64 {
    name.bytes().enumerate().map(|(i, letter)| u64::from(letter) * (i as u64 * 7 + 3)).sum()
}

pub struct Chance {
    seed: u64,
    n: u64,
}

impl Chance {
    pub fn new(seed: u64) -> Chance {
        Chance { seed, n: 0 }
    }

    pub fn unit(&mut self) -> f64 {
        self.n += 1;
        nth(self.seed, self.n)
    }

    pub fn within(&mut self, (a, b): (f64, f64)) -> f64 {
        a + (b - a) * self.unit()
    }

    /// Bell curve about 0.
    pub fn bell(&mut self, width: f64) -> f64 {
        let a = 1.0 - self.unit();
        width * (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * self.unit()).cos()
    }

    pub fn whole(&mut self, (a, b): (i32, i32)) -> i32 {
        a + (f64::from(b - a) * self.unit()) as i32
    }
}
