//! The pages between two battles of the campaign: the result, the newspaper, the map of the war and the page of the squad. Each
//! gives what is to be drawn as lists of quads, for a moment counted in milliseconds from when it opened. They need no graphics card;
//! [`Canvas`] brings the lists to it.
//!
//! All places are those of the original's screen of 640 x 480, which stands in the middle of a larger window.

pub mod entrance;
pub mod flight;
pub mod help;
pub mod medals;
pub mod menu;
pub mod menu_text;
pub mod motion;
pub mod paper;
pub mod result;
pub mod score;
pub mod runner;
pub mod squad;
pub mod stand;
pub mod war_map;

use retro_wgpu::{
    Address, AlphaTest, AttrFormat, Blend, BlendEq, BlendFactor, BlendOperation, CompareFunction, DepthState, Draw, DrawParams, Filter, Gpu, Indices, LayoutId, RenderState, Renderer, Sampler,
    Semantic, TexFormat, TextureId, Topology, VertexLayout, Vertices, View,
};

use crate::hud::art::{Art, Picture, Source};
use crate::hud::buttons::Button;
use crate::hud::list::{Colour, Group, Layer, Layout, Mirror, Painter, Quad, Rect, Side, SCREEN, WHITE};
use crate::hud::corners_of;
use help::{Sign, Signs};

/// What a page shows. The lists are drawn one after the other.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drawing {
    /// Beside a page that does not fill the window itself. Without it there is black.
    pub sides: Vec<Quad>,
    /// Below what is drawn in space.
    pub under: Vec<Quad>,
    pub quads: Vec<Quad>,
    /// Shines on what is there: the colours are added.
    pub light: Vec<Quad>,
    pub over: Vec<Quad>,
    /// The page fills a window that is wider than the original's screen. Otherwise nothing of it is seen beside that.
    pub is_filling: bool,
    /// What a mouse can choose: a number of the page's own, and where that is on the page. What is named first lies on top.
    pub spots: Vec<Spot>,
}

pub type Spot = (usize, Rect);

/// Where a point of the window, in its pixels, is on a page.
pub fn on_page(window: (u32, u32), at: [f32; 2]) -> [f32; 2] {
    let layout = Layout::of(window);
    let shift = layout.shift(Side::MIDDLE);
    [0, 1].map(|i| at[i] / layout.scale - shift[i])
}

/// What is chosen there.
pub fn spot_at(spots: &[Spot], at: [f32; 2]) -> Option<usize> {
    let is_in = |[x, y, width, height]: Rect| at[0] >= x && at[0] < x + width && at[1] >= y && at[1] < y + height;
    spots.iter().find(|(_, place)| is_in(*place)).map(|(number, _)| *number)
}

/// What lies on what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Order {
    /// What is named later lies on top.
    Up,
    /// What is named first lies on top: the menus are drawn that way.
    Down,
}

/// Draws pictures of a page at their places. Letters written with it lie among the pictures in the same order.
pub(crate) struct Brush<'a> {
    art: &'a Art,
    painter: Painter<'a>,
    group: Group,
    /// Added to every place.
    moved: [f32; 2],
    spots: Vec<Spot>,
}

impl<'a> Brush<'a> {
    fn new(art: &'a Art, window: (u32, u32), order: Order) -> Self {
        let mut painter = Painter::new(art, Layout::of(window));
        painter.side(Side::MIDDLE);
        Brush { art, painter, group: if order == Order::Up { Group::Marks } else { Group::Pictures }, moved: [0.0; 2], spots: Vec::new() }
    }

    fn size(&self, picture: u16) -> [f32; 2] {
        self.art.size(Picture::Page(picture))
    }

    /// As large as it is.
    fn put(&mut self, picture: u16, at: [f32; 2]) {
        self.tinted(picture, at, WHITE);
    }

    fn tinted(&mut self, picture: u16, [x, y]: [f32; 2], colour: Colour) {
        let [width, height] = self.size(picture);
        self.stretched(picture, [x, y, width, height], colour);
    }

    /// Here a mouse chooses this.
    fn spot(&mut self, number: usize, place: Rect) {
        let place = self.place(place);
        self.spots.push((number, place));
    }

    fn place(&self, [x, y, width, height]: Rect) -> Rect {
        [x + self.moved[0], y + self.moved[1], width, height]
    }

    fn stretched(&mut self, picture: u16, place: Rect, colour: Colour) {
        let place = self.place(place);
        self.painter.picture(self.group, Picture::Page(picture), place, colour, Layer::Front, Mirror::NONE);
    }

    /// The painted keys of a [`Source::Board`] become buttons of a pad: the first says yes, the second goes back. `board` is its place on the
    /// sheet, `buttons` that of [`Source::Buttons`].
    fn buttons_for_keys(&mut self, board: u16, buttons: u16, signs: Signs) {
        const SIDE: f32 = 24.0;
        for ((plate, sign), cap) in (board + 1..).zip([signs.yes, signs.back]).zip(&self.art.caps) {
            let [left, top, right, bottom] = cap.map(|at| at as f32);
            self.put(plate, [left, top]);
            if let Sign::Button(button) = sign {
                let place = Button::ALL.iter().position(|&other| other == button).unwrap_or(0) as u16;
                self.stretched(buttons + place, [(left + right - SIDE) / 2.0, (top + bottom - SIDE) / 2.0, SIDE, SIDE], WHITE);
            }
        }
    }

    fn plain(&mut self, place: Rect, colour: Colour) {
        let place = self.place(place);
        self.painter.picture(self.group, Picture::Plain, place, colour, Layer::Front, Mirror::NONE);
    }

    /// A part of a picture: left, top, right and bottom in it.
    fn part(&mut self, picture: u16, part: [f32; 4], place: Rect, mirror: Mirror) {
        let place = self.place(place);
        if let Some(quad) = self.art.part(Picture::Page(picture), part, place, WHITE, Layer::Front, mirror) {
            self.painter.quad(self.group, quad);
        }
    }

    /// Moves everything after it.
    fn moved(&mut self, by: [f32; 2]) {
        self.moved = by;
    }

    /// Lies under everything and fills the window, however wide it is.
    fn background(&mut self, picture: u16) {
        self.filling(picture, WHITE);
    }

    fn filling(&mut self, picture: u16, colour: Colour) {
        let larger = [0, 1].map(|i| self.painter.layout.size[i] / SCREEN[i]).into_iter().fold(1.0, f32::max);
        let [width, height] = self.size(picture);
        let from_middle = |middle: f32, side: f32| middle * (1.0 - larger) + side * larger;
        self.moved = [0.0; 2];
        self.stretched(picture, [from_middle(SCREEN[0] / 2.0, 0.0), from_middle(SCREEN[1] / 2.0, 0.0), width * larger, height * larger], colour);
    }

    /// How much more a window has beside the original's screen, on each side.
    fn beside(&self) -> f32 {
        beside(self.painter.layout)
    }

    /// The first column of the pictures that reach over the edge of the original's screen is a black line. In a wide window it has to stay out.
    fn line(&self) -> f32 {
        if self.beside() > 0.0 { 1.5 } else { 0.0 }
    }

    fn finish(self) -> Vec<Quad> {
        self.painter.finish()
    }
}

/// The background of the menus, for the sides of the pages that have a picture of their own.
const SIDES: Source = Source::Menu(&[0]);

/// A little darker than behind the menus, so that the page stands out. Of 255.
pub(crate) const SIDES_ARE: u8 = 236;

fn sides(art: &Art, picture: u16, window: (u32, u32)) -> Vec<Quad> {
    const DARK: Colour = [SIDES_ARE, SIDES_ARE, SIDES_ARE, 255];
    let mut brush = Brush::new(art, window, Order::Up);
    if brush.beside() > 0.0 {
        brush.filling(picture, DARK);
    }
    brush.finish()
}

fn beside(layout: Layout) -> f32 {
    layout.shift(Side::MIDDLE)[0]
}

/// What waits out of sight until it moves in has to wait beside the window and not only beside the original's screen, however much wider that is.
/// `far`: where the original lets it wait. Near its place it moves as there.
fn from_beside(x: f32, far: f32, beside: f32) -> f32 {
    x + x.signum() * beside * (x / far).abs().min(1.0).powi(2)
}

/// The sheet of a page on the graphics card.
pub struct Canvas {
    texture: TextureId,
    layout: LayoutId,
    sheet: [usize; 2],
    /// See [`crate::hud::Hud::is_smooth`].
    pub is_smooth: bool,
}

/// Left, top, width and height of the pages' picture in a window: 4 to 3, in the middle.
pub fn picture_in(window: (u32, u32)) -> [u32; 4] {
    let layout = Layout::of(window);
    let [left, top] = layout.shift(Side::MIDDLE).map(|room| (room * layout.scale).round() as u32);
    [left, top, window.0.saturating_sub(2 * left), window.1.saturating_sub(2 * top)]
}

/// Adds as much of a colour as the picture is solid there: its rim is not when it is drawn larger than it is.
const LIGHT: Blend = Blend {
    color: BlendEq { src: BlendFactor::SrcAlpha, dst: BlendFactor::One, op: BlendOperation::Add },
    alpha: BlendEq::ADD,
};

impl Canvas {
    pub fn new(gpu: &Gpu, renderer: &mut Renderer, art: &Art) -> Result<Canvas, String> {
        let corners = VertexLayout::packed(&[
            (Semantic::PositionT, AttrFormat::F32x4),
            (Semantic::Color, AttrFormat::Unorm8x4),
            (Semantic::TexCoord(0), AttrFormat::F32x2),
        ]);
        let layout = renderer.create_layout(gpu, corners)?;
        let [width, height] = art.size.map(|side| side as u32);
        let texture = renderer.upload_texture(gpu, width, height, TexFormat::Rgba8, &[&art.pixels], None, false)?;
        Ok(Canvas { texture, layout, sheet: art.size, is_smooth: true })
    }

    /// A page has a large sheet of its own, which goes when the page is closed.
    pub fn close(self, renderer: &mut Renderer) {
        renderer.destroy_texture(self.texture);
    }

    /// The page on black.
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, drawing: &Drawing, size: (u32, u32)) {
        self.draw_with(gpu, renderer, drawing, size, |_, _| {});
    }

    /// The same, and something in space between what lies under it and the page itself.
    pub fn draw_with(&self, gpu: &Gpu, renderer: &mut Renderer, drawing: &Drawing, size: (u32, u32), between: impl FnOnce(&Gpu, &mut Renderer)) {
        let screen = View::screen(size.0 as f32, size.1 as f32);
        renderer.clear(Some([0.0, 0.0, 0.0, 1.0]), Some(1.0), None);
        renderer.set_view(&screen);
        self.draw_quads(gpu, renderer, &drawing.sides, Blend::ALPHA, size);
        renderer.clear(None, Some(1.0), None);
        renderer.set_scissor((!drawing.is_filling).then(|| picture_in(size)));
        self.draw_quads(gpu, renderer, &drawing.under, Blend::ALPHA, size);
        between(gpu, renderer);
        renderer.clear(None, Some(1.0), None);
        renderer.set_view(&screen);
        for (quads, blend) in [(&drawing.quads, Blend::ALPHA), (&drawing.light, LIGHT), (&drawing.over, Blend::ALPHA)] {
            self.draw_quads(gpu, renderer, quads, blend, size);
        }
        renderer.set_scissor(None);
    }

    /// Over whatever is there.
    pub fn draw_over(&self, gpu: &Gpu, renderer: &mut Renderer, quads: &[Quad], size: (u32, u32)) {
        renderer.clear(None, Some(1.0), None);
        renderer.set_view(&View::screen(size.0 as f32, size.1 as f32));
        self.draw_quads(gpu, renderer, quads, Blend::ALPHA, size);
    }

    fn draw_quads(&self, gpu: &Gpu, renderer: &mut Renderer, quads: &[Quad], blend: Blend, size: (u32, u32)) {
        const FAINTEST: f32 = 8.0 / 255.0;
        if quads.is_empty() {
            return;
        }
        let filter = if self.is_smooth { Filter::Linear } else { Filter::Nearest };
        let sampler = Sampler { min: filter, mag: filter, mip: None, address_u: Address::Clamp, address_v: Address::Clamp, anisotropy: 1 };
        let state = RenderState {
            blend: Some(blend),
            depth: DepthState::LESS_EQUAL,
            alpha_test: AlphaTest { compare: CompareFunction::GreaterEqual, reference: FAINTEST },
            ..RenderState::default()
        }
        .with_texture(self.texture, sampler);
        let corners = corners_of(quads, Layout::of(size).scale, self.sheet);
        renderer.draw(gpu, &Draw {
            layout: self.layout,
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_finds_the_same_place_in_every_window() {
        let spots = [(7, [100.0, 100.0, 50.0, 20.0]), (8, [0.0, 0.0, 640.0, 480.0])];
        for window in [(640, 480), (1280, 960), (1920, 1080), (3440, 1440), (900, 1600)] {
            let layout = Layout::of(window);
            let pixel = |at: [f32; 2]| [0, 1].map(|i| (at[i] + layout.shift(Side::MIDDLE)[i]) * layout.scale);
            let found = |at| spot_at(&spots, on_page(window, pixel(at)));
            assert_eq!([[110.0, 110.0], [149.0, 119.0], [151.0, 110.0], [-5.0, 10.0]].map(found), [Some(7), Some(7), Some(8), None], "{window:?}");
        }
    }

    #[test]
    fn a_page_keeps_its_shape() {
        assert_eq!([(640, 480), (1280, 960)].map(picture_in), [[0, 0, 640, 480], [0, 0, 1280, 960]]);
        assert_eq!([(1920, 1080), (1920, 1200), (3440, 1440)].map(picture_in), [[240, 0, 1440, 1080], [160, 0, 1600, 1200], [760, 0, 1920, 1440]]);
        assert_eq!(picture_in((900, 1600)), [0, 463, 900, 674]);
    }
}
