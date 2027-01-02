//! The battle as it is seen: sky, sea and ground, all things on it, the pigs, and what effects are made of.
//!
//! The battle goes in steps of a twenty-fifth of a second. A picture shows a moment between two of them, so whatever moves is drawn on
//! its way from the one to the other. Nothing here changes the battle. What the picture itself remembers, such as marks on the ground,
//! falling snow and the narrowing of the telescope, goes on once for each step.

pub mod effects;
pub mod eye;
mod exchange;
pub mod fine;
pub mod finer_pigs;
pub mod flat;
pub mod ground;
pub mod lamps;
pub mod land;
mod marks;
pub mod models;
pub mod pigs;
pub mod sky;
pub mod snapshot;
pub mod near;
pub mod textures;
pub mod things;
mod weather;

use hogs_formats::Files;
use hogs_sim::chance::mission_of_colours;
use hogs_sim::thing::Kind;
use hogs_sim::world::{ThingId, Wish, World};
use retro_wgpu::{
    AttrFormat, DepthBias, DepthState, Draw, DrawParams, Fog, Gpu, Indices, LayoutId, RenderState, Renderer, Sampler, Semantic, Topology, VertexLayout,
    VertexWriter, Vertices,
};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use effects::Effects;
use eye::{mix, narrowness, towards, Eye, USUAL};
use land::{fog, solid, Land};
use marks::Marks;
use models::Painter;
use pigs::Pigs;
use sky::Sky;
pub use snapshot::Snapshot;
use lamps::Lamps;
use textures::{Points, Sheet, Wash};
use things::Things;
use weather::Weather;

/// What the picture remembers from step to step, as it was before the last one and as it is now.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pair<T> {
    before: T,
    now: T,
}

impl<T: Copy> Pair<T> {
    fn still(value: T) -> Pair<T> {
        Pair { before: value, now: value }
    }

    fn go_to(&mut self, value: T) {
        (self.before, self.now) = (self.now, value);
    }
}

impl Pair<i32> {
    fn between(&self, part: f32) -> f32 {
        mix(self.before as f32, self.now as f32, part)
    }
}

pub struct Scene {
    solid: LayoutId,
    flat: LayoutId,
    painter: Painter,
    land: Land,
    sky: Sky,
    ground: ground::Land,
    things: Things,
    pigs: Pigs,
    effects: Effects,
    /// Pictures of effects, marks and weather.
    sheet: Sheet,
    marks: Marks,
    /// Tiles that are to look different.
    tiles: Vec<([u8; 2], Option<u16>)>,
    weather: Option<Weather>,
    narrow: Pair<i32>,
    /// How bright the sky is. It goes out when the map is seen from above.
    lit: Pair<i32>,
    /// How far the sea has drifted.
    drift: Pair<i32>,
    /// How solid things are that are not wholly so.
    veils: BTreeMap<ThingId, Pair<i32>>,
    /// How far away the pig is that one watches, and at what height.
    watched: Option<[i32; 2]>,
    /// Far things fade into the colour of the sky.
    pub has_haze: bool,
    /// The ground right before the eye is drawn as the shipped game does it.
    pub is_near_ground_flat: bool,
    /// For tests: this colour in place of the sky, which shows through every hole.
    pub backdrop: Option<[u8; 3]>,
}

const BRIGHT: i32 = 255;
const SOLID: i32 = 255;

/// What the mission does to the colours. With lamps nothing is made lighter beforehand, and pigs keep their colours.
fn wash_of(world: &World, has_lamps: bool) -> Wash {
    let wash = Wash::of_mission(mission_of_colours(world.battle.mission, world.battle.landscape));
    if has_lamps { wash.under_lamps() } else { wash }
}

fn wash_of_pigs(world: &World, has_lamps: bool) -> Wash {
    if has_lamps { Wash::default().under_lamps() } else { wash_of(world, has_lamps) }
}

/// The nations whose pigs are in a battle.
pub fn nations_of(world: &World) -> Vec<usize> {
    let nation = |&id: &ThingId| match &world.thing(id).kind {
        Kind::Pig(pig) => usize::try_from(pig.side).ok(),
        _ => None,
    };
    let mut nations: Vec<usize> = world.pigs.iter().filter_map(nation).collect();
    nations.sort_unstable();
    nations.dedup();
    nations
}

/// Begins with the finer ground of a battle and makes its finer pigs, before it or beside it. [`Scene::load`] takes what is done by then, and [`Scene::draw`] the
/// rest as it comes. It ends soon after `stops` is set.
pub fn prepare(files: &dyn Files, map: &str, world: &World, has_lamps: bool, (fineness, detail): (Option<fine::Fineness>, Option<finer_pigs::PigDetail>), stops: &Arc<AtomicBool>) {
    if let Some(fineness) = fineness {
        ground::prepare(files, map, &world.ground, &wash_of(world, has_lamps), fineness, stops);
    }
    if let Some(detail) = detail {
        finer_pigs::prepare(files, &nations_of(world), detail, &wash_of_pigs(world, has_lamps), stops);
    }
}

impl Scene {
    /// Everything for a battle: `map` is the name of the map's files. `has_lamps`: the light is that of the PlayStation. `fineness`, `detail`: the ground and the pigs have finer
    /// pictures, see [`fine`].
    pub fn load(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, map: &str, world: &World, has_lamps: bool, (fineness, detail): (Option<fine::Fineness>, Option<finer_pigs::PigDetail>)) -> Result<Scene, String> {
        let corner = [(Semantic::Position, AttrFormat::F32x3), (Semantic::Color, AttrFormat::Unorm8x4), (Semantic::TexCoord(0), AttrFormat::F32x2)];
        let corner = VertexLayout::packed(&corner);
        let (solid, flat) = (renderer.create_layout(gpu, corner)?, renderer.create_layout(gpu, flat::layout())?);
        let colours = mission_of_colours(world.battle.mission, world.battle.landscape);
        let lamps = has_lamps.then(|| Lamps::of_mission(colours));
        let wash = wash_of(world, has_lamps);
        let land = Land::of(world.battle.landscape);

        // The pictures of effects keep their colours in all lands.
        let plain = |name: &str| textures::read_textures(files, name).map(|textures| textures.iter().map(Points::of_thing).collect::<Vec<_>>());
        let mut pictures = plain("language/tims/expltims.mad")?;
        let white = pictures.len();
        pictures.push(Points::white());
        let first_flake = pictures.len();
        if let Some(falls) = land.falls {
            pictures.extend(plain(match falls {
                land::Falls::Snow => "language/tims/snow.mtd",
                land::Falls::Rain => "language/tims/rain.mtd",
            })?);
        }
        let sheet = Sheet::new(gpu, renderer, &pictures)?;

        let nations = nations_of(world);

        let scene = Scene {
            solid,
            flat,
            painter: Painter::new(gpu, renderer)?.under(lamps),
            sky: Sky::load(gpu, renderer, files, &land)?,
            ground: ground::Land::load(gpu, renderer, solid, files, map, world, (&wash, lamps.as_ref(), fineness))?,
            things: Things::load(gpu, renderer, files, map, &wash, has_lamps)?,
            pigs: Pigs::load_now(gpu, renderer, files, &wash_of_pigs(world, has_lamps), &nations, has_lamps, detail)?,
            effects: Effects { flat, solid, white },
            weather: land.falls.map(|falls| Weather::new(falls, first_flake)),
            land,
            sheet,
            marks: Marks::default(),
            tiles: Vec::new(),
            narrow: Pair::still(USUAL),
            lit: Pair::still(BRIGHT),
            drift: Pair::still(0),
            veils: BTreeMap::new(),
            watched: None,
            has_haze: true,
            is_near_ground_flat: true,
            backdrop: None,
        };
        // What is still painted from now on leaves the battle its part of the processor.
        fine::set_battle(true);
        Ok(scene)
    }

    /// For pictures that have to show everything as it is to be: waits until it is made.
    pub fn finish(&mut self, gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, world: &World, has_lamps: bool) -> Result<(), String> {
        self.ground.finish(gpu, renderer)?;
        self.pigs.finish(gpu, renderer, files, &wash_of_pigs(world, has_lamps), &nations_of(world))
    }

    /// What is there and what is still to come, for the log.
    pub fn progress(&self) -> String {
        let ground = self.ground.painted().map_or_else(|| "the ground is whole".into(), |[begun, all]| format!("{begun} of {all} pieces of the ground are painted"));
        let pigs = self.pigs.now().map_or_else(|| "the pigs are as they are to be".into(), |now| format!("the pigs are {now:?} for now"));
        format!("{ground}, {pigs}")
    }

    /// Nothing better comes any more.
    pub fn is_finished(&self) -> bool {
        self.ground.is_painted() && self.pigs.are_dressed()
    }

    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        fine::set_battle(false);
        self.sheet.close(renderer);
        self.sky.close(renderer);
        self.ground.close(renderer);
        self.things.close(renderer);
        self.pigs.close(renderer);
    }

    /// Pictures are not smoothed when they are seen from near by.
    pub fn show_points(&mut self) {
        let sheets = [&mut self.sheet, self.ground.sheet_mut(), self.things.sheet_mut()].into_iter().chain(self.pigs.sheets_mut());
        sheets.for_each(|sheet| sheet.sampler = Sampler::POINT_CLAMP);
        self.sky.sampler = Sampler::POINT_CLAMP;
    }

    /// Listens to what the battle wants, before [`Scene::step`] is called for the same step. Only what lies on the ground is for the
    /// picture.
    pub fn hear(&mut self, wish: &Wish) {
        match wish {
            Wish::ShowTile { tile, picture } => self.tiles.push((*tile, *picture)),
            _ => self.marks.hear(wish),
        }
    }

    /// Draws the moment that is `part` of the way from one step to the next, `now` being the last one [`Scene::step`] was told. It
    /// fills the whole of the current target.
    pub fn draw(&mut self, gpu: &Gpu, renderer: &mut Renderer, before: &Snapshot, now: &Snapshot, part: f32, size: (u32, u32)) {
        for (tile, picture) in std::mem::take(&mut self.tiles) {
            self.ground.show_tile(gpu, renderer, tile, picture);
        }
        let part = part.clamp(0.0, 1.0);
        let eye = now.look.between(&before.look, self.narrow.between(part), part);
        self.ground.go_on(gpu, renderer, eye.place, eye.heading);
        self.pigs.go_on(gpu, renderer);
        let lit = self.lit.between(part);
        let clock = mix(before.clock.min(now.clock) as f32, now.clock as f32, part);
        /// Farther than anything is.
        const NEVER: [f32; 2] = [1e8, 2e8];
        let haze = if self.has_haze { self.land.haze_at(lit) } else { NEVER };
        let fog = fog(haze, self.land.colour);
        (self.painter.haze, self.painter.haze_colour) = (haze, self.land.colour);

        // Behind the sky there is the colour of the haze.
        let light = f64::from(lit / BRIGHT as f32);
        let [red, green, blue] = self.land.colour.map(|v| f64::from(v) / 255.0 * light);
        renderer.clear(Some([red, green, blue, 1.0]), Some(1.0), Some(0));
        renderer.set_view(&eye.view_of_sky(size));
        if let Some(colour) = self.backdrop {
            let [red, green, blue] = colour.map(|v| f64::from(v) / 255.0);
            renderer.clear(Some([red, green, blue, 1.0]), None, None);
        } else {
            self.sky.draw(gpu, renderer, eye.place[1], lit);
        }

        renderer.set_view(&eye.view(size));
        let drift = mix(self.drift.before as f32, self.drift.now as f32, part);
        let flattened = self.is_near_ground_flat.then(|| ground::Flattened { eye, size, is_sight: now.look.is_sight(), is_lit: self.lit == Pair::still(BRIGHT), layout: self.flat });
        self.ground.draw(gpu, renderer, fog, clock, drift, flattened);
        self.draw_marks(gpu, renderer, before, now, part, clock, fog);
        self.draw_things(gpu, renderer, before, now, part, &eye);
        self.effects.draw(gpu, renderer, &self.sheet, before, now, part, &eye, size, fog);
        if let Some(weather) = &self.weather {
            weather.draw(gpu, renderer, self.flat, &self.sheet, &eye, size, part);
        }
    }

    /// To be called once after each step of the battle, also while the game is paused: then the camera can still move and snow still
    /// falls. `now` is the battle as it stands then.
    pub fn step(&mut self, now: &Snapshot) {
        let look = &now.look;
        // Whoever puts the weapon down sees as usual at once.
        if look.is_sight() {
            self.narrow.go_to(towards(self.narrow.now, narrowness(look.zoom)));
        } else {
            self.narrow = Pair::still(USUAL);
        }
        const FADES_BY: i32 = 16;
        let lit = if look.is_above() { self.lit.now - FADES_BY } else { self.lit.now + FADES_BY };
        self.lit.go_to(lit.clamp(0, BRIGHT));
        // The same water comes again after one square of the sheet.
        self.drift.go_to(self.drift.now + ground::DRIFT as i32);
        if self.drift.now > ground::DRIFT_ROUND as i32 {
            self.drift = Pair { before: self.drift.before - ground::DRIFT_ROUND as i32, now: self.drift.now - ground::DRIFT_ROUND as i32 };
        }
        let wheels = |vehicle: ThingId| {
            let vehicle = now.thing(vehicle)?;
            Some(marks::wheels(&vehicle.frame, self.things.width(vehicle.number)?))
        };
        self.marks.step(&self.ground.shape, &self.sheet, now.clock, now.is_on_ground, wheels);
        if let Some(weather) = &mut self.weather {
            weather.step(look.rise, look.heading);
        }
        self.step_veils(now);
    }

    /// Scenery between the camera and the pig one watches becomes a veil, the more so the nearer it is to the middle of the picture.
    fn step_veils(&mut self, now: &Snapshot) {
        let look = &now.look;
        let eye = Eye { place: look.place, rise: look.rise as f32, heading: look.heading as f32, narrow: USUAL as f32 };
        if let Some(pig) = look.watched.and_then(|id| now.pig(id)).filter(|pig| pig.is_drawn) {
            /// Its frame stands so much above its feet.
            const ABOVE: f32 = 65.0;
            let [x, y, z] = pig.feet;
            let place = [x, y + ABOVE, z];
            self.watched = Some([snapshot::cut(eye.seen(place))[2], snapshot::cut(place)[1]]);
        }
        for thing in &now.things {
            let mut wanted = thing.solid;
            if things::is_veil(thing.number) {
                let [right, _, ahead] = snapshot::cut(eye.seen(thing.frame.place));
                if self.watched.is_some_and(|[far, high]| 0 < ahead && ahead < far && (high as f32) < thing.frame.place[1]) {
                    wanted = veil(right, ahead);
                }
            }
            let is = self.veils.get(&thing.id).map_or(SOLID, |veil| veil.now);
            let next = (f64::from(wanted - is) * 0.166_667 + f64::from(is)) as i32;
            if next == SOLID && is == SOLID {
                self.veils.remove(&thing.id);
            } else {
                self.veils.entry(thing.id).or_insert(Pair::still(SOLID)).go_to(next);
            }
        }
        self.veils.retain(|&id, _| now.thing(id).is_some());
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_marks(&self, gpu: &Gpu, renderer: &mut Renderer, before: &Snapshot, now: &Snapshot, part: f32, clock: f32, fog: Fog) {
        let mut corners = VertexWriter::new();
        self.marks.write(&mut corners, clock);
        let shape = &self.ground.shape;
        let mut shadow = |now: Option<marks::Shadow>, before: Option<marks::Shadow>| {
            let Some(now) = now else { return };
            let place = before.map_or(now.place, |before| eye::mix_places(before.place, now.place, part));
            marks::Shadow { place, ..now }.write(&mut corners, shape, &self.sheet);
        };
        for thing in &now.things {
            shadow(thing.shadow, before.way_of_thing(thing).and_then(|thing| thing.shadow));
        }
        for pig in now.pigs.iter().filter(|pig| pig.is_drawn) {
            shadow(pig.shadow, before.way_of_pig(pig).and_then(|pig| pig.shadow));
        }
        if corners.bytes.is_empty() {
            return;
        }
        // They lie close to the ground. The card is told to take them for a little nearer, and that they hide nothing.
        let state = RenderState {
            depth: DepthState { write: false, ..DepthState::LESS_EQUAL },
            depth_bias: DepthBias { constant: -4, slope: -1.0, clamp: 0.0 },
            ..solid(&self.sheet, fog)
        };
        renderer.draw(gpu, &Draw {
            layout: self.solid,
            topology: Topology::TriangleList,
            vertices: Vertices::Slice(&corners.bytes),
            indices: Indices::None,
            range: None,
            base_vertex: 0,
            state: &state,
            params: &DrawParams::default(),
            bones: None,
        });
    }

    /// Things and pigs from far to near, because many have edges and panes one can see through. The original takes pigs for so much
    /// farther away than they are that they come before what stands beside them.
    fn draw_things(&self, gpu: &Gpu, renderer: &mut Renderer, before: &Snapshot, now: &Snapshot, part: f32, eye: &Eye) {
        /// Things whose middle is nearer or farther than that are not drawn. From above nothing is left out.
        const SEEN: std::ops::Range<f32> = 15.0..30_000.0;
        enum What<'a> {
            Thing(&'a snapshot::Shown, hogs_sim::bones::Frame),
            Pig(&'a snapshot::Figure),
        }
        let mut row: Vec<(f32, f32, What)> = Vec::new();
        for thing in &now.things {
            // What flaps changes its model with each step; where it is goes on.
            let frame = before.way_of_thing(thing).map_or(thing.frame, |before| pigs::mix_frames(&before.frame, &thing.frame, part));
            let [_, _, ahead] = eye.seen(frame.place);
            if SEEN.contains(&ahead) || now.look.is_above() {
                row.push((how_far(ahead, false), ahead, What::Thing(thing, frame)));
            }
        }
        for pig in now.pigs.iter().filter(|pig| pig.is_drawn) {
            let feet = before.way_of_pig(pig).map_or(pig.feet, |before| eye::mix_places(before.feet, pig.feet, part));
            let [_, _, ahead] = eye.seen(feet);
            if ahead > 0.0 {
                row.push((how_far(ahead, true), ahead, What::Pig(pig)));
            }
        }
        row.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, ahead, what) in row {
            match what {
                What::Thing(thing, frame) => {
                    let solid = self.veils.get(&thing.id).map_or(SOLID as f32, |veil| veil.between(part));
                    self.things.draw(gpu, renderer, &self.painter, thing.number, &frame, solid);
                }
                What::Pig(pig) => {
                    // A pig that was not there before stands where it is.
                    let bones = match before.way_of_pig(pig).filter(|before| before.is_drawn) {
                        Some(before) => pigs::between(&before.bones, &pig.bones, part),
                        None => pig.bones,
                    };
                    self.pigs.draw(gpu, renderer, &self.painter, pig, &bones, ahead);
                }
            }
        }
    }
}

/// How solid something is that stands in the way: the less, the nearer to the middle of the picture.
fn veil(right: i32, ahead: i32) -> i32 {
    const THINNEST: i32 = 0x32;
    ((f64::from(right.abs()) / f64::from(ahead.abs()) * 255.0) as i32).clamp(THINNEST, SOLID)
}

/// By this things and pigs are sorted, the farthest first. Pigs count as farther away than they are.
pub fn how_far(ahead: f32, is_pig: bool) -> f32 {
    const PIGS_BEHIND: f32 = 4096.0;
    ahead.abs() + if is_pig { PIGS_BEHIND } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_in_the_way_becomes_a_veil() {
        assert_eq!([veil(0, 500), veil(-250, 500), veil(900, 500)], [50, 127, 255]);
    }

    #[test]
    fn pairs_remember_the_step_before() {
        let mut pair = Pair::still(4);
        pair.go_to(8);
        assert_eq!((pair.between(0.0), pair.between(0.5), pair.between(1.0)), (4.0, 6.0, 8.0));
    }
}
