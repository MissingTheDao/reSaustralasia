//! Everything drawn flat over the picture of a battle: clock, small map, instruments for aiming, the menu of weapons, names over
//! the pigs, messages, and the pages before, between and after the turns.
//!
//! The battle tells it every step ([`Hud::step`]) and every wish ([`Hud::hear`]). What a picture shows comes out as one list of
//! quads ([`Hud::list`]), which needs no graphics card; [`Hud::draw`] draws that list.

pub mod art;
pub mod buttons;
mod hard;
mod redrawn;
pub mod instruments;
mod key_caps;
pub mod lens;
pub mod list;
pub mod map;
pub mod marks;
pub mod messages;
pub mod moving;
pub mod pages;
pub mod prompts;
pub mod text;
pub mod weapons;

use std::collections::HashMap;

use hogs_formats::Files;
use hogs_sim::war::SIDE_NAMES;
use hogs_sim::world::{ThingId, Wish, World};
use retro_wgpu::{
    Address, AlphaTest, AttrFormat, Blend, CompareFunction, DepthState, Draw, DrawParams, Filter, Gpu, Indices, LayoutId, RenderState, Renderer, Sampler,
    Semantic, TexFormat, TextureId, Topology, VertexLayout, VertexWriter, Vertices, View,
};

use art::{Art, Picture, GROUND_SIDE};
use instruments::{Clock, Elevation, Strength};
use lens::{Eye, Lens};
use list::{Group, Layer, Layout, Mirror, Painter, Quad};
use map::Map;
use marks::{Hole, Names};
use messages::Messages;
use moving::between_angles;
use prompts::Prompts;
use text::{Letters, Texts};
use weapons::Weapons;

pub struct Hud {
    texture: TextureId,
    layout: LayoutId,
    /// Pictures drawn larger get soft edges, as the original's graphics cards did it. Without this each pixel stays a square.
    pub is_smooth: bool,
    flat: Flat,
    /// The ground of the small map as it has to be brought to the graphics card.
    new_ground: Option<Vec<u8>>,
}

/// All of the display that needs no graphics card.
pub struct Flat {
    art: Art,
    texts: Texts,
    hole: Hole,
    /// The names of the sides, in the order of the players.
    names: Vec<Letters>,
    prompts: Prompts,
    pub messages: Messages,
    clock: Clock,
    strength: Strength,
    elevation: Elevation,
    map: Map,
    weapons: Weapons,
    pig_names: Names,
    seen: Option<Seen>,
}

/// What two steps of the battle left of the camera and of the places of things.
struct Seen {
    eyes: [Eye; 2],
    places: HashMap<ThingId, [[f32; 3]; 2]>,
}

impl Seen {
    fn after(before: Option<&Seen>, world: &World) -> Seen {
        let last = before.map(|seen| seen.eyes[1]);
        let now = Eye::next(last, &world.camera);
        let places = world.order.iter().map(|&id| {
            let place = world.thing(id).body.place;
            let place = [place.x, place.y, place.z];
            let last = before.and_then(|seen| seen.places.get(&id)).map_or(place, |places| places[1]);
            (id, [last, place])
        });
        Seen { eyes: [last.unwrap_or(now), now], places: places.collect() }
    }

    fn place(&self, id: ThingId, part: f32) -> [f32; 3] {
        self.places.get(&id).map_or([0.0; 3], |[before, now]| [0, 1, 2].map(|i| before[i] + (now[i] - before[i]) * part))
    }
}

impl Flat {
    pub fn load(files: &dyn Files) -> Result<Flat, String> {
        let texts = Texts::load(files)?;
        /// What the menus call the computer in the campaign.
        const ENEMY: i32 = 165;
        let names = vec![Letters::new(), texts.of_menus(ENEMY).to_vec()];
        Ok(Flat {
            art: Art::load(files)?,
            texts,
            hole: Hole::load(files)?,
            names,
            prompts: Prompts::default(),
            messages: Messages::default(),
            clock: Clock::default(),
            strength: Strength::default(),
            elevation: Elevation::default(),
            map: Map::default(),
            weapons: Weapons::default(),
            pig_names: Names::default(),
            seen: None,
        })
    }

    /// A new battle: everything goes back to its beginning. The names of the sides stay.
    pub fn begin(&mut self) {
        let all_letters = self.messages.all_letters;
        self.messages = Messages::default();
        self.messages.all_letters = all_letters;
        (self.clock, self.strength, self.elevation) = Default::default();
        let stay_inside = self.pig_names.stay_inside;
        (self.map, self.weapons, self.pig_names, self.seen) = Default::default();
        self.pig_names.stay_inside = stay_inside;
    }

    /// What the menus call a side. Without this the first has no name and the second is the enemy.
    pub fn name_side(&mut self, side: usize, name: Letters) {
        if self.names.len() <= side {
            self.names.resize(side + 1, Letters::new());
        }
        self.names[side] = name;
    }

    pub fn hear(&mut self, wish: &Wish) {
        match *wish {
            Wish::Message { text, time, priority } => {
                let words = messages::words_of(text, &self.texts, self.messages.all_letters, &self.prompts);
                self.messages.say(words, time, priority);
            }
            Wish::Scores { priority, .. } => self.messages.show_scores(priority),
            Wish::EndMessage => self.messages.end(),
            Wish::NextMessage => self.messages.forget(),
            // The battle calls it a telescope; it is the instrument for the strength of a shot.
            Wish::Telescope(on) => self.strength.is_wanted = on,
            _ => {}
        }
    }

    /// Once after every step of the battle, also after those in which it stands still.
    pub fn step(&mut self, world: &World) {
        // The strength of a shot needs the room beside the map.
        self.map.is_small = self.strength.is_wanted || world.camera.mode == hogs_sim::camera::way::OVERVIEW;
        self.seen = Some(Seen::after(self.seen.as_ref(), world));
        self.messages.step(world, &self.art);
        self.clock.step(world);
        self.strength.step(world);
        self.elevation.step(world);
        self.map.step();
        self.weapons.step(world);
        self.pig_names.step(world);
    }

    /// What is to be drawn in a picture that lies `part` of the way from the last step to this one, in the order in which it is
    /// drawn. Places are on a screen that is at least 640 x 480, see [`Layout`].
    pub fn list(&self, world: &World, part: f32, window: (u32, u32)) -> Vec<Quad> {
        let Some(seen) = &self.seen else { return Vec::new() };
        let layout = Layout::of(window);
        let mut painter = Painter::new(&self.art, layout);
        let [before, now] = &seen.eyes;
        let lens = Lens::between(before, now, part, &layout);
        let heading = between_angles(before.heading, now.heading, part);
        let places = |id: ThingId| seen.place(id, part);
        let view = marks::View { texts: &self.texts, lens: &lens, places: &places };

        // In this order the original names them; see `Painter` for the order in which they are drawn.
        self.messages.draw(&mut painter, world, &self.names, part);
        marks::draw_crosses(&mut painter, world, &view);
        marks::draw_seconds(&mut painter, world, &view);
        self.pig_names.draw(&mut painter, world, &view, part);
        self.elevation.draw(&mut painter, part);
        self.clock.draw(&mut painter, part);
        self.hole.draw(&mut painter, world);
        self.strength.draw(&mut painter, part);
        self.map.draw(&mut painter, world, &places, &lens, heading, part);
        marks::draw_target(&mut painter, world, heading);
        marks::draw_demo(&mut painter, world, &self.texts);
        pages::draw(&mut painter, world, &self.texts, &self.names);
        self.weapons.draw_panel(&mut painter, world, &self.texts, part);
        self.messages.draw_words(&mut painter, part);
        self.weapons.draw_weapons(&mut painter, world, part);
        painter.finish()
    }
}

impl Hud {
    pub fn load(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files) -> Result<Hud, String> {
        let flat = Flat::load(files)?;
        let corners = VertexLayout::packed(&[
            (Semantic::PositionT, AttrFormat::F32x4),
            (Semantic::Color, AttrFormat::Unorm8x4),
            (Semantic::TexCoord(0), AttrFormat::F32x2),
        ]);
        let layout = renderer.create_layout(gpu, corners)?;
        let [width, height] = flat.art.size.map(|side| side as u32);
        let texture = renderer.upload_texture(gpu, width, height, TexFormat::Rgba8, &[&flat.art.pixels], None, false)?;
        Ok(Hud { texture, layout, is_smooth: true, flat, new_ground: None })
    }

    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        renderer.destroy_texture(self.texture);
    }

    /// Before the first step of every battle.
    pub fn begin(&mut self, world: &World) {
        self.flat.begin();
        self.new_ground = Some(map::ground_picture(&world.ground));
    }

    /// See [`Art::has_soft_letters`].
    pub fn set_soft_letters(&mut self, on: bool) {
        self.flat.art.has_soft_letters = on;
    }

    /// Names of pigs that are not among the game's texts, by the numbers the battle has for them, and of the sides, by
    /// [`SIDE_NAMES`] and their place in the row.
    pub fn set_names(&mut self, names: Vec<(i32, Letters)>) {
        let (sides, pigs) = names.into_iter().partition(|&(number, _)| number >= SIDE_NAMES);
        self.flat.texts.others = pigs;
        for (number, name) in sides {
            self.flat.name_side((number - SIDE_NAMES) as usize, name);
        }
    }

    /// Buttons for the keys that the texts name, from the next message on.
    pub fn set_prompts(&mut self, prompts: Prompts) {
        self.flat.prompts = prompts;
    }

    /// Shows all letters in the box with messages; the original loses some.
    pub fn set_all_letters(&mut self, on: bool) {
        self.flat.messages.all_letters = on;
    }

    /// Keeps the names of pigs on the screen as a whole.
    pub fn set_names_inside(&mut self, on: bool) {
        self.flat.pig_names.stay_inside = on;
    }

    /// Every wish of the battle, in their order, before [`Hud::step`].
    pub fn hear(&mut self, wish: &Wish, _: &World) {
        self.flat.hear(wish);
    }

    pub fn step(&mut self, world: &World) {
        self.flat.step(world);
    }

    /// Draws over whatever is there, with a depth of its own. For a picture as sharp as the window the caller begins the overlay
    /// of the renderer first.
    pub fn draw(&mut self, gpu: &Gpu, renderer: &mut Renderer, world: &World, part: f32, size: (u32, u32)) -> Result<(), String> {
        if let Some(ground) = self.new_ground.take() {
            if let Some([left, top, ..]) = self.flat.art.place(Picture::Ground) {
                let side = GROUND_SIDE as u32;
                renderer.write_texture_region(gpu, self.texture, 0, left as u32, top as u32, side, side, &ground, None)?;
            }
        }
        let quads = self.flat.list(world, part, size);
        self.draw_quads(gpu, renderer, &quads, size);
        Ok(())
    }

    /// The page from which a battle is begun: lines one below the other, one of which is chosen.
    pub fn draw_choice(&self, gpu: &Gpu, renderer: &mut Renderer, lines: &[Letters], chosen: usize, size: (u32, u32)) {
        let mut painter = Painter::new(&self.flat.art, Layout::of(size));
        pages::draw_choice(&mut painter, lines, chosen);
        self.draw_quads(gpu, renderer, &painter.finish(), size);
    }

    /// A question over a page: the first of the words, and below it the answers.
    pub fn draw_asked(&self, gpu: &Gpu, renderer: &mut Renderer, words: &[Letters], chosen: usize, size: (u32, u32)) {
        let mut painter = Painter::new(&self.flat.art, Layout::of(size));
        pages::draw_asked(&mut painter, words, chosen);
        self.draw_quads(gpu, renderer, &painter.finish(), size);
    }

    /// Black over everything, of 255.
    pub fn draw_dark(&self, gpu: &Gpu, renderer: &mut Renderer, dark: u8, size: (u32, u32)) {
        let layout = Layout::of(size);
        let mut painter = Painter::new(&self.flat.art, layout);
        let [width, height] = [size.0 as f32 / layout.scale, size.1 as f32 / layout.scale];
        painter.picture(Group::Copies, Picture::Plain, [0.0, 0.0, width, height], [0, 0, 0, dark], Layer::Front, Mirror::NONE);
        self.draw_quads(gpu, renderer, &painter.finish(), size);
    }

    /// "Press a key", at the foot of the page before a battle.
    pub fn draw_press_key(&self, gpu: &Gpu, renderer: &mut Renderer, size: (u32, u32)) {
        let mut painter = Painter::new(&self.flat.art, Layout::of(size));
        pages::draw_press_key(&mut painter, &self.flat.texts);
        self.draw_quads(gpu, renderer, &painter.finish(), size);
    }

    /// See [`pages::draw_notice`].
    pub fn draw_notice(&self, gpu: &Gpu, renderer: &mut Renderer, lines: &[text::Letters], size: (u32, u32)) {
        let mut painter = Painter::new(&self.flat.art, Layout::of(size));
        pages::draw_notice(&mut painter, &self.flat.texts, lines);
        self.draw_quads(gpu, renderer, &painter.finish(), size);
    }

    /// The game's texts, for whoever has something to say on that page.
    pub fn texts(&self) -> &Texts {
        &self.flat.texts
    }

    fn draw_quads(&self, gpu: &Gpu, renderer: &mut Renderer, quads: &[Quad], size: (u32, u32)) {
        if quads.is_empty() {
            return;
        }
        let corners = corners_of(quads, Layout::of(size).scale, self.flat.art.size);
        renderer.clear(None, Some(1.0), None);
        renderer.set_view(&View::screen(size.0 as f32, size.1 as f32));
        renderer.draw(gpu, &Draw {
            layout: self.layout,
            topology: Topology::TriangleList,
            vertices: Vertices::Slice(&corners.bytes),
            indices: Indices::None,
            range: None,
            base_vertex: 0,
            state: &self.state(),
            params: &DrawParams::default(),
            bones: None,
        });
    }

    fn state(&self) -> RenderState {
        /// What is fainter than this is not drawn at all and hides nothing.
        const FAINTEST: f32 = 8.0 / 255.0;
        let filter = if self.is_smooth { Filter::Linear } else { Filter::Nearest };
        let sampler = Sampler { min: filter, mag: filter, mip: None, address_u: Address::Clamp, address_v: Address::Clamp, anisotropy: 1 };
        RenderState {
            blend: Some(Blend::ALPHA),
            depth: DepthState::LESS_EQUAL,
            alpha_test: AlphaTest { compare: CompareFunction::GreaterEqual, reference: FAINTEST },
            ..RenderState::default()
        }
        .with_texture(self.texture, sampler)
    }
}

/// The triangles for the graphics card: place in the window and depth, colour, place on the sheet from 0 to 1.
pub(crate) fn corners_of(quads: &[Quad], scale: f32, sheet: [usize; 2]) -> VertexWriter {
    let mut out = VertexWriter::new();
    for quad in quads {
        for i in [0, 1, 2, 0, 2, 3] {
            let corner = quad.corners[i];
            out.f32s(&[corner.at[0] * scale, corner.at[1] * scale, quad.layer.depth(), 1.0]);
            out.u8x4(corner.colour);
            out.f32s(&[corner.from[0] / sheet[0] as f32, corner.from[1] / sheet[1] as f32]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::list::Corner;
    use super::*;

    #[test]
    fn a_quad_becomes_two_triangles() {
        let corner = |x: f32, y: f32| Corner { at: [x, y], from: [x, y], colour: [1, 2, 3, 4] };
        let quad = Quad { corners: [corner(0.0, 0.0), corner(8.0, 0.0), corner(8.0, 4.0), corner(0.0, 4.0)], layer: Layer::Between };
        let bytes = corners_of(&[quad], 2.0, [16, 8]).bytes;
        const CORNER: usize = 28;
        assert_eq!(bytes.len(), 6 * CORNER);
        let number = |corner: usize, i: usize| f32::from_le_bytes(bytes[corner * CORNER + i..][..4].try_into().unwrap());
        // The third corner: lower right.
        assert_eq!([0, 4, 8, 12, 20, 24].map(|i| number(2, i)), [16.0, 8.0, 0.25, 1.0, 0.5, 0.5]);
        assert_eq!(bytes[2 * CORNER + 16..][..4], [1, 2, 3, 4]);
    }
}
