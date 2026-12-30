//! Little pictures that always face the eye. They are put together on the screen and only have a depth.

use retro_wgpu::{
    AttrFormat, DepthState, Draw, DrawParams, Fog, Gpu, Indices, LayoutId, RenderState, Renderer, Semantic, Topology, VertexLayout, VertexWriter,
    Vertices,
};

use super::land::glowing;
use super::textures::Sheet;

/// Whether a picture is added to what is there, or covers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    Added,
    /// The same, whatever stands before it.
    AddedOnTop,
}

#[derive(Default)]
pub struct Flat {
    pub corners: VertexWriter,
}

pub fn layout() -> VertexLayout {
    let corner = [(Semantic::PositionT, AttrFormat::F32x4), (Semantic::Color, AttrFormat::Unorm8x4), (Semantic::TexCoord(0), AttrFormat::F32x2)];
    VertexLayout::packed(&corner)
}

impl Flat {
    /// Left, top, right and bottom in the window's points, and the two ends of the picture on its sheet.
    pub fn quad(&mut self, [left, top, right, bottom]: [f32; 4], [begin, end]: [[f32; 2]; 2], [red, green, blue]: [u8; 3], depth: f32) {
        let ([from_u, from_v], [to_u, to_v]) = (begin, end);
        let corners = [(left, top, from_u, from_v), (right, top, to_u, from_v), (right, bottom, to_u, to_v), (left, bottom, from_u, to_v)];
        for i in [0, 1, 2, 2, 3, 0] {
            let (x, y, u, v) = corners[i];
            self.corners.f32s(&[x, y, depth, 1.0]).u8x4([red, green, blue, 255]).f32s(&[u, v]);
        }
    }

    /// Haze never lies over these pictures: the original says of them that they are right before the eye.
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, layout: LayoutId, sheet: &Sheet, light: Light) {
        if self.corners.bytes.is_empty() {
            return;
        }
        let state = match light {
            Light::Added => glowing(sheet, Fog::OFF),
            Light::AddedOnTop => RenderState { depth: DepthState::OFF, ..glowing(sheet, Fog::OFF) },
        };
        renderer.draw(gpu, &Draw {
            layout,
            topology: Topology::TriangleList,
            vertices: Vertices::Slice(&self.corners.bytes),
            indices: Indices::None,
            range: None,
            base_vertex: 0,
            state: &state,
            params: &DrawParams::default(),
            bones: None,
        });
    }
}
