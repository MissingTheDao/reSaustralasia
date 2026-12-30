//! The step of the bodies: what pulls on them, where that takes them, what they run into and how they come off it.

use crate::body::{Body, Pull};
use crate::contact::{Before, Found, Search, Touch};
use crate::math::{coarse_root, Matrix, Quaternion, Vector};
use crate::thing::{Kind, CELLS};
use crate::world::{ThingId, World};

/// A meeting that somebody still has to be told of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Impact {
    pub thing: ThingId,
    /// What it met, `None` for the ground.
    pub with: Option<ThingId>,
    pub normal: Vector,
    pub place: Vector,
    /// How fast they came together.
    pub force: f32,
    pub manner: Manner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manner {
    /// Mostly from above.
    Lands,
    /// Mostly from the side.
    Strikes,
    /// From below.
    Rises,
}

impl Manner {
    fn of(way: Vector) -> Manner {
        if way.y > 0.0 {
            Manner::Rises
        } else if way.x * way.x + way.z * way.z <= way.y * way.y {
            Manner::Lands
        } else {
            Manner::Strikes
        }
    }
}

/// What a pull does to a body. Gravity is a force; the others lead the body to a speed, faster at first.
fn force(pull: Pull, body: &Body) -> Vector {
    let towards = |fall: f32, steps: f32| (Vector::new(0.0, fall, 0.0) - body.speed) * body.mass / steps;
    match pull {
        Pull::Gravity => Vector::new(0.0, -10.0, 0.0) * body.mass,
        Pull::PigGravity => towards(-320.0, 32.0),
        Pull::Parachute => towards(-50.0, 51.0),
    }
}

fn product(a: Quaternion, b: Quaternion, factor: f32) -> Quaternion {
    let of = |q: Quaternion| Vector::new(q.x, q.y, q.z);
    let w = a.w * b.w - of(a).dot(of(b));
    let v = of(a).cross(of(b)) + of(a) * b.w + of(b) * a.w;
    Quaternion { x: v.x * factor, y: v.y * factor, z: v.z * factor, w: w * factor }
}

impl Body {
    /// One over the resistance to a turn, for a body that lies as this one does.
    fn ease(&self) -> Option<Matrix> {
        let ease = self.spin.as_ref()?.ease;
        let r = &self.rotation.0;
        let of = |i: usize, j: usize| r[j][2] * (r[i][2] * ease.z) + (r[j][1] * (r[i][1] * ease.y) + r[j][0] * (r[i][0] * ease.x));
        let (xy, xz, yz) = (of(0, 1), of(0, 2), of(1, 2));
        Some(Matrix([[of(0, 0), xy, xz], [xy, of(1, 1), yz], [xz, yz, of(2, 2)]]))
    }

    fn go(&mut self, is_shot: bool) {
        /// Parts of its speed a body loses in every step.
        const DRAG: f32 = 128.0;
        const SPIN_DRAG: f32 = 0.05;
        if !is_shot {
            self.speed = self.speed - self.speed / DRAG;
        }
        let gain = self.push / self.mass;
        self.place = self.place + self.speed;
        self.speed = gain + self.speed;
        self.push = Vector::ZERO;
        let Some(spin) = &mut self.spin else { return };
        spin.speed = spin.speed - spin.speed * SPIN_DRAG;
        let (speed, push) = (spin.speed, std::mem::take(&mut spin.push));
        let change = product(self.turn, Quaternion { x: speed.x, y: speed.y, z: speed.z, w: 0.0 }, -0.5);
        let Quaternion { x, y, z, w } = self.turn;
        self.turn = Quaternion { x: x + change.x, y: y + change.y, z: z + change.z, w: w + change.w }.renewed();
        self.rotation = Matrix::from(self.turn);
        if push != Vector::ZERO {
            let gain = self.ease().expect("a body that turns") * push;
            if let Some(spin) = &mut self.spin {
                spin.speed = spin.speed + gain;
            }
        }
    }

    /// Takes a blow at a place, seen from its middle. The blow counts against the way it goes.
    fn take(&mut self, at: Vector, blow: Vector) {
        /// An upright body gives in less with every blow, down to this.
        const FIRMEST: f32 = 0.02;
        const FIRMER: f32 = 0.005;
        if !self.moving {
            return;
        }
        self.speed = self.speed - blow / self.mass;
        let ease = self.ease();
        if let (Some(spin), Some(ease)) = (&mut self.spin, ease) {
            let mut twist = at.cross(blow);
            if let Some(willing) = &mut spin.upright {
                if *willing > FIRMEST {
                    *willing -= FIRMER;
                }
                twist = twist * *willing;
            }
            spin.speed = spin.speed - ease * twist;
        }
    }

    /// Speed of the body at a place, seen from its middle.
    fn speed_at(&self, at: Vector) -> Vector {
        match &self.spin {
            Some(spin) => self.speed + spin.speed.cross(at),
            None => self.speed,
        }
    }

    /// How much more easily a place gives way because the body turns.
    fn gives(&self, at: Vector, normal: Vector) -> Option<Vector> {
        Some((self.ease()? * at.cross(normal)).cross(at))
    }
}

/// What a body runs into.
enum Against<'a> {
    /// Something that cannot move, with its grip and bounce.
    Fixed([f32; 2]),
    Body(&'a Body),
}

/// The blow that parts two bodies at a place, along the normal and by friction. `None`: they part already.
fn blow(body: &Body, against: &Against, touch: &Touch) -> Option<Vector> {
    let (normal, place) = (touch.normal, touch.place);
    let at = place - body.place;
    let other = match against {
        Against::Body(other) => Some((*other, place - other.place)),
        Against::Fixed(_) => None,
    };
    let own = body.speed_at(at);
    let way = other.map_or(own, |(other, at)| own - other.speed_at(at));
    let along = way.dot(normal);
    if along >= 0.0 || along.is_nan() {
        return None;
    }
    let [grip, bounce] = match against {
        Against::Fixed(surface) => *surface,
        Against::Body(other) => [other.grip, other.bounce],
    };
    let (grip, wanted) = (grip * body.grip, -along * (bounce * body.bounce + 1.0));
    let turns = [body.gives(at, normal), other.and_then(|(other, at)| other.gives(at, normal))];
    let turning = match turns {
        [Some(a), Some(b)] => Some((a + b).dot(normal)),
        [Some(a), None] | [None, Some(a)] => Some(a.dot(normal)),
        [None, None] => None,
    };
    let strength = match (other, turning) {
        (None, None) => wanted * body.mass,
        (None, Some(turning)) => wanted / (1.0 / body.mass + turning),
        (Some((other, _)), turning) => {
            let gives = 1.0 / body.mass + 1.0 / other.mass;
            wanted / turning.map_or(gives, |turning| gives + turning)
        }
    };
    Some(normal * strength + friction(body, at, other, normal, way, along, strength * -grip))
}

/// Friction pulls against the way along the surface, but never more than it takes to stop that way.
fn friction(body: &Body, at: Vector, other: Option<(&Body, Vector)>, normal: Vector, way: Vector, along: f32, most: f32) -> Vector {
    let slide = way - normal * along;
    let square = slide.square();
    if square <= 0.0 {
        return Vector::ZERO;
    }
    let speed = coarse_root(square);
    let pull = slide / speed * most;
    let turned = |body: &Body, at: Vector| body.ease().map(|ease| (ease * at.cross(pull)).cross(at));
    let mut change = pull / body.mass - other.map_or(Vector::ZERO, |(other, _)| pull / other.mass);
    if let Some(turned) = turned(body, at) {
        change = turned + change;
    }
    if let Some(turned) = other.and_then(|(other, at)| turned(other, at)) {
        change = change - turned;
    }
    let change = change.coarse_length();
    if speed < change { pull * (speed / change) } else { pull }
}

/// Two bodies throw each other back. One at rest stands like a wall of the same stuff as the one that hits it.
pub fn strike(body: &mut Body, other: &mut Body, touch: &Touch) {
    if !other.moving {
        return hit_wall(body, [body.grip, body.bounce], touch);
    }
    let Some(blow) = blow(body, &Against::Body(other), touch) else { return };
    body.take(touch.place - body.place, Vector::ZERO - blow);
    other.take(touch.place - other.place, blow);
}

/// A body is thrown back by something that cannot move, with its grip and bounce.
pub fn hit_wall(body: &mut Body, wall: [f32; 2], touch: &Touch) {
    if let Some(blow) = blow(body, &Against::Fixed(wall), touch) {
        body.take(touch.place - body.place, Vector::ZERO - blow);
    }
}

/// Lets all that touches a body throw it back.
fn come_off(world: &mut World, id: ThingId, found: &Found) {
    for meeting in &found.meetings {
        let mut body = world.thing(id).body.clone();
        match meeting.with {
            None => hit_wall(&mut body, world.underfoot, &meeting.touch),
            Some(other) => {
                let thing = world.thing_mut(other);
                if thing.body.hollow {
                    continue;
                }
                match thing.kind {
                    Kind::Building(_) => hit_wall(&mut body, [thing.body.grip, thing.body.bounce], &meeting.touch),
                    _ => strike(&mut body, &mut thing.body, &meeting.touch),
                }
            }
        }
        world.thing_mut(id).body = body;
    }
}

/// Where a moving body was in the middle of its step, and how far it reaches from there.
struct Reach {
    middle: Vector,
    radius: f32,
}

/// All things that something in motion could touch in this step.
fn near_movers(world: &World) -> Vec<ThingId> {
    const ALONG: usize = 16;
    const LINE: f32 = 1200.0;
    let mut squares = [[false; ALONG]; ALONG];
    let mut movers = Vec::new();
    let (mut low, mut high) = ([32000.0f32; 2], [-32000.0f32; 2]);
    for &id in &world.moving {
        let thing = world.thing(id);
        if thing.body.hollow {
            continue;
        }
        let cell = usize::from(thing.cell);
        if cell != CELLS {
            let span = |at: usize| at.saturating_sub(1)..=(at + 1).min(ALONG - 1);
            for column in span(cell % ALONG) {
                squares[column][span(cell / ALONG)].fill(true);
            }
        }
        let half = thing.body.speed / 2.0;
        let radius = coarse_root(half.square()) + 0.1 + thing.body.shape.radius();
        for (i, at) in [thing.body.place.x, thing.body.place.z].into_iter().enumerate() {
            if at - radius <= low[i] {
                low[i] = at - radius;
            }
            if at + radius > high[i] {
                high[i] = at + radius;
            }
        }
        movers.push(Reach { middle: thing.body.place - half, radius });
    }
    let mut near = Vec::new();
    for (column, rows) in squares.iter().enumerate() {
        for row in (0..ALONG).filter(|&row| rows[row]) {
            for &id in &world.cells[column + row * ALONG] {
                let body = &world.thing(id).body;
                if body.hollow || !body.has_shape() {
                    continue;
                }
                let radius = body.shape.radius();
                let inside = [body.place.x, body.place.z].into_iter().enumerate().all(|(i, at)| low[i] <= at + radius && at - radius <= high[i]);
                let is_line = matches!(body.shape, crate::body::Shape::Line { .. });
                let reach = if is_line { radius + LINE } else { radius };
                let is_near = |mover: &Reach| (mover.middle - body.place).square() <= (reach + mover.radius) * (reach + mover.radius);
                if inside && movers.iter().any(is_near) {
                    near.push(id);
                }
            }
        }
    }
    near
}

/// Lets everything in motion go on for a step, through whatever is in its way.
pub(crate) fn drift(world: &mut World) {
    let movers = world.moving.clone();
    for &id in &movers {
        let body = &mut world.thing_mut(id).body;
        for i in 0..body.pulls.len() {
            body.push = body.push + force(body.pulls[i], body);
        }
    }
    for &id in &movers {
        let thing = world.thing_mut(id);
        let is_shot = matches!(thing.kind, Kind::Ammunition(_));
        thing.body.go(is_shot);
    }
}

/// Moves all bodies that are in motion, notes what they ran into, and lets those rest that hardly moved.
pub fn step(world: &mut World) {
    let movers = world.moving.clone();
    let before: Vec<(Vector, Quaternion)> = movers.iter().map(|&id| (world.thing(id).body.place, world.thing(id).body.turn)).collect();
    drift(world);
    let near = near_movers(world);
    for (&id, &(place, turn)) in movers.iter().zip(&before) {
        let mut body = world.thing(id).body.clone();
        if body.hollow {
            continue;
        }
        let before = Some(Before { place, rotation: Matrix::from(turn) });
        let found = Search { world, me: id, is_burst: false, before, lifts: true }.among(&mut body, &near);
        world.thing_mut(id).body.place = body.place;
        note(world, id, &found);
        come_off(world, id, &found);
    }
    rest(world, &movers, &before);
    world.is_lifting = false;
}

/// Notes a body's meetings, to be told after the step, and what the ground is like there.
pub fn note(world: &mut World, id: ThingId, found: &Found) {
    if let Some(surface) = found.surface {
        world.underfoot = surface;
    }
    for meeting in &found.meetings {
        let own = world.thing(id).body.speed;
        // A building has no speed; the ground is met with one's own.
        let way = match meeting.with {
            None => own,
            Some(other) if matches!(world.thing(other).kind, Kind::Building(_)) => Vector::ZERO - own,
            Some(other) => world.thing(other).body.speed - own,
        };
        world.impacts.push(Impact {
            thing: id,
            with: meeting.with,
            normal: meeting.touch.normal,
            place: meeting.touch.place,
            force: way.length(),
            manner: Manner::of(way),
        });
    }
}

/// Bodies that stay nearly where they were for some steps come to rest. Only one in a step: with the first the original loses
/// its way through the row.
fn rest(world: &mut World, movers: &[ThingId], before: &[(Vector, Quaternion)]) {
    const NEAR: f32 = 1600.0;
    const HARDLY_TURNED: f32 = 2e-5;
    const STEPS: u32 = 12;
    for (&id, &(place, _)) in movers.iter().zip(before) {
        let body = &mut world.thing_mut(id).body;
        body.went = (body.place - place).square();
    }
    // Not more than one comes to rest in a step: those behind it have to wait for the next.
    for (&id, &(_, turn)) in movers.iter().zip(before) {
        let body = &mut world.thing_mut(id).body;
        if !body.settles {
            continue;
        }
        let turned = if body.spin.is_some() {
            let [x, y, z, w] = [body.turn.x - turn.x, body.turn.y - turn.y, body.turn.z - turn.z, body.turn.w - turn.w];
            w * w + (z * z + (y * y + x * x))
        } else {
            0.0
        };
        if body.went > NEAR || turned > HARDLY_TURNED {
            body.slow_steps = 0;
            continue;
        }
        body.slow_steps += 1;
        if body.slow_steps > STEPS {
            body.moving = false;
            body.stop();
            world.moving.retain(|&other| other != id);
            return;
        }
    }
}

/// Forgets what a thing that goes has run into.
pub fn forget(world: &mut World, id: ThingId) {
    world.impacts.retain(|impact| impact.thing != id && impact.with != Some(id));
}
