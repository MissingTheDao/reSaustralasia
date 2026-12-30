//! From where the battle is seen: places in the world, on the screen, and how far away they are.

use retro_wgpu::{Mat4, View};
use std::f32::consts::TAU;

/// The screen the original's numbers count in. Its height always fills ours; to the sides there may be more.
pub const SCREEN: [f32; 2] = [640.0, 480.0];
/// The narrowness of the usual view, and by how much more the telescope can make it.
pub const USUAL: i32 = 15;
const TELESCOPE: i32 = 45;
/// Steps of an angle in a full turn.
const STEPS: f32 = 4096.0;

/// Nothing nearer than this is drawn, nor farther; the longest way across a map is half as long.
const NEAR: f32 = 16.0;
const FAR: f32 = 100_000.0;
/// The sky is a real dome, far beyond everything else.
const SKY: [f32; 2] = [1_000.0, 50_000_000.0];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eye {
    pub place: [f32; 3],
    /// In steps of an angle. The eye never lies on its side in a battle.
    pub rise: f32,
    pub heading: f32,
    /// [`USUAL`] up to four times that.
    pub narrow: f32,
}

/// To the right, up and ahead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axes(pub [[f32; 3]; 3]);

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn mix(a: f32, b: f32, part: f32) -> f32 {
    a + (b - a) * part
}

pub fn mix_places(a: [f32; 3], b: [f32; 3], part: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| mix(a[i], b[i], part))
}

/// Between two angles, the short way round.
pub fn mix_angles(a: f32, b: f32, part: f32) -> f32 {
    let way = (b - a + STEPS / 2.0).rem_euclid(STEPS) - STEPS / 2.0;
    a + way * part
}

/// How narrow the view is to become for a telescope that is set so far.
pub fn narrowness(zoom: i32) -> i32 {
    USUAL + zoom * TELESCOPE / hogs_sim::camera::Camera::NEAREST
}

/// The view gets there in steps, a third of the rest each time.
pub fn towards(now: i32, goal: i32) -> i32 {
    let way = (f64::from(goal - now) * 0.333) as i32;
    now + if way == 0 { (goal - now).signum() } else { way }
}

impl Eye {
    pub fn axes(&self) -> Axes {
        let ((sin, cos), (up, flat)) = ((self.heading / STEPS * TAU).sin_cos(), (self.rise / STEPS * TAU).sin_cos());
        Axes([[sin, 0.0, -cos], [-cos * up, flat, -sin * up], [cos * flat, up, sin * flat]])
    }

    /// How far to the right, up and ahead a place is.
    pub fn seen(&self, place: [f32; 3]) -> [f32; 3] {
        let from_here = [0, 1, 2].map(|i| place[i] - self.place[i]);
        self.axes().0.map(|axis| dot(axis, from_here))
    }

    /// Length on a screen of the original's height of something as long as it is far away.
    pub fn focus(&self) -> f32 {
        SCREEN[1] * self.narrow / USUAL as f32
    }

    /// Where a place is on the original's screen, and how far ahead. `None` for what is behind.
    pub fn on_screen(&self, place: [f32; 3]) -> Option<[f32; 3]> {
        let [right, up, ahead] = self.seen(place);
        if ahead <= 0.0 {
            return None;
        }
        let part = self.focus() / ahead;
        Some([SCREEN[0] / 2.0 + right * part, SCREEN[1] / 2.0 - up * part, ahead])
    }

    pub fn view(&self, size: (u32, u32)) -> View {
        self.view_between(size, [NEAR, FAR])
    }

    pub fn view_of_sky(&self, size: (u32, u32)) -> View {
        self.view_between(size, SKY)
    }

    fn view_between(&self, size: (u32, u32), [near, far]: [f32; 2]) -> View {
        let Axes([right, up, ahead]) = self.axes();
        let mut turn: Mat4 = [0.0; 16];
        for i in 0..3 {
            (turn[4 * i], turn[4 * i + 1], turn[4 * i + 2]) = (right[i], up[i], -ahead[i]);
        }
        (turn[12], turn[13], turn[14], turn[15]) = (-dot(right, self.place), -dot(up, self.place), dot(ahead, self.place), 1.0);
        let (width, height) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let high = 2.0 * self.focus() / SCREEN[1];
        let mut lens: Mat4 = [0.0; 16];
        (lens[0], lens[5]) = (high * height / width, high);
        (lens[10], lens[11], lens[14]) = (far / (near - far), -1.0, near * far / (near - far));
        View { screen: [width, height], ..View::new(turn, lens) }
    }
}

/// The depth, 0 to 1, that something so far ahead gets in [`Eye::view`].
pub fn depth(ahead: f32) -> f32 {
    let ahead = ahead.clamp(NEAR, FAR);
    FAR * (ahead - NEAR) / ((FAR - NEAR) * ahead)
}

/// From the original's screen to the window: how large, and where its left edge comes to lie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub scale: f32,
    pub left: f32,
}

impl Window {
    pub fn of(size: (u32, u32)) -> Window {
        let scale = size.1 as f32 / SCREEN[1];
        Window { scale, left: (size.0 as f32 - SCREEN[0] * scale) / 2.0 }
    }

    pub fn place(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [self.left + x * self.scale, y * self.scale]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: Eye = Eye { place: [100.0, 50.0, -30.0], rise: 0.0, heading: 0.0, narrow: USUAL as f32 };

    fn near(a: [f32; 3], b: [f32; 3]) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02), "{a:?} {b:?}");
    }

    #[test]
    fn looks_along_its_heading() {
        near(EYE.seen([1100.0, 50.0, -30.0]), [0.0, 0.0, 1000.0]);
        near(Eye { heading: 1024.0, ..EYE }.seen([100.0, 50.0, 970.0]), [0.0, 0.0, 1000.0]);
        near(Eye { rise: 1024.0, ..EYE }.seen([100.0, 1050.0, -30.0]), [0.0, 0.0, 1000.0]);
        // Looking along the first axis, the third one goes to the left.
        near(EYE.on_screen([1100.0, 50.0, -130.0]).unwrap(), [368.0, 240.0, 1000.0]);
        near(EYE.on_screen([1100.0, 150.0, -30.0]).unwrap(), [320.0, 192.0, 1000.0]);
        assert_eq!(EYE.on_screen([0.0, 50.0, -30.0]), None);
    }

    /// The card has to put a place where the original's own sums put it.
    #[test]
    fn card_and_sums_agree() {
        let eye = Eye { place: [-12531.0, 2553.0, -5749.0], rise: 3788.0, heading: 3982.0, narrow: 21.0 };
        let place = [-9000.0, 1200.0, -6100.0];
        let view = eye.view((1920, 1080));
        let times = |m: &Mat4, v: [f32; 4]| [0, 1, 2, 3].map(|row| (0..4).map(|column| m[4 * column + row] * v[column]).sum::<f32>());
        let [x, y, z, w] = times(&view.proj, times(&view.view, [place[0], place[1], place[2], 1.0]));
        let [sx, sy, ahead] = eye.on_screen(place).unwrap();
        let [wx, wy] = Window::of((1920, 1080)).place([sx, sy]);
        near([(x / w + 1.0) * 960.0, (1.0 - y / w) * 540.0, w], [wx, wy, ahead]);
        assert!((z / w - depth(ahead)).abs() < 1e-5);
    }

    #[test]
    fn the_telescope_narrows_in_steps() {
        assert_eq!([narrowness(0), narrowness(0x1000), narrowness(0x800)], [15, 60, 37]);
        let mut now = 15;
        let steps: Vec<i32> = std::iter::from_fn(|| (now != 60).then(|| { now = towards(now, 60); now })).collect();
        assert_eq!(steps[..4], [29, 39, 45, 49]);
        assert_eq!(towards(60, 15), 46);
        assert_eq!(towards(16, 15), 15);
    }

    #[test]
    fn angles_take_the_short_way() {
        assert_eq!(mix_angles(4090.0, 10.0, 0.5), 4098.0);
        assert_eq!(mix_angles(10.0, 4090.0, 0.5), 2.0);
    }
}
