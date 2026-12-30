//! Medals as models that turn on the page of the result.

use hogs_formats::Files;
use hogs_sim::bones::Frame;
use retro_wgpu::{Gpu, Renderer};

use crate::hud::list::{Layout, SCREEN};
use crate::scene::eye::{Eye, USUAL};
use crate::scene::models::{read_archive, Build, Look, Mesh, Painter};
use crate::scene::textures::{read_textures, Points, Sheet};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Medal {
    /// To the right of the eye, above the ground on which it stands, and ahead.
    pub place: [f32; 3],
    /// Of 255.
    pub solid: f32,
}

pub struct Medals {
    painter: Painter,
    sheet: Sheet,
    mesh: Mesh,
}

/// How a medal stands after so many milliseconds. It turns once in four fifths of a second, and the model stands on its head.
fn frame(place: [f32; 3], milliseconds: f32) -> Frame {
    const STEPS: f32 = 4096.0;
    const STEPS_EACH: f32 = 5.0;
    let (sin, cos) = ((milliseconds * STEPS_EACH).rem_euclid(STEPS) / STEPS * std::f32::consts::TAU).sin_cos();
    Frame { turn: [[sin, 0.0, -cos], [0.0, -1.0, 0.0], [cos, 0.0, sin]], place }
}

/// The eye looks along the third axis, so that the first one goes to the right.
pub(super) fn eye(window: (u32, u32)) -> Eye {
    const HEIGHT: f32 = 50.0;
    const AHEAD: f32 = 1024.0;
    // In a window that is higher than the screen of the original the page only fills its width.
    let part = Layout::of(window).scale * SCREEN[1] / window.1.max(1) as f32;
    Eye { place: [0.0, HEIGHT, 0.0], rise: 0.0, heading: AHEAD, narrow: USUAL as f32 * part }
}

impl Medals {
    pub fn load(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files) -> Result<Medals, String> {
        const MODEL: &str = "chars/propoint.mad";
        const PICTURES: &str = "chars/propoint.mtd";
        // Their colours are not changed as those in a mission are.
        let pictures: Vec<Points> = read_textures(files, PICTURES)?.iter().map(Points::of_thing).collect();
        let sheet = Sheet::new(gpu, renderer, &pictures)?;
        let models = read_archive(files, MODEL)?;
        let model = models.first().ok_or_else(|| format!("{MODEL}: no model"))?;
        let build = Build { size: [1.0; 3], without_gaps: false, has_bones: false, face: [None; 2], is_repaired: false };
        let mesh = Mesh::new(gpu, renderer, model, &sheet, &build)?;
        let mut painter = Painter::new(gpu, renderer)?;
        // No haze on a page.
        painter.haze = [1.0e6, 2.0e6];
        Ok(Medals { painter, sheet, mesh })
    }

    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        self.sheet.close(renderer);
        self.mesh.close(renderer);
    }

    /// Draws them over the page.
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, medals: &[Medal], milliseconds: f32, window: (u32, u32)) {
        renderer.clear(None, Some(1.0), None);
        renderer.set_view(&eye(window).view(window));
        for medal in medals {
            let look = Look { sheet: &self.sheet, part: 0, shift: [0.0; 2], solid: medal.solid };
            self.painter.draw_rigid(gpu, renderer, &self.mesh, &look, &frame(medal.place, milliseconds));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_medal_stands_beside_its_words() {
        let close = |a: f32, b: f32| (a - b).abs() < 0.1;
        let [x, y, _] = eye((640, 480)).on_screen([1950.0, 700.0, 7000.0]).unwrap();
        assert!(close(x, 453.7) && close(y, 195.4), "{x} {y}");
        // In a high window everything is as wide as the window: half as large here for the same height.
        let [x, ..] = eye((640, 960)).on_screen([1950.0, 700.0, 7000.0]).unwrap();
        assert!(close(x - 320.0, 66.9), "{x}");
    }

    #[test]
    fn it_turns_round() {
        let turn = |ms: f32| frame([0.0; 3], ms).turn[0].map(|v| (v * 1000.0).round() / 1000.0);
        assert_eq!(turn(0.0), [0.0, 0.0, -1.0]);
        assert_eq!(turn(204.8), [1.0, 0.0, 0.0]);
        assert_eq!(turn(819.2), [0.0, 0.0, -1.0]);
    }
}
