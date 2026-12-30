//! The sound of a film: blocks of frequencies, whose parts are as loud as the ear needs them, each faded over into the next.

use crate::bits::Bits;
use crate::film::Track;
use crate::{Error, Result};

/// Decodes a track, packet by packet. Two channels are one signal, in which left and right take turns.
pub struct Sound {
    /// Samples of a block, and how many of them are faded over into the next.
    length: usize,
    fade: usize,
    /// Where each part of the frequencies begins, that has a loudness of its own.
    parts: Vec<usize>,
    /// The last samples of the block before.
    rest: Option<Vec<i16>>,
    turns: Vec<(f64, f64)>,
}

/// The limits of what the ear hears as one, in hertz (Zwicker's critical bands).
const LIMITS: [u32; 25] = [
    0, 100, 200, 300, 400, 510, 630, 770, 920, 1080, 1270, 1480, 1720, 2000, 2320, 2700, 3150, 3700, 4400, 5300, 6400, 7700, 9500, 12000,
    15500,
];

impl Sound {
    pub fn new(track: Track) -> Result<Sound> {
        if track.is_other_kind {
            return Err(Error("the sound of the film is of a kind that is not known here"));
        }
        let channels = if track.is_stereo { 2 } else { 1 };
        let length = channels * match track.samples_per_second {
            ..22050 => 512,
            22050..44100 => 1024,
            _ => 2048,
        };
        let highest = (track.samples_per_second * channels as u32).div_ceil(2);
        let parts = LIMITS.iter().filter(|&&limit| limit < highest).map(|&limit| limit as usize * (length / 2) / highest as usize);
        let turns = (0..length / 2).map(|i| (std::f64::consts::TAU * i as f64 / length as f64).sin_cos());
        Ok(Sound { length, fade: length / 16, parts: parts.collect(), rest: None, turns: turns.collect() })
    }

    /// The samples of a packet, of which there are so many bytes.
    pub fn decode(&mut self, packet: &[u8], bytes: usize) -> Result<Vec<i16>> {
        let mut bits = Bits::new(packet);
        let mut samples = Vec::new();
        while samples.len() * 2 < bytes {
            let mut block = self.block(&mut bits);
            bits.align();
            if bits.ran_out() {
                return Err(Error("the sound of the film ends too early"));
            }
            if let Some(rest) = &self.rest {
                for (i, (sample, &before)) in (0..).zip(block.iter_mut().zip(rest)) {
                    let part = |sample: i16, weight: i32| (i32::from(sample) * weight).div_euclid(rest.len() as i32) as i16;
                    *sample = part(before, rest.len() as i32 - i).wrapping_add(part(*sample, i));
                }
            }
            self.rest = Some(block.split_off(self.length - self.fade));
            samples.append(&mut block);
        }
        samples.truncate(bytes / 2);
        Ok(samples)
    }

    fn block(&self, bits: &mut Bits) -> Vec<i16> {
        let mut sizes = vec![0.0; self.length];
        // Those of 0 Hz and of the highest frequency have no direction, only a size.
        sizes[0] = precise(bits);
        sizes[1] = precise(bits);
        let loudness: Vec<f64> = self.parts.iter().map(|_| {
            const STEP: f32 = 0.664;
            const TENTH: f32 = 0.1;
            let power = f64::from(bits.take(8) as f32 * STEP) * f64::from(TENTH);
            f64::from(10f64.powf(power) as f32)
        }).collect();
        read_sizes(bits, &mut sizes[2..]);
        let ends = self.parts.iter().skip(1).copied().chain([self.length / 2]);
        for ((&begin, end), loudness) in self.parts.iter().zip(ends).zip(loudness) {
            sizes[2 * begin.max(1)..2 * end.max(1)].iter_mut().for_each(|size| *size *= loudness);
        }
        self.to_samples(&sizes)
    }

    fn to_samples(&self, sizes: &[f64]) -> Vec<i16> {
        let length = self.length;
        let mut waves = vec![(0.0, 0.0); length];
        (waves[0].0, waves[length / 2].0) = (sizes[0], sizes[1]);
        for (i, pair) in sizes.as_chunks::<2>().0.iter().enumerate().skip(1) {
            waves[i] = (pair[0], -pair[1]);
            waves[length - i] = (pair[0], pair[1]);
        }
        self.transform(&mut waves);
        let scale = f64::from(1.0 / (length as f32).sqrt());
        waves.iter().map(|wave| (wave.0 * scale).round_ties_even() as i16).collect()
    }

    /// The inverse Fourier transform; the number of waves is a power of two.
    fn transform(&self, waves: &mut [(f64, f64)]) {
        let unused = usize::BITS - waves.len().trailing_zeros();
        for i in 0..waves.len() {
            let other = i.reverse_bits() >> unused;
            if other > i {
                waves.swap(i, other);
            }
        }
        let mut half = 1;
        while half < waves.len() {
            let step = self.length / (2 * half);
            for group in waves.chunks_exact_mut(2 * half) {
                let (first, second) = group.split_at_mut(half);
                for ((a, b), (sine, cosine)) in first.iter_mut().zip(second).zip(self.turns.iter().step_by(step)) {
                    let turned = (b.0 * cosine - b.1 * sine, b.0 * sine + b.1 * cosine);
                    *b = (a.0 - turned.0, a.1 - turned.1);
                    *a = (a.0 + turned.0, a.1 + turned.1);
                }
            }
            half *= 2;
        }
    }
}

/// A number of 29 bits with its point somewhere.
fn precise(bits: &mut Bits) -> f64 {
    let point = bits.take(5) as i32 - 23;
    let size = f64::from(bits.take(23)) * 2f64.powi(point);
    if bits.is_set() { -size } else { size }
}

/// Runs of numbers, each with the bits its largest one needs.
fn read_sizes(bits: &mut Bits, mut sizes: &mut [f64]) {
    const TOGETHER: usize = 8;
    const RUNS: [usize; 16] = [2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 32, 64];
    while !sizes.is_empty() {
        let run = if bits.is_set() { RUNS[bits.take(4) as usize] } else { 1 };
        let width = bits.take(4);
        let (now, later) = sizes.split_at_mut((run * TOGETHER).min(sizes.len()));
        if width != 0 {
            now.fill_with(|| {
                let size = bits.take(width) as i32;
                bits.with_sign(size).into()
            });
        }
        sizes = later;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACK: Track = Track { samples_per_second: 44100, is_stereo: true, is_other_kind: false };

    #[test]
    fn a_wave_comes_out_as_a_wave() {
        let sound = Sound::new(TRACK).unwrap();
        assert_eq!((sound.length, sound.fade, sound.parts.len()), (4096, 256, 25));
        let mut sizes = vec![0.0; 4096];
        sizes[6] = 32_000.0;
        for (i, sample) in sound.to_samples(&sizes).into_iter().enumerate() {
            let wave = 1000.0 * (std::f64::consts::TAU * 3.0 * i as f64 / 4096.0).cos();
            assert!((f64::from(sample) - wave).abs() <= 0.5001);
        }
    }

    #[test]
    fn sound_that_ends_early_is_an_error() {
        assert!(Sound::new(TRACK).unwrap().decode(&[0; 20], 7680).is_err());
        assert!(Sound::new(Track { is_other_kind: true, ..TRACK }).is_err());
    }
}
