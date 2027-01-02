//! A battle begins before its ground is painted. Here the painted pieces come onto the sheet one after the other while it goes on: the nearest first, each
//! with a soft change, and only a few at a time, so that no picture is late because of it.

use std::time::{Duration, Instant};

use retro_wgpu::{Gpu, Renderer, TextureId};

use super::fine::{Levels, Ongoing};

/// How long a piece takes to change, and in how many steps.
const SOFT: Duration = Duration::from_millis(500);
const STEPS: u32 = 5;
/// So many pieces are written at most for one picture. A piece with its smaller ones is 136 KB.
const AT_ONCE: usize = 8;
/// So many change at the same time at most.
const CHANGING: usize = 40;
/// Who turns faster from one picture to the next sees no new piece begin. In 4096ths of a whole turn.
const TURNS_FAST: f32 = 40.0;
/// So often it is looked anew what is near.
const LOOKS_EVERY: u32 = 8;

struct Change {
    cell: usize,
    began: Instant,
    /// The step that is on the sheet.
    step: u32,
    painted: Levels,
}

pub struct Exchange {
    ongoing: Ongoing,
    texture: TextureId,
    /// Which cells are as they are to be, or on their way.
    is_begun: Vec<bool>,
    /// All cells, the nearest first.
    order: Vec<usize>,
    changing: Vec<Change>,
    pictures: u32,
    heading: f32,
}

impl Exchange {
    /// `is_painted`: what was done when the sheet was made.
    pub fn new(ongoing: Ongoing, texture: TextureId, is_painted: Vec<bool>) -> Exchange {
        Exchange { ongoing, texture, order: (0..is_painted.len()).collect(), is_begun: is_painted, changing: Vec::new(), pictures: 0, heading: 0.0 }
    }

    /// For every picture, before anything is drawn. `far`: how far each cell is from the eye now. `true`: all is done.
    pub fn go_on(&mut self, gpu: &Gpu, renderer: &mut Renderer, heading: f32, far: impl FnOnce() -> Vec<f32>) -> Result<bool, String> {
        if self.pictures.is_multiple_of(LOOKS_EVERY) {
            let far = far();
            self.ongoing.look_from(&far);
            self.order.sort_by(|&a, &b| far[a].total_cmp(&far[b]));
        }
        self.pictures += 1;
        let turn = (heading - self.heading).rem_euclid(4096.0);
        let is_still = turn.min(4096.0 - turn) < TURNS_FAST || self.pictures == 1;
        self.heading = heading;
        if is_still {
            for &cell in &self.order {
                if self.changing.len() >= CHANGING {
                    break;
                }
                if let Some(painted) = (!self.is_begun[cell]).then(|| self.ongoing.take(cell)).flatten() {
                    self.is_begun[cell] = true;
                    self.changing.push(Change { cell, began: Instant::now(), step: 0, painted });
                }
            }
        }
        let mut written = 0;
        for change in &mut self.changing {
            let step = ((change.began.elapsed().as_secs_f32() / SOFT.as_secs_f32() * STEPS as f32) as u32).min(STEPS);
            if step > change.step && written < AT_ONCE {
                let quick = self.ongoing.quick(change.cell);
                let mixed: Levels = if step == STEPS { std::mem::take(&mut change.painted) } else { quick.iter().zip(&change.painted).map(|(from, to)| mixed(from, to, step)).collect() };
                write(gpu, renderer, self.texture, &self.ongoing, change.cell, &mixed)?;
                change.step = step;
                written += 1;
            }
        }
        // Those that waited longest are the first next time.
        self.changing.retain(|change| change.step < STEPS);
        self.changing.sort_by_key(|change| change.step);
        Ok(self.changing.is_empty() && self.is_begun.iter().all(|&is_begun| is_begun))
    }

    /// How many of the pieces are as they are to be or on their way, and how many there are.
    pub fn begun(&self) -> [usize; 2] {
        [self.is_begun.iter().filter(|&&is_begun| is_begun).count(), self.is_begun.len()]
    }

    /// For pictures that are to show all of it: waits until everything is painted, and puts it on the sheet at once.
    pub fn finish(mut self, gpu: &Gpu, renderer: &mut Renderer) -> Result<(), String> {
        while !self.ongoing.is_painted() {
            std::thread::sleep(Duration::from_millis(5));
        }
        let changing = std::mem::take(&mut self.changing);
        let rest = (0..self.is_begun.len()).filter(|&cell| !self.is_begun[cell]).filter_map(|cell| Some((cell, self.ongoing.take(cell)?)));
        for (cell, painted) in changing.into_iter().map(|change| (change.cell, change.painted)).chain(rest) {
            write(gpu, renderer, self.texture, &self.ongoing, cell, &painted)?;
        }
        Ok(())
    }
}

/// `step` of [`STEPS`] on the way from one to the other.
fn mixed(from: &[u8], to: &[u8], step: u32) -> Vec<u8> {
    from.iter().zip(to).map(|(&from, &to)| ((u32::from(from) * (STEPS - step) + u32::from(to) * step + STEPS / 2) / STEPS) as u8).collect()
}

fn write(gpu: &Gpu, renderer: &mut Renderer, texture: TextureId, ongoing: &Ongoing, cell: usize, levels: &Levels) -> Result<(), String> {
    let ([left, top], side) = ongoing.place(cell);
    for (level, points) in levels.iter().enumerate() {
        let [x, y, side] = [left, top, side].map(|length| (length >> level) as u32);
        renderer.write_texture_region(gpu, texture, level as u32, x, y, side, side, points, None)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_begins_and_ends_with_the_two() {
        let (from, to) = ([0, 100, 255, 7], [255, 50, 0, 7]);
        assert_eq!(mixed(&from, &to, 0), from);
        assert_eq!(mixed(&from, &to, STEPS), to);
        assert_eq!(mixed(&from, &to, 1), [51, 90, 204, 7]);
    }
}
