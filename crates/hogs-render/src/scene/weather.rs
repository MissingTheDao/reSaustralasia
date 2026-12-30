//! Snow and rain: a hundred and twenty-eight flakes on the screen, in eight layers that lie one behind the other among the things of
//! the map. They fall by themselves and are left behind when the camera turns.

use retro_wgpu::{Gpu, LayoutId, Renderer};
use std::f32::consts::TAU;

use super::eye::{depth, mix, Eye, Window, SCREEN};
use super::flat::{Flat, Light};
use super::land::Falls;
use super::textures::{Sheet, Spot};

const FLAKES: usize = 128;
/// Flakes come in groups of so many: the first ones are nearest.
const LAYERS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Flake {
    before: [i32; 2],
    now: [i32; 2],
}

pub struct Weather {
    falls: Falls,
    flakes: Vec<Flake>,
    /// Number on the sheet of the first of its four pictures.
    first_picture: usize,
    /// Rise and heading of the camera in the last step.
    looked: Option<[i32; 2]>,
}

/// Cut off towards 0, as all numbers of the flakes are.
fn part(whole: f32, angle: i32, wave: fn(f32) -> f32) -> i32 {
    (wave(angle as f32 / 4096.0 * TAU) * whole) as i32
}

impl Weather {
    pub fn new(falls: Falls, first_picture: usize) -> Weather {
        // Where they begin has no meaning; the original takes numbers from the battle's row for it.
        let mut seed: u32 = 1;
        let mut lot = |count: i32| {
            seed = seed.wrapping_mul(214_013).wrapping_add(2_531_011);
            (seed >> 16 & 0x7fff) as i32 % count
        };
        let flakes = (0..FLAKES).map(|_| [lot(SCREEN[0] as i32), lot(SCREEN[1] as i32)]).map(|now| Flake { before: now, now }).collect();
        Weather { falls, flakes, first_picture, looked: None }
    }

    /// The camera's angles as they are now.
    pub fn step(&mut self, rise: i32, heading: i32) {
        let [last_rise, last_heading] = self.looked.replace([rise, heading]).unwrap_or([rise, heading]);
        let turned = [last_heading - heading, last_rise - rise];
        // Seen from above or below they fall less far, and to the side with the direction of the look.
        let (aside, down) = (part(16.0, heading, f32::sin), part(32.0, rise, f32::cos));
        let (speed, slower, more) = match self.falls {
            Falls::Snow => (4, 16, 1),
            Falls::Rain => (5, 4, 0),
        };
        for (i, flake) in self.flakes.iter_mut().enumerate() {
            let layer = (i % LAYERS) as i32;
            let speed = speed - (i as i32 & 3);
            let mut next = [
                flake.now[0] + aside * speed / slower - turned[0] / (LAYERS as i32 - layer),
                flake.now[1] + down * speed / slower - turned[1] / (LAYERS as i32 - layer) + more,
            ];
            flake.before = flake.now;
            for axis in 0..2 {
                let size = SCREEN[axis] as i32;
                let by = if next[axis] < 0 { size } else if next[axis] > size { -size } else { 0 };
                next[axis] += by;
                // The way over the edge is no way across the picture.
                flake.before[axis] += by;
            }
            flake.now = next;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, layout: LayoutId, sheet: &Sheet, eye: &Eye, size: (u32, u32), between: f32) {
        const HALF_WIDTH: f32 = 16.0;
        let half_height = (part(32.0, eye.rise as i32, f32::cos) / 2) as f32;
        let window = Window::of(size);
        let mut flat = Flat::default();
        // A window wider than the original's screen shows the same flakes again beside it.
        let beside = (window.left / (SCREEN[0] * window.scale)).ceil().max(0.0) as i32;
        for (i, flake) in self.flakes.iter().enumerate() {
            let layer = i % LAYERS;
            let spot: Spot = sheet.spots[self.first_picture + layer / 2];
            let [x, y] = [0, 1].map(|axis| mix(flake.before[axis] as f32, flake.now[axis] as f32, between));
            for screen in -beside..=beside {
                let x = x + screen as f32 * SCREEN[0];
                let [left, top] = window.place([x - HALF_WIDTH, y - half_height]);
                let [right, bottom] = window.place([x + HALF_WIDTH, y + half_height]);
                flat.quad([left, top, right, bottom], sheet.ends(spot), self.colour(layer), depth(ahead(layer)));
            }
        }
        flat.draw(gpu, renderer, layout, sheet, Light::Added);
    }

    fn colour(&self, layer: usize) -> [u8; 3] {
        let layer = layer as u8;
        match self.falls {
            Falls::Snow => [(LAYERS as u8 - layer) * 8; 3],
            Falls::Rain => [128 - layer * 10; 3],
        }
    }
}

/// How far away a layer is, for what stands before and behind it.
fn ahead(layer: usize) -> f32 {
    const APART: f32 = 100.0 * 2.777_777_8e-5 / 2e-6;
    (layer + 1) as f32 * APART
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flakes_fall_and_come_back() {
        let mut snow = Weather::new(Falls::Snow, 0);
        snow.flakes[0] = Flake { before: [100, 478], now: [100, 478] };
        snow.step(0, 0);
        // 32 a step, four times and a sixteenth, and one more.
        assert_eq!(snow.flakes[0], Flake { before: [100, -2], now: [100, 7] });
        snow.step(0, 1024);
        // To the side by 4, and the camera has turned by 1024 for the farthest eighth of it.
        assert_eq!(snow.flakes[0].now, [232, 16]);
        assert!((ahead(0) - 1388.9).abs() < 0.1);
    }

    #[test]
    fn rain_is_faster() {
        let mut rain = Weather::new(Falls::Rain, 0);
        rain.flakes[0] = Flake { before: [0, 0], now: [0, 0] };
        rain.step(0, 0);
        assert_eq!(rain.flakes[0].now, [0, 40]);
        assert_eq!((rain.colour(0), rain.colour(7)), ([128; 3], [58; 3]));
    }
}
