//! What the picture has to know of one step of the battle. Between two steps the picture mixes the one before and the one after.

use hogs_formats::model::BONES;
use hogs_sim::body::Shape;
use hogs_sim::bones::Frame;
use hogs_sim::camera::way;
use hogs_sim::clouds::{self, Circle, Piece, Point, GONE};
use hogs_sim::math::{short, whole};
use hogs_sim::motion::movement;
use hogs_sim::pig::Pig;
use hogs_sim::thing::{Kind, Thing};
use hogs_sim::world::{ThingId, World};

use super::eye::{mix_angles, mix_places, Eye};
use super::marks::Shadow;

/// The camera of a step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub place: [f32; 3],
    pub rise: i32,
    pub heading: i32,
    /// How it moves, by the numbers of [`way`].
    pub mode: i32,
    pub zoom: i32,
    pub at_once: bool,
    /// The pig it looks at, if it is one.
    pub watched: Option<ThingId>,
}

impl Look {
    /// The whole map is seen from high above: the pigs are only signs, and the sky goes out.
    pub fn is_above(&self) -> bool {
        self.mode == way::ABOVE
    }

    /// Through the sight of a weapon. Only then the telescope can be used.
    pub fn is_sight(&self) -> bool {
        matches!(self.mode, way::SIGHT | way::GUN_SIGHT)
    }

    /// The eye on the way from the step before to this one. Where the camera jumps, it is there at once.
    pub fn between(&self, before: &Look, narrow: f32, part: f32) -> Eye {
        let jumps = has_jumped(before.place, self.place) || self.mode != before.mode && (self.at_once || self.is_sight() || before.is_sight());
        let part = if jumps { 1.0 } else { part };
        Eye {
            place: mix_places(before.place, self.place, part),
            rise: mix_angles(before.rise as f32, self.rise as f32, part),
            heading: mix_angles(before.heading as f32, self.heading as f32, part),
            narrow,
        }
    }
}

/// A thing with a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub id: ThingId,
    /// Its number among all things: it says which model.
    pub number: i32,
    pub frame: Frame,
    pub shadow: Option<Shadow>,
    /// How solid it is to be, up to 255, where the battle says so.
    pub solid: i32,
}

/// A pig.
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    pub id: ThingId,
    /// Where its feet are.
    pub feet: [f32; 3],
    pub bones: [Frame; BONES],
    pub nation: usize,
    /// Number of its build among those of a nation.
    pub build: usize,
    /// The models of what it holds and has on its back.
    pub weapon: Option<usize>,
    pub pack: Option<usize>,
    /// Pictures of eyes and mouth, from 0.
    pub face: [usize; 2],
    pub solid: i32,
    pub shadow: Option<Shadow>,
    pub is_drawn: bool,
}

/// An effect with all it is made of.
#[derive(Debug, Clone, PartialEq)]
pub struct Glow {
    pub id: ThingId,
    /// Each in its own place, also those that are gone.
    pub pieces: Vec<Piece>,
    pub points: Vec<Point>,
    pub points_age: u16,
    pub point_size: u8,
    pub place: [i16; 3],
    pub circle: Circle,
    /// The number it shows, where one of its pieces stands for one.
    pub shows: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// In hundredths of a second.
    pub clock: i32,
    pub look: Look,
    /// The pig at play stands on the ground itself.
    pub is_on_ground: bool,
    /// All three in the order of their names.
    pub things: Vec<Shown>,
    pub pigs: Vec<Figure>,
    pub glows: Vec<Glow>,
}

impl Snapshot {
    pub fn of(world: &World) -> Snapshot {
        let camera = &world.camera;
        let watched = if camera.follows_pig { camera.pig } else { camera.target };
        let is_pig = |&id: &ThingId| world.exists(id) && matches!(world.thing(id).kind, Kind::Pig(_));
        let look = Look {
            place: camera.place.map(f32::from),
            rise: camera.rise,
            heading: camera.heading,
            mode: camera.mode,
            zoom: camera.zoom,
            at_once: camera.at_once,
            watched: watched.filter(is_pig),
        };
        let at_play = world.battle.player.pig.filter(is_pig);
        let is_on_ground = at_play.is_some_and(|id| matches!(&world.thing(id).kind, Kind::Pig(pig) if pig.on_ground));
        let (mut things, mut pigs, mut glows) = (Vec::new(), Vec::new(), Vec::new());
        for &id in &world.order {
            let thing = world.thing(id);
            match &thing.kind {
                Kind::Pig(pig) => pigs.extend(figure(world, id, thing, pig, &look)),
                Kind::Effect(_) => glows.extend(glow(world, id)),
                Kind::Marker(_) => {}
                _ => things.extend(shown(id, thing)),
            }
        }
        things.sort_by_key(|thing| thing.id);
        pigs.sort_by_key(|pig| pig.id);
        glows.sort_by_key(|glow| glow.id);
        Snapshot { clock: world.battle.clock, look, is_on_ground, things, pigs, glows }
    }

    /// Where a thing and a pig were in this step, for the picture on their way to where they are now.
    pub fn way_of_thing(&self, now: &Shown) -> Option<&Shown> {
        self.thing(now.id).filter(|before| !has_jumped(before.frame.place, now.frame.place))
    }

    pub fn way_of_pig(&self, now: &Figure) -> Option<&Figure> {
        self.pig(now.id).filter(|before| !has_jumped(before.feet, now.feet))
    }

    pub fn thing(&self, id: ThingId) -> Option<&Shown> {
        self.things.binary_search_by_key(&id, |thing| thing.id).ok().map(|i| &self.things[i])
    }

    pub fn pig(&self, id: ThingId) -> Option<&Figure> {
        self.pigs.binary_search_by_key(&id, |pig| pig.id).ok().map(|i| &self.pigs[i])
    }

    pub fn glow(&self, id: ThingId) -> Option<&Glow> {
        self.glows.binary_search_by_key(&id, |glow| glow.id).ok().map(|i| &self.glows[i])
    }
}

fn shown(id: ThingId, thing: &Thing) -> Option<Shown> {
    if !thing.active || thing.number < 0 {
        return None;
    }
    let body = &thing.body;
    let radius = whole(body.shape.radius()) as i32 & 0xffff;
    let place = [body.place.x, body.place.y, body.place.z];
    let [a, b, c] = body.rotation.0;
    let turn = [0, 1, 2].map(|i| [a[i], b[i], c[i]]);
    let (size, solid) = match &thing.kind {
        Kind::Pickup(_) => (Some(radius / 3), 255),
        // What sinks in water fades, and throws no shadow any more.
        Kind::Ammunition(shot) if shot.sinks => (None, (i32::from(shot.sinks_for) * 5).max(0)),
        Kind::Ammunition(_) => (Some(radius * 2), 255),
        _ => (None, 255),
    };
    let shadow = size.map(|size| Shadow { place, size });
    Some(Shown { id, number: thing.number, frame: Frame { turn, place }, shadow, solid })
}

/// What the files have of builds, by rank.
pub(crate) const BUILDS: [usize; 17] = [1, 2, 2, 2, 6, 5, 5, 5, 7, 7, 8, 4, 4, 4, 3, 3, 0];

fn figure(world: &World, id: ThingId, thing: &Thing, pig: &Pig, look: &Look) -> Option<Figure> {
    /// Pictures of eyes, and of mouths.
    const FACES: i32 = 7;
    if pig.state == Pig::GONE || !thing.active && pig.inside.is_none() {
        return None;
    }
    let is_at_play = world.battle.player.pig == Some(id);
    let half = if let Shape::Box { half, .. } = thing.body.shape { whole(half.y) as f32 } else { 0.0 };
    let place = thing.body.place;
    let feet = [place.x, place.y - half, place.z];
    // It swims or drowns: neither a shadow nor, after half of the movement, much of itself is left.
    let legs = pig.stance.legs.movement;
    let is_wet = matches!(legs, Some(movement::SWIM | movement::SWIM_ALONE | movement::DROWN));
    const FADES_FROM: i32 = 0x800;
    let solid = if legs == Some(movement::DROWN) && pig.legs.time > FADES_FROM { (255 - (pig.legs.time - FADES_FROM) / 8).max(0) } else { 255 };
    let size = whole(thing.body.shape.radius()) as i32 & 0xffff;
    let model = |number: i32| usize::try_from(number - 1).ok();
    Some(Figure {
        id,
        feet,
        bones: pig.stance.bones,
        nation: usize::try_from(pig.side).unwrap_or(0),
        build: usize::try_from(pig.rank).ok().and_then(|rank| BUILDS.get(rank)).copied().unwrap_or(1),
        weapon: model(pig.holds),
        pack: model(pig.chute),
        face: [pig.face.eyes, pig.face.mouth].map(|number| (number - 1).clamp(0, FACES - 1) as usize),
        solid,
        shadow: (!is_wet).then_some(Shadow { place: feet, size }),
        is_drawn: thing.active && !look.is_above() && !(look.mode == way::SIGHT && is_at_play),
    })
}

fn glow(world: &World, id: ThingId) -> Option<Glow> {
    let cloud = world.clouds.of.get(&id)?;
    if !world.thing(id).active || cloud.pieces.is_none() || cloud.count == 0 || cloud.state == clouds::State::Over {
        return None;
    }
    let count = if cloud.points_age < GONE { i32::from(cloud.point_count) } else { 0 };
    Some(Glow {
        id,
        pieces: (0..cloud.most).map_while(|i| clouds::piece(world, id, i)).collect(),
        points: (0..count).map_while(|i| clouds::point(world, id, i)).collect(),
        points_age: cloud.points_age,
        point_size: cloud.point_size,
        place: cloud.place,
        circle: cloud.circle,
        shows: cloud.shows,
    })
}

/// Whether something was put elsewhere and did not go there: nothing flies so far in one step. The number is ours.
pub fn has_jumped(before: [f32; 3], now: [f32; 3]) -> bool {
    const JUMP: f32 = 2048.0;
    (0..3).any(|i| (now[i] - before[i]).abs() > JUMP)
}

/// A place as the original counts it, for what depends on whole numbers.
pub fn cut(place: [f32; 3]) -> [i32; 3] {
    place.map(|v| i32::from(short(v)))
}
