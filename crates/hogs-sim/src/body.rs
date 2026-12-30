//! Bodies: where a thing is, how it lies, how it moves and what shape hits others.

use crate::math::{coarse_root, Matrix, Quaternion, Vector};

#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub place: Vector,
    /// How the body lies, twice: `rotation` is `turn` as a matrix.
    pub turn: Quaternion,
    pub rotation: Matrix,
    /// Other bodies go through it.
    pub hollow: bool,
    /// The camera and other onlookers look through it.
    pub clear: bool,
    /// Comes to rest when it has been slow for some steps.
    pub settles: bool,
    pub shape: Shape,
    /// What pulls on it besides hits, in the order it began. The place has room for two.
    pub pulls: Vec<Pull>,
    /// How well it holds on to the ground, and how much of its speed comes back from a hit.
    pub grip: f32,
    pub bounce: f32,
    /// Steps it has been slow for.
    pub slow_steps: u32,
    /// The square of its way in the last step it was in motion.
    pub went: f32,
    pub speed: Vector,
    /// What the pulls and hits of a step add up to.
    pub push: Vector,
    /// Takes part in the steps of the physics. A body at rest does not.
    pub moving: bool,
    pub mass: f32,
    /// Only bodies that turn have this.
    pub spin: Option<Spin>,
}

/// What turns a body.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spin {
    pub speed: Vector,
    pub push: Vector,
    /// One over the resistance to a turn about each axis.
    pub ease: Vector,
    /// Such a body stays upright by itself; the number says how willingly.
    pub upright: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pull {
    Gravity,
    /// Pigs fall by another number.
    PigGravity,
    Parachute,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// Half of its sides, and the ball around it.
    Box { half: Vector, radius: f32 },
    Ball { radius: f32 },
    /// The way of a bullet, without a width.
    Line { length: f32 },
}

impl Shape {
    /// A box with the given sides.
    pub fn of_sides(sides: Vector) -> Shape {
        let half = sides * 0.5;
        // The order of the sum is the original's.
        let radius = coarse_root(half.x * half.x + half.y * half.y + half.z * half.z);
        Shape::Box { half, radius }
    }

    pub fn radius(&self) -> f32 {
        match *self {
            Shape::Box { radius, .. } | Shape::Ball { radius } | Shape::Line { length: radius } => radius,
        }
    }
}

/// How willingly a body rights itself.
const UPRIGHT: f32 = 0.2;

/// Room for pulls in every body.
const PULLS: usize = 2;

impl Body {
    /// Something that is only somewhere, like the picture of an effect, cannot be touched.
    pub fn has_shape(&self) -> bool {
        !matches!(self.shape, Shape::Ball { radius: 0.0 })
    }

    /// A body that is hit and pushed but does not turn: pigs and vehicles.
    pub fn stiff(mass: f32, shape: Shape) -> Body {
        Body {
            place: Vector::ZERO,
            turn: Quaternion { x: 0.0, y: 0.0, z: 0.0, w: 1.0 },
            rotation: Matrix::ONE,
            hollow: false,
            clear: false,
            settles: true,
            shape,
            pulls: Vec::with_capacity(PULLS),
            grip: 0.1,
            bounce: 0.8,
            slow_steps: 0,
            went: 0.0,
            speed: Vector::ZERO,
            push: Vector::ZERO,
            moving: false,
            mass,
            spin: None,
        }
    }

    /// A body that tumbles when it is hit.
    pub fn tumbling(mass: f32, shape: Shape) -> Body {
        let mut body = Body::stiff(mass, shape);
        let radius = shape.radius();
        body.spin = Some(Spin { ease: ease(mass, Vector::new(radius, radius, radius)), ..Spin::default() });
        body
    }

    /// A tumbling body that rights itself: scenery and pickups.
    pub fn upright(mass: f32, shape: Shape) -> Body {
        let mut body = Body::tumbling(mass, shape);
        if let Some(spin) = &mut body.spin {
            spin.upright = Some(UPRIGHT);
        }
        (body.grip, body.bounce) = (0.8, 0.1);
        body
    }

    /// Makes a body that can stay upright do so with the usual strength.
    pub fn steady(&mut self) {
        if let Some(willing) = self.spin.as_mut().and_then(|spin| spin.upright.as_mut()) {
            *willing = UPRIGHT;
        }
    }

    /// Gives the body a box of the given sides, and the resistance to turning that goes with it.
    pub fn resize(&mut self, [x, y, z]: [i32; 3]) {
        let mass = self.mass;
        if let Some(spin) = &mut self.spin {
            spin.ease = ease(mass, Vector::new((x / 2) as f32, (y / 2) as f32, (z / 2) as f32));
        }
        self.shape = Shape::of_sides(Vector::new(x as f32, y as f32, z as f32));
    }

    pub fn set_rotation(&mut self, rotation: Matrix) {
        self.rotation = rotation;
        self.turn = Quaternion::from(rotation);
    }

    /// Lets a pull begin, if there is room for it.
    pub fn pull(&mut self, pull: Pull) {
        if self.pulls.len() < PULLS && !self.pulls.contains(&pull) {
            self.pulls.push(pull);
        }
    }

    /// Ends a pull. The last one takes its place in the row.
    pub fn release(&mut self, pull: Pull) {
        if let Some(i) = self.pulls.iter().position(|&p| p == pull) {
            self.pulls.swap_remove(i);
        }
    }

    pub fn stop(&mut self) {
        self.speed = Vector::ZERO;
        if let Some(spin) = &mut self.spin {
            spin.speed = Vector::ZERO;
        }
    }
}

/// Of a box with these half sides.
fn ease(mass: f32, half: Vector) -> Vector {
    let of = |a: f32, b: f32| 3.0 / ((a * a + b * b) * mass);
    Vector::new(of(half.z, half.y), of(half.z, half.x), of(half.y, half.x))
}
