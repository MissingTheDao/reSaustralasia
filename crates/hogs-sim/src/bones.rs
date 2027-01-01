//! How a pig stands: its fifteen bones, from the movements of the files. The game computes them when it draws a pig and asks
//! them later where a shot leaves the barrel, so they belong to the battle.

use hogs_formats::model::{Bone, BONES};
use hogs_formats::movement::Pose;

use crate::math::{short, whole};
use crate::waves::Waves;

/// A turn and a place, as the drawing part of the game writes them: a corner times the turn's rows, one after the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub turn: [[f32; 3]; 3],
    pub place: [f32; 3],
}

impl Frame {
    pub const ONE: Frame = Frame { turn: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], place: [0.0; 3] };

    /// Turned by the three angles of a pose.
    pub fn of_turn([x, y, z]: [f32; 3]) -> Frame {
        let [x, y, z] = [x, y, z].map(f64::from);
        let short = |v: f64| v as f32;
        let (sin_x, cos_x) = (short(x.sine()), short(x.cosine()));
        let (sin_y, cos_y) = (short(y.sine()), short(y.cosine()));
        let (sin_z, cos_z) = (short(z.sine()), short(z.cosine()));
        // In two products a sine or cosine still has its full length.
        let cos_z_sin_y = short(z.cosine() * f64::from(sin_y));
        let sin_z_sin_y = sin_z * sin_y;
        let turn = [
            [cos_z * cos_y, short(x.sine() * f64::from(cos_z_sin_y)) - sin_z * cos_x, cos_x * cos_z_sin_y + sin_z * sin_x],
            [sin_z * cos_y, sin_x * sin_z_sin_y + cos_z * cos_x, cos_x * sin_z_sin_y - cos_z * sin_x],
            [-sin_y, cos_y * sin_x, cos_y * cos_x],
        ];
        Frame { turn, place: [0.0; 3] }
    }

    /// This frame seen from outside of `outer`, in which it lies.
    pub fn within(&self, outer: &Frame) -> Frame {
        let ([r0, r1, r2], b) = (self.turn, outer.turn);
        // What each part adds to a sum; the sums themselves go in the original's order, which is not the same everywhere.
        let part = |row: [f32; 3], column: usize| [0, 1, 2].map(|i| row[i] * b[i][column]);
        let from_last = |[x, y, z]: [f32; 3]| z + y + x;
        let from_first = |[x, y, z]: [f32; 3]| x + y + z;
        let turn = [
            [from_last(part(r0, 0)), from_first(part(r0, 1)), from_first(part(r0, 2))],
            [from_first(part(r1, 0)), { let [x, y, z] = part(r1, 1); x + z + y }, from_last(part(r1, 2))],
            [from_first(part(r2, 0)), from_first(part(r2, 1)), from_last(part(r2, 2))],
        ];
        let place = [
            from_last(part(self.place, 0)) + outer.place[0],
            from_first(part(self.place, 1)) + outer.place[1],
            from_first(part(self.place, 2)) + outer.place[2],
        ];
        Frame { turn, place }
    }

    /// Where a point of this frame is outside of it, in whole numbers.
    pub fn point(&self, point: [i16; 3]) -> [i16; 3] {
        let [x, y, z] = point.map(f32::from);
        let [a, b, c] = self.turn;
        [
            b[0] * y + a[0] * x + c[0] * z + self.place[0],
            b[1] * y + c[1] * z + a[1] * x + self.place[1],
            b[2] * y + a[2] * x + c[2] * z + self.place[2],
        ]
        .map(short)
    }
}

/// The movement and picture asked for, and those the pig still comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Course {
    pub movement: Option<usize>,
    pub picture: usize,
    pub from: Option<usize>,
    pub from_picture: usize,
    /// Pictures since the change, up to [`CHANGE`].
    pub step: i32,
}

/// What moves a pig's bones. Trunk and arms can follow another movement than hips and legs.
#[derive(Debug, Clone, PartialEq)]
pub struct Stance {
    pub legs: Course,
    pub trunk: Course,
    /// The last picture showed the pig without a change under way.
    pub settled: bool,
    pub bones: [Frame; BONES],
}

/// Pictures a change from one movement to another takes.
const CHANGE: i32 = 4;

/// The models are twice as large as the pigs.
const SIZE: f32 = 0.5;

/// Bones from here on follow the legs. The first bone, the hips, does it too.
const LEGS: usize = 9;

impl Course {
    /// Another movement from its first picture on.
    pub fn begin(&mut self, movement: Option<usize>) {
        self.from = std::mem::replace(&mut self.movement, movement);
        self.from_picture = std::mem::take(&mut self.picture);
    }

    /// Whether a change is under way, which has then come one picture further.
    fn goes_on(&mut self, settled: bool) -> bool {
        if self.movement == self.from || self.step >= CHANGE && !settled {
            self.from = self.movement;
            self.step = CHANGE;
            return false;
        }
        self.step = if settled { 1 } else { self.step + 1 };
        true
    }

    /// Part of the change that is done.
    fn part(&self) -> f32 {
        self.step as f32 / CHANGE as f32
    }
}

impl Default for Stance {
    fn default() -> Self {
        let bones = [Frame::ONE; BONES];
        Stance { legs: Course::default(), trunk: Course::default(), settled: true, bones }
    }
}

impl Stance {
    /// Works out the bones for the next picture. `pig` is where the pig stands and how it is turned.
    pub fn pose(&mut self, movements: &[Vec<Pose>], skeleton: &[Bone; BONES], pig: &Frame) {
        // When a change ends for the trunk before it ends for the legs, the picture it came from is still counted in the old
        // movement. The original then reads on into the movements that follow; what it finds has next to no weight.
        let pose = |movement: usize, picture: usize| {
            movements[movement..].iter().flatten().nth(picture).unwrap_or(&movements[movement][0])
        };
        if self.legs.movement != self.legs.from || self.trunk.movement != self.trunk.from {
            let settled = self.settled;
            // Both have to be asked.
            let changes = [&mut self.legs, &mut self.trunk].map(|course| course.goes_on(settled));
            self.settled = !changes.contains(&true);
            if !self.settled {
                let (legs, trunk) = self.mixed(pose);
                return self.set(&legs, &trunk, skeleton, pig);
            }
        }
        self.legs.from_picture = self.legs.picture;
        self.trunk.from_picture = self.trunk.picture;
        let legs = pose(self.legs.movement.expect("a pig without a movement"), self.legs.picture);
        let trunk = self.trunk.movement.map_or(legs, |movement| pose(movement, self.trunk.picture));
        self.set(legs, trunk, skeleton, pig);
    }

    /// Works out the bones at once for the movements asked for, without a change that is under way. Shots start from such a pose.
    /// The change goes on afterwards from where it was.
    pub fn pose_at_once(&mut self, movements: &[Vec<Pose>], skeleton: &[Bone; BONES], pig: &Frame) {
        let steps = [self.legs.step, self.trunk.step];
        let settled = std::mem::replace(&mut self.settled, false);
        (self.legs.step, self.trunk.step) = (CHANGE, CHANGE);
        self.pose(movements, skeleton, pig);
        [self.legs.step, self.trunk.step] = steps;
        self.settled = settled;
    }

    /// Legs and trunk between the poses before and now.
    fn mixed<'a>(&self, pose: impl Fn(usize, usize) -> &'a Pose) -> (Pose, Pose) {
        let (legs, trunk) = (&self.legs, &self.trunk);
        let to = pose(legs.movement.expect("a pig without a movement"), legs.picture);
        let from = pose(legs.from.expect("a pig that comes from nowhere"), legs.from_picture);
        let trunk_from = trunk.from.map_or(from, |movement| pose(movement, trunk.from_picture));
        let (trunk_to, trunk_part) = match trunk.movement {
            Some(movement) => (pose(movement, trunk.picture), trunk.part()),
            None => (to, legs.part()),
        };
        (mix(from, to, legs.part()), mix(trunk_from, trunk_to, trunk_part))
    }

    fn set(&mut self, legs: &Pose, trunk: &Pose, skeleton: &[Bone; BONES], pig: &Frame) {
        let hips = |turn: [f32; 3]| {
            let mut hips = Frame::of_turn(turn);
            hips.turn = hips.turn.map(|row| row.map(|v| v * SIZE));
            hips.place = [0, 1, 2].map(|i| (legs.place[i] + i32::from(skeleton[0].place[i])) as f32 * SIZE);
            hips.within(pig)
        };
        // The trunk hangs on hips that turn with it, whatever the legs do below.
        self.bones[0] = hips(trunk.turns[0]);
        for i in 1..BONES {
            if i == LEGS {
                self.bones[0] = hips(legs.turns[0]);
            }
            let turn = if i < LEGS { trunk.turns[i] } else { legs.turns[i] };
            let mut bone = Frame::of_turn(turn);
            bone.place = skeleton[i].place.map(f32::from);
            self.bones[i] = bone.within(&self.bones[skeleton[i].parent]);
        }
    }
}

/// Between two poses. The place counts in whole numbers.
fn mix(from: &Pose, to: &Pose, part: f32) -> Pose {
    let mut mixed = Pose { place: [0; 3], turns: [[0.0; 3]; BONES] };
    for axis in 0..3 {
        let (a, b) = (from.place[axis], to.place[axis]);
        mixed.place[axis] = whole((b - a) as f32 * part + a as f32) as i32;
        for ((mixed, from), to) in mixed.turns.iter_mut().zip(&from.turns).zip(&to.turns) {
            mixed[axis] = (to[axis] - from[axis]) * part + from[axis];
        }
    }
    mixed
}
