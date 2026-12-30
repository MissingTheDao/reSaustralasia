//! The sky: a dome over the map and another one below it, with four pictures of the land's sky around them. They stand still and do
//! not go along with the camera; only their height follows it a little, so that the horizon sinks as one rises.

use hogs_formats::archive::Archive;
use hogs_formats::model::read_models;
use hogs_formats::Files;
use retro_wgpu::{Sampler, 
    AttrFormat, BufferId, DepthState, Draw, DrawParams, Face, Gpu, Indices, LayoutId, Material, RenderState, Renderer, Semantic, TexFormat, TextureId,
    Topology, VertexLayout, VertexWriter, Vertices,
};

use super::land::Land;
use super::textures::{read_textures, Points, SAMPLER};

pub struct Sky {
    pub sampler: Sampler,
    layout: LayoutId,
    upper: Dome,
    lower: Dome,
}

/// Which corners show which picture.
struct Dome {
    corners: BufferId,
    parts: Vec<(TextureId, (u32, u32))>,
}

/// How much larger the domes are than their models: 256 times, and half of that in height.
pub const SIZE: [f32; 3] = [256.0, 128.0, 256.0];

impl Sky {
    pub fn load(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, land: &Land) -> Result<Sky, String> {
        const MODELS: &str = "chars/skydome.mad";
        let layout = VertexLayout::packed(&[(Semantic::Position, AttrFormat::F32x3), (Semantic::TexCoord(0), AttrFormat::F32x2)]);
        let layout = renderer.create_layout(gpu, layout)?;
        let mut textures = Vec::new();
        for texture in read_textures(files, land.sky)? {
            let picture = Points::of_thing(&texture);
            let bytes: Vec<u8> = picture.points.concat();
            let [width, height] = picture.size.map(|side| side as u32);
            textures.push((renderer.upload_texture(gpu, width, height, TexFormat::Rgba8, &[&bytes], None, false)?, picture));
        }
        let bytes = files.read(MODELS)?;
        let models = Archive::read(&bytes).and_then(|archive| read_models(&archive)).map_err(|e| format!("{MODELS}: {e}"))?;
        let mut domes = models.iter().map(|model| {
            let mut out = VertexWriter::new();
            let mut parts = Vec::new();
            let mut count = 0;
            for (number, (texture, picture)) in textures.iter().enumerate() {
                let first = count;
                // What has gaps in its picture is left out here, and the domes have no faces with four corners.
                for face in model.triangles.iter().filter(|face| face.texture == number && !picture.has_gaps) {
                    for (corner, point) in face.corners.iter().zip(face.texture_places) {
                        let [x, y, z] = model.corners[*corner].place.map(f32::from);
                        let [width, height] = picture.size.map(|side| side as f32);
                        // Upright, and turned half round.
                        out.f32s(&[-x * SIZE[0], -y * SIZE[1], -z * SIZE[2]]);
                        out.f32s(&[(f32::from(point.0) + 0.5) / width, (f32::from(point.1) + 0.5) / height]);
                        count += 1;
                    }
                }
                parts.push((*texture, (first, count - first)));
            }
            (out, parts)
        });
        let mut dome = || {
            let (corners, parts) = domes.next().ok_or_else(|| format!("{MODELS}: two domes are needed"))?;
            Ok::<_, String>(Dome { corners: renderer.create_vertex_buffer(gpu, &corners.bytes), parts })
        };
        Ok(Sky { sampler: SAMPLER, layout, upper: dome()?, lower: dome()? })
    }

    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        // Both domes show the same pictures.
        self.upper.parts.iter().for_each(|&(texture, _)| renderer.destroy_texture(texture));
        renderer.destroy_buffer(self.upper.corners);
        renderer.destroy_buffer(self.lower.corners);
    }

    /// `height` is that of the camera, `lit` how bright the sky is, up to 255.
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, height: f32, lit: f32) {
        let [upper, lower] = heights(height);
        for (dome, height) in [(&self.upper, upper), (&self.lower, lower)] {
            let mut params = DrawParams::default();
            params.world[13] = height;
            let light = lit / 255.0;
            params.material = Material { diffuse: [light, light, light, 1.0], diffuse_from_vertex: false, ..Material::default() };
            for &(texture, range) in dome.parts.iter().filter(|(_, (_, count))| *count > 0) {
                let state = RenderState { depth: DepthState::OFF, cull: Some(Face::Front), ..RenderState::default() }.with_texture(texture, self.sampler);
                renderer.draw(gpu, &Draw {
                    layout: self.layout,
                    topology: Topology::TriangleList,
                    vertices: Vertices::Buffer(dome.corners, 0),
                    indices: Indices::None,
                    range: Some(range),
                    base_vertex: 0,
                    state: &state,
                    params: &params,
                    bones: None,
                });
            }
        }
    }
}

/// Where the middles of the domes are, by the height of the camera.
pub fn heights(camera: f32) -> [f32; 2] {
    [-(75.0 * camera + 150_000.0), 50_000.0 - 300.0 * camera]
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_domes_sink_as_one_rises() {
        assert_eq!(super::heights(0.0), [-150_000.0, 50_000.0]);
        assert_eq!(super::heights(1000.0), [-225_000.0, -250_000.0]);
    }
}
