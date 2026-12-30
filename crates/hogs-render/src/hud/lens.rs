//! Where a place of the world is seen on the screen.

use hogs_sim::camera::{way, Camera};

use super::list::{radians, Layout};
use super::moving::between_angles;

/// The camera as one step left it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eye {
    pub place: [f32; 3],
    pub rise: i32,
    pub heading: i32,
    /// How large things are: a thing as far away as it is wide fills this many pixels.
    pub focus: f32,
}

impl Eye {
    /// Things are this large without a telescope.
    const USUAL: i32 = 15;
    const NEARER: i32 = 45;

    /// The camera after a step. The telescope takes a few steps to come nearer, but it is put away at once.
    pub fn next(before: Option<Eye>, camera: &Camera) -> Eye {
        const FOCUS: f32 = 32.0;
        let looks_through = matches!(camera.mode, way::SIGHT | way::GUN_SIGHT);
        let wanted = Eye::USUAL + camera.zoom * Eye::NEARER / Camera::NEAREST;
        let zoom = match before {
            Some(eye) if looks_through || camera.zoom != 0 => {
                let now = (eye.focus / FOCUS) as i32;
                let third = (f64::from(wanted - now) * 0.333) as i32;
                now + if third == 0 { (wanted - now).signum() } else { third }
            }
            _ => Eye::USUAL,
        };
        Eye { place: camera.place.map(f32::from), rise: camera.rise, heading: camera.heading, focus: zoom as f32 * FOCUS }
    }
}

/// What the picture shows, with all that is needed to find a place on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lens {
    place: [f32; 3],
    /// To the right, down and ahead.
    axes: [[f32; 3]; 3],
    focus: f32,
    middle: [f32; 2],
}

impl Lens {
    /// Between two steps. Where the camera has jumped nothing lies in between.
    pub fn between(before: &Eye, now: &Eye, part: f32, layout: &Layout) -> Lens {
        /// Farther than any camera glides in one step; not a number of the original.
        const JUMP: f32 = 2500.0;
        let way = [0, 1, 2].map(|i| now.place[i] - before.place[i]);
        let has_jumped = way.iter().map(|x| x * x).sum::<f32>() > JUMP * JUMP;
        let part = if has_jumped { 1.0 } else { part };
        let place = [0, 1, 2].map(|i| before.place[i] + way[i] * part);
        let rise = between_angles(before.rise, now.rise, part);
        let heading = between_angles(before.heading, now.heading, part);
        let focus = before.focus + (now.focus - before.focus) * part;
        Lens::new(place, rise, heading, focus, layout)
    }

    fn new(place: [f32; 3], rise: f32, heading: f32, focus: f32, layout: &Layout) -> Lens {
        let fine = |angle: f32| angle * (std::f32::consts::TAU / 4096.0);
        let ((sin_rise, cos_rise), (sin, cos)) = (fine(rise).sin_cos(), fine(heading).sin_cos());
        Lens {
            place,
            axes: [[sin, 0.0, -cos], [sin_rise * cos, -cos_rise, sin_rise * sin], [cos_rise * cos, sin_rise, cos_rise * sin]],
            focus,
            // The original's middle is one row too high.
            middle: [layout.size[0] / 2.0, layout.size[1] / 2.0 - 1.0],
        }
    }

    /// To the right, down and ahead of the camera.
    fn along_axes(&self, place: [f32; 3]) -> [f32; 3] {
        let from_eye = [0, 1, 2].map(|i| place[i] - self.place[i]);
        self.axes.map(|axis| axis.iter().zip(from_eye).map(|(a, b)| a * b).sum())
    }

    /// How far ahead or behind something is.
    pub fn distance(&self, place: [f32; 3]) -> f32 {
        self.along_axes(place)[2].abs()
    }

    /// Left, top, and how far ahead it is. Nothing for what lies behind the camera.
    pub fn see(&self, place: [f32; 3]) -> Option<[f32; 3]> {
        let [right, down, ahead] = self.along_axes(place);
        (ahead > 0.0).then(|| [self.middle[0] + right * self.focus / ahead, self.middle[1] + down * self.focus / ahead, ahead])
    }
}

/// The small map is a sheet that lies one step ahead of an eye which looks down on it; it turns with the camera.
pub struct Tabletop {
    sin: f32,
    cos: f32,
    /// How large the sheet is, from its middle to an edge.
    half: f32,
}

impl Tabletop {
    const FOCUS: f32 = 480.0;
    /// 1/12.8 of a full turn downwards.
    const RISE: i32 = 0xec0;
    /// From the middle of the world to its edge, with the map that much larger than the ground.
    const WORLD: f32 = 18884.0;

    pub fn new(heading: f32, half: f32) -> Tabletop {
        let (sin, cos) = (heading * (std::f32::consts::TAU / 4096.0)).sin_cos();
        Tabletop { sin, cos, half }
    }

    /// A place of the sheet, from -1 to 1 along both axes of the world, seen from the middle of the sheet.
    pub fn see(&self, [x, z]: [f32; 2]) -> [f32; 2] {
        let (sin_rise, cos_rise) = radians(Tabletop::RISE).sin_cos();
        let (x, z) = (x * self.half + cos_rise * self.cos, z * self.half + cos_rise * self.sin);
        let ahead = cos_rise * (x * self.cos + z * self.sin) + sin_rise * sin_rise;
        let right = x * self.sin - z * self.cos;
        let up = cos_rise * sin_rise - sin_rise * (x * self.cos + z * self.sin);
        [right * Tabletop::FOCUS / ahead, -up * Tabletop::FOCUS / ahead]
    }

    /// Where a thing of the world lies on the sheet.
    pub fn place([x, z]: [f32; 2]) -> [f32; 2] {
        [x / Tabletop::WORLD, z / Tabletop::WORLD]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: (u32, u32) = (640, 480);

    #[test]
    fn what_lies_ahead_is_in_the_middle() {
        let lens = Lens::new([100.0, 50.0, 0.0], 0.0, 0.0, 480.0, &Layout::of(LAYOUT));
        assert_eq!(lens.see([1100.0, 50.0, 0.0]), Some([320.0, 239.0, 1000.0]));
        // Heading 0 looks along x, and z grows to the left.
        let [x, y, _] = lens.see([1100.0, 150.0, 100.0]).unwrap();
        assert!((x - 272.0).abs() < 0.01 && (y - 191.0).abs() < 0.01, "{x} {y}");
        assert_eq!(lens.see([0.0, 50.0, 0.0]), None);
    }

    #[test]
    fn the_telescope_glides() {
        let mut camera = Camera { mode: way::SIGHT, ..Camera::default() };
        let eye = Eye::next(None, &camera);
        assert_eq!(eye.focus, 480.0);
        camera.zoom = Camera::NEAREST;
        assert_eq!(Eye::next(Some(eye), &camera).focus, (15.0 + 14.0) * 32.0);
        let nearest = Eye { focus: 59.0 * 32.0, ..eye };
        assert_eq!(Eye::next(Some(nearest), &camera).focus, 60.0 * 32.0);
        (camera.zoom, camera.mode) = (0, way::READY);
        assert_eq!(Eye::next(Some(nearest), &camera).focus, 480.0);
    }

    #[test]
    fn the_map_lies_before_the_eye() {
        let map = Tabletop::new(0.0, 0.151_072);
        let [x, y] = map.see([0.0, 0.0]);
        assert!(x.abs() < 0.01 && y.abs() < 0.01, "{x} {y}");
        let [far, near] = [map.see([1.0, 0.0]), map.see([-1.0, 0.0])];
        assert!(far[1] < 0.0 && near[1] > 0.0 && near[1].abs() > far[1].abs(), "{far:?} {near:?}");
        // What is to the left of the way ahead has a larger z.
        assert!(map.see([0.0, 1.0])[0] < 0.0);
    }
}
