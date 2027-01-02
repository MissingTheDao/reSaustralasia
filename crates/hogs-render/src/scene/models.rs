//! Models: everything on the map that is not ground, and the pigs. How they are lit is the original's own way, for which the card
//! gets a small program: the light of a corner has a floor and a ceiling, and between them it mixes two colours.

use hogs_formats::archive::Archive;
use hogs_formats::model::{read_models, Model, BONES};
use hogs_formats::Files;
use hogs_pigs::body::Finer;
use hogs_sim::bones::Frame;
use retro_wgpu::{Backend, 
    AttrFormat, Blend, BufferId, DepthState, Face, Gpu, Indices, Mat4, PipelineState, ProgramDesc, ProgramDraw, ProgramId, Renderer, Semantic, Topology,
    VertexLayout, VertexWriter, Vertices,
};

use super::land::{in_parts, DARK, FAINTEST, LIGHT};
use super::lamps::{Lamps, PLAIN};
use super::textures::Sheet;

/// The programs for models of one piece and for those with bones.
pub struct Painter {
    rigid: ProgramId,
    jointed: ProgramId,
    covered: Option<ProgramId>,
    /// Of the picture that is being drawn.
    pub haze: [f32; 2],
    pub haze_colour: [u8; 3],
    /// The light of the PlayStation in place of the usual one.
    lamps: Option<Lamps>,
}

/// Where the light of models comes from, not of length 1: hardly a surface that looks up is not in full light. It is steeper than
/// the light of the ground and comes from another side.
const LIGHT_FROM: [f32; 3] = [-0.891_299_25, 3.481_637_7, 0.891_299_25];
/// Of 255: what every corner gets, what the light adds at most for a direction of length 1, and the end of it.
const LEAST: f32 = 112.0;
const MORE: f32 = 248.0;
const MOST: f32 = 248.0;

/// What the two programs have in common. The numbers above are put into it.
const COMMON: &str = r#"
struct Eye { turn: mat4x4<f32>, lens: mat4x4<f32>, screen: vec4<f32> };
struct Look {
    // Where a model of one piece stands. The light goes by this turn also for one with bones.
    world: mat4x4<f32>,
    // Where the light comes from; how solid it is.
    light: vec4<f32>,
    dark: vec4<f32>,
    // The last number: which points are drawn, see `Which`.
    brighter: vec4<f32>,
    haze_colour: vec4<f32>,
    // Beginning and end of the haze; how far to another picture of the sheet.
    haze: vec4<f32>,
    // The light everywhere, and whether there are lamps at all; then of each lamp where it comes from and its colour.
    lamps: array<vec4<f32>, 7>,
};
@group(0) @binding(0) var<uniform> eye: Eye;
@group(1) @binding(0) var<uniform> look: Look;
@group(2) @binding(0) var sheet: texture_2d<f32>;
@group(2) @binding(1) var near_points: sampler;

struct Seen {
    @builtin(position) place: vec4<f32>,
    @location(0) colour: vec3<f32>,
    @location(1) @interpolate(perspective, centroid) point: vec2<f32>,
    @location(2) ahead: f32,
};

fn see(frame: mat4x4<f32>, place: vec3<f32>, way: vec3<f32>, point: vec2<f32>) -> Seen {
    var seen: Seen;
    let from_eye = eye.turn * (frame * vec4<f32>(place, 1.0));
    seen.place = eye.lens * from_eye;
    let facing = dot((look.world * vec4<f32>(way, 0.0)).xyz, look.light.xyz);
    let level = min(LEAST + max(facing, 0.0) * MORE, MOST) / 255.0;
    seen.colour = floor(look.dark.rgb + level * look.brighter.rgb) / 255.0;
    if (look.lamps[0].w > 0.0) {
        // As `Lamps::on`. Here every bone has its own light.
        let long = (frame * vec4<f32>(way, 0.0)).xyz;
        let turned = long / max(length(long), 1.0e-6);
        var sum = look.lamps[0].rgb;
        for (var i = 1; i < 7; i += 2) {
            sum += max(dot(turned, look.lamps[i].xyz), 0.0) * look.lamps[i + 1].rgb;
        }
        seen.colour = min(floor(sum * PLAIN / 256.0), vec3<f32>(255.0)) / PLAIN;
    }
    seen.point = point + look.haze.zw;
    seen.ahead = -from_eye.z;
    return seen;
}

@fragment
fn paint(seen: Seen) -> @location(0) vec4<f32> {
    let point = textureSample(sheet, near_points, seen.point);
    let solid = point.a * look.light.w;
    if (floor(solid * 255.0 + 0.5) < FAINTEST) {
        discard;
    }
    let is_inside = point.a >= 0.5;
    if ((look.brighter.w == 1.0 && !is_inside) || (look.brighter.w == 2.0 && is_inside)) {
        discard;
    }
    let clear = clamp((look.haze.y - seen.ahead) / (look.haze.y - look.haze.x), 0.0, 1.0);
    return vec4<f32>(mix(look.haze_colour.rgb, point.rgb * seen.colour, clear), solid);
}
"#;

/// Leaves and wire where every point of the picture has four places: as many of them are covered as the leaf covers. So nothing has to be
/// drawn from far to near, and nothing is half seen through.
const COVERED: &str = r#"
struct Covered { @location(0) colour: vec4<f32>, @builtin(sample_mask) places: u32 };

@fragment
fn paint_covered(seen: Seen, @builtin(sample_mask) reached: u32) -> Covered {
    let point = textureSample(sheet, near_points, seen.point);
    // How far it is to the edge of the leaf, in points of the screen.
    let steep = max(fwidth(point.a), 0.001);
    let sharp = clamp((point.a - 0.5) / steep + 0.5, 0.0, 1.0);
    // A rope far away is thinner than a point. An edge would tear it to pieces: there it counts how much of it is in the point.
    let covered = mix(sharp, max(sharp, point.a), smoothstep(0.1, 0.4, steep));
    let count = u32(covered * 4.0 + 0.5);
    if (count == 0u) {
        discard;
    }
    // Beside a leaf there is no colour, only black: what of it was mixed in is taken out again.
    let colour = min(point.rgb / max(point.a, 0.1), vec3<f32>(1.0));
    let clear = clamp((look.haze.y - seen.ahead) / (look.haze.y - look.haze.x), 0.0, 1.0);
    var places = array<u32, 5>(0u, 1u, 9u, 11u, 15u);
    var out: Covered;
    out.colour = vec4<f32>(mix(look.haze_colour.rgb, colour * seen.colour, clear), look.light.w);
    // Where the face itself ends in the point, the places chosen here could all lie beside it. So there it keeps those it has.
    out.places = select(15u, places[count], (reached & 15u) == 15u);
    return out;
}
"#;

const RIGID: &str = r#"
@vertex
fn corner(@location(0) place: vec3<f32>, @location(1) way: vec3<f32>, @location(3) point: vec2<f32>) -> Seen {
    return see(look.world, place, way, point);
}
"#;

const JOINTED: &str = r#"
struct Bones { frames: array<mat4x4<f32>, 64> };
@group(3) @binding(0) var<uniform> bones: Bones;

@vertex
fn corner(@location(0) place: vec3<f32>, @location(1) way: vec3<f32>, @location(3) point: vec2<f32>,
          @location(7) weights: vec4<f32>, @location(8) bone: vec4<u32>) -> Seen {
    let frame = bones.frames[bone.x] * weights.x + bones.frames[bone.y] * weights.y + bones.frames[bone.z] * weights.z + bones.frames[bone.w] * weights.w;
    return see(frame, place, way, point);
}
"#;

/// The usual way to paint, and how many places a point needs for the other one.
const PAINT: &str = "paint";
const PLACES: u32 = 4;

/// Which points of a model are drawn. Leaves and fences have soft edges. The original draws the faces of a model from far to near, so
/// that something of the same tree is behind each edge. Here all insides come first and then the edges, which hide nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Which {
    All,
    Insides,
    Edges,
}

/// Bytes of what a program is told for each draw.
const LOOK: usize = 256;

/// A model on the card. The faces of a pig's eyes and mouth stand behind all others, so that they can get other pictures.
#[derive(Debug, Clone, Copy)]
pub struct Mesh {
    corners: BufferId,
    pub parts: [(u32, u32); 3],
    /// The bone whose turn the light of the whole model goes by, that of its first corner: a fault of the original. A pig that
    /// waves its arms keeps the light of its trunk on them.
    lit_by: usize,
    /// Some of its pictures have gaps.
    has_gaps: bool,
    /// Where the bones of a finer body are at rest. Its corners are given there, and not each from its own bone.
    rest: Option<Rest>,
}

/// The places of the bones in a body that does not move.
pub type Rest = [[f32; 3]; BONES];

/// How a mesh is to look.
#[derive(Debug, Clone, Copy)]
pub struct Look<'a> {
    pub sheet: &'a Sheet,
    pub part: usize,
    /// How far it is on the sheet to the picture that is wanted.
    pub shift: [f32; 2],
    /// Up to 255.
    pub solid: f32,
}

pub fn matrix(frame: &Frame) -> Mat4 {
    let [[a, b, c], [d, e, f], [g, h, i]] = frame.turn;
    let [x, y, z] = frame.place;
    [a, b, c, 0.0, d, e, f, 0.0, g, h, i, 0.0, x, y, z, 1.0]
}

impl Painter {
    pub fn new(gpu: &Gpu, renderer: &mut Renderer) -> Result<Painter, String> {
        let numbers = [("LEAST", LEAST), ("MORE", MORE), ("MOST", MOST), ("FAINTEST", FAINTEST), ("PLAIN", PLAIN)];
        let numbers: String = numbers.iter().map(|(name, value)| format!("const {name}: f32 = {value:?};\n")).collect();
        let mut program = |label: &str, own: &str, more: &[(Semantic, AttrFormat)], paint: &str| {
            let corner = [(Semantic::Position, AttrFormat::F32x3), (Semantic::Normal, AttrFormat::F32x3), (Semantic::TexCoord(0), AttrFormat::F32x2)];
            renderer.create_program(gpu, &ProgramDesc {
                label,
                wgsl: &[numbers.as_str(), COMMON, if paint == PAINT { "" } else { COVERED }, own].concat(),
                vertex_entry: "corner",
                fragment_entry: paint,
                layout: VertexLayout::packed(&[&corner[..], more].concat()),
                block_size: LOOK as u32,
                stages: 1,
                instance_block_size: 0,
            })
        };
        let rigid = program("models", RIGID, &[], PAINT)?;
        // With OpenGL its translation is wrong, and nothing at all would be drawn. There leaves are drawn as ever.
        let covered = if gpu.backend == Backend::Gl { None } else { Some(program("leaves", RIGID, &[], "paint_covered")?) };
        // One bone moves each corner of the game's own pigs, up to four those of the finer ones.
        let jointed = program("pigs", JOINTED, &[(Semantic::BlendWeights, AttrFormat::Unorm8x4), (Semantic::BlendIndices, AttrFormat::U8x4)], PAINT)?;
        Ok(Painter { rigid, jointed, covered, haze: [0.0, 1.0], haze_colour: [0; 3], lamps: None })
    }

    /// With the light of these lamps, if there are any.
    pub fn under(self, lamps: Option<Lamps>) -> Painter {
        Painter { lamps, ..self }
    }

    /// Draws a model of one piece, or a jointed one with its bones.
    fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, mesh: &Mesh, look: &Look, frame: &Frame, bones: Option<&[Mat4]>) {
        let has_places = renderer.scene_settings().msaa == PLACES && bones.is_none();
        if let Some(covered) = self.covered.filter(|_| mesh.has_gaps && has_places) {
            self.draw_with(covered, gpu, renderer, mesh, look, frame, bones, Which::All);
        } else if mesh.has_gaps && look.solid >= 255.0 {
            // A veil is seen through everywhere, so there it does not matter.
            self.draw_points(gpu, renderer, mesh, look, frame, bones, Which::Insides);
            self.draw_points(gpu, renderer, mesh, look, frame, bones, Which::Edges);
        } else {
            self.draw_points(gpu, renderer, mesh, look, frame, bones, Which::All);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_points(
        &self, gpu: &Gpu, renderer: &mut Renderer, mesh: &Mesh, look: &Look, frame: &Frame, bones: Option<&[Mat4]>, which: Which,
    ) {
        self.draw_with(if bones.is_some() { self.jointed } else { self.rigid }, gpu, renderer, mesh, look, frame, bones, which);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_with(
        &self, program: ProgramId, gpu: &Gpu, renderer: &mut Renderer, mesh: &Mesh, look: &Look, frame: &Frame, bones: Option<&[Mat4]>, which: Which,
    ) {
        let range = mesh.parts[look.part];
        if range.1 == 0 {
            return;
        }
        let part = |i: usize| (DARK[i] as f32, (LIGHT[i] - DARK[i]) as f32);
        let mut words: Vec<f32> = matrix(frame).to_vec();
        words.extend(LIGHT_FROM);
        words.push(look.solid / 255.0);
        words.extend([part(0).0, part(1).0, part(2).0, 0.0]);
        words.extend([part(0).1, part(1).1, part(2).1, which as i32 as f32]);
        words.extend(in_parts(self.haze_colour));
        words.extend(self.haze);
        words.extend(look.shift);
        words.extend(self.lamps.map_or([0.0; 28], |lamps| lamps.words()));
        let depth = DepthState { write: which != Which::Edges, ..PipelineState::default().depth };
        let block: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        debug_assert_eq!(block.len(), LOOK);
        renderer.draw_with_program(gpu, &ProgramDraw {
            program,
            topology: Topology::TriangleList,
            vertices: Vertices::Buffer(mesh.corners, 0),
            indices: Indices::None,
            range: Some(range),
            base_vertex: 0,
            pipeline: &PipelineState { blend: Some(Blend::ALPHA), cull: Some(Face::Front), depth, ..PipelineState::default() },
            stencil_reference: 0,
            blend_constant: [0.0; 4],
            textures: &[(Some(look.sheet.texture), look.sheet.sampler)],
            bones,
            block: &[&block],
            instance: None,
        });
    }

    pub fn draw_rigid(&self, gpu: &Gpu, renderer: &mut Renderer, mesh: &Mesh, look: &Look, frame: &Frame) {
        self.draw(gpu, renderer, mesh, look, frame, None);
    }

    pub fn draw_jointed(&self, gpu: &Gpu, renderer: &mut Renderer, mesh: &Mesh, look: &Look, bones: &[Frame; BONES]) {
        let light = bones[mesh.lit_by];
        let mut bones = *bones;
        for (bone, rest) in bones.iter_mut().zip(mesh.rest.iter().flatten()) {
            let moved: [f32; 3] = std::array::from_fn(|axis| (0..3).map(|row| rest[row] * bone.turn[row][axis]).sum());
            bone.place = std::array::from_fn(|axis| bone.place[axis] - moved[axis]);
        }
        self.draw(gpu, renderer, mesh, look, &light, Some(&bones.map(|bone| matrix(&bone))));
    }
}

/// How a kind of model stands in its file and which of its faces are drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Build {
    /// What each axis of a corner is multiplied with. The directions for the light are left as they are, as in the original:
    /// so things on the map have their light from below, and what pigs carry from the wrong side.
    pub size: [f32; 3],
    /// Faces whose picture has gaps are left out.
    pub without_gaps: bool,
    pub has_bones: bool,
    /// Pictures that stand for eyes and mouth.
    pub face: [Option<usize>; 2],
    /// The directions go with the axes after all, and chance numbers are replaced by the way the face looks: under lamps one would see it.
    /// And no face shows what lies beside its picture.
    pub is_repaired: bool,
}

/// A direction that can be calculated with. About a third of the files' directions are chance numbers: the original counts those
/// that are no numbers as dark, and the huge ones light a corner fully or not at all.
fn usable(way: [f32; 3]) -> [f32; 3] {
    // Long enough that two parts which nearly cancel each other out still light a corner fully, as in the original.
    const LONG: f32 = 1e30;
    if way.iter().any(|v| v.is_nan()) {
        return [0.0; 3];
    }
    let way = way.map(|v| v.clamp(f32::MIN, f32::MAX));
    let longest = way.iter().fold(0.0f32, |longest, v| longest.max(v.abs()));
    if longest > LONG { way.map(|v| v / longest * LONG) } else { way }
}

impl Mesh {
    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        renderer.destroy_buffer(self.corners);
    }

    /// `sheet` begins with the pictures of the archive that belongs to the model.
    pub fn new(gpu: &Gpu, renderer: &mut Renderer, model: &Model, sheet: &Sheet, build: &Build) -> Result<Mesh, String> {
        let (parts, has_gaps) = corners(model, sheet, build)?;
        const CORNER: usize = 32;
        const BONE: usize = 8;
        let length = if build.has_bones { CORNER + BONE } else { CORNER };
        let mut first = 0;
        let ranges = [0, 1, 2].map(|i| {
            let count = (parts[i].bytes.len() / length) as u32;
            first += count;
            (first - count, count)
        });
        let bytes = parts.map(|part| part.bytes).concat();
        let lit_by = model.corners.first().map_or(0, |corner| corner.bone);
        Ok(Mesh { corners: renderer.create_vertex_buffer(gpu, &bytes), parts: ranges, lit_by, has_gaps, rest: None })
    }

    /// A finer body, or with no `rest` a finer hat. It keeps the light of the `model` it was made from.
    pub fn of_finer(gpu: &Gpu, renderer: &mut Renderer, finer: &Finer, model: &Model, sheet: &Sheet, size: [f32; 3], rest: Option<Rest>) -> Result<Mesh, String> {
        let mut out = VertexWriter::new();
        let mut has_gaps = false;
        for corner in &finer.corners {
            let spot = *sheet.spots.get(corner.picture as usize).ok_or_else(|| format!("{}: picture {} is missing", model.name, corner.picture))?;
            has_gaps |= spot.has_gaps;
            out.f32s(&[0, 1, 2].map(|axis| corner.place[axis] * size[axis])).f32s(&[0, 1, 2].map(|axis| corner.way[axis] * size[axis].signum()));
            out.f32s(&sheet.point(spot, corner.point));
            if rest.is_some() {
                out.u8x4(corner.parts).u8x4(corner.bones);
            }
        }
        let [body, eyes, mouth] = finer.parts.map(|count| count as u32);
        let parts = [(0, body), (body, eyes), (body + eyes, mouth)];
        let lit_by = model.corners.first().map_or(0, |corner| corner.bone);
        Ok(Mesh { corners: renderer.create_vertex_buffer(gpu, &out.bytes), parts, lit_by, has_gaps, rest })
    }
}

/// The corners of a model as the card gets them, for each of its three parts, and whether some of its pictures have gaps.
pub fn corners(model: &Model, sheet: &Sheet, build: &Build) -> Result<([VertexWriter; 3], bool), String> {
    let mut parts: [VertexWriter; 3] = Default::default();
    let quads = model.quads.iter().map(|face| (face.texture, face.corners.to_vec(), face.texture_places.to_vec()));
    let triangles = model.triangles.iter().map(|face| (face.texture, face.corners.to_vec(), face.texture_places.to_vec()));
    let mut has_gaps = false;
    for (texture, corners, points) in triangles.chain(quads) {
        let spot = *sheet.spots.get(texture).ok_or_else(|| format!("{}: picture {texture} is missing", model.name))?;
        if build.without_gaps && spot.has_gaps {
            continue;
        }
        has_gaps |= spot.has_gaps;
        let part = build.face.iter().position(|&number| number == Some(texture)).map_or(0, |i| i + 1);
        let order: &[usize] = if corners.len() == 4 { &[0, 1, 2, 2, 3, 0] } else { &[0, 1, 2] };
        for &i in order {
            let corner = &model.corners[corners[i]];
            let place = [0, 1, 2].map(|axis| f32::from(corner.place[axis]) * build.size[axis]);
            let way = if !build.is_repaired {
                usable(corner.normal)
            } else if corner.has_normal() {
                [0, 1, 2].map(|axis| corner.normal[axis] * build.size[axis].signum())
            } else {
                looks(model, &corners, build.size)
            };
            let out = parts[part].f32s(&place).f32s(&way);
            let point = if build.is_repaired { held(points[i], spot.size) } else { [f32::from(points[i].0), f32::from(points[i].1)] };
            out.f32s(&sheet.point(spot, point));
            if build.has_bones {
                out.u8x4([255, 0, 0, 0]).u8x4([corner.bone as u8, 0, 0, 0]);
            }
        }
    }
    Ok((parts, has_gaps))
}

/// A point of a picture that lies in it. Some 250 faces of the files reach out of theirs: boots, a gun, a tank. The original shows there what it has
/// put beside that picture. A number a little below 0 stands in the file as one a little below 256.
fn held((column, row): (u8, u8), size: [usize; 2]) -> [f32; 2] {
    let hold = |at: u8, side: usize| {
        let (at, last) = (usize::from(at), side - 1);
        if at <= last {
            at
        } else if 256 - at < at - last {
            0
        } else {
            last
        }
    };
    [hold(column, size[0]) as f32, hold(row, size[1]) as f32]
}

/// The way a face looks: its corners go round against the clock, seen from there, and with it if the model is mirrored.
fn looks(model: &Model, corners: &[usize], size: [f32; 3]) -> [f32; 3] {
    let place = |i: usize| [0, 1, 2].map(|axis| f32::from(model.corners[corners[i]].place[axis]) * size[axis]);
    let [from, one, other] = [0, 1, 2].map(place);
    let [u, v] = [one, other].map(|to| [0, 1, 2].map(|axis| to[axis] - from[axis]));
    let side = -size.iter().product::<f32>().signum();
    let way = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]].map(|part| part * side);
    let long = way.iter().map(|part| part * part).sum::<f32>().sqrt();
    if long > 0.0 { way.map(|part| part / long) } else { [0.0, 1.0, 0.0] }
}

/// The light of a corner that looks this way, as the card's program works it out: for comparisons. Whoever changes one of them has to
/// change both.
pub fn lit(way: [f32; 3]) -> [u8; 3] {
    let facing: f32 = way.iter().zip(LIGHT_FROM).map(|(a, b)| a * b).sum();
    let level = (LEAST + facing.max(0.0) * MORE).min(MOST) / 255.0;
    [0, 1, 2].map(|i| (DARK[i] as f32 + level * (LIGHT[i] - DARK[i]) as f32) as u8)
}

/// All models of an archive.
pub fn read_archive(files: &dyn Files, name: &str) -> Result<Vec<Model>, String> {
    let bytes = files.read(name)?;
    let archive = Archive::read(&bytes).map_err(|e| format!("{name}: {e}"))?;
    read_models(&archive).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chance_numbers_become_usable() {
        assert_eq!(usable([0.0, -1.0, 0.5]), [0.0, -1.0, 0.5]);
        assert_eq!(usable([f32::NAN, 1.0, 0.0]), [0.0; 3]);
        assert_eq!(usable([0.0, 3e30, -3e30]), [0.0, 1e30, -1e30]);
        assert_eq!(usable([f32::INFINITY, 0.0, 0.0]), [1e30, 0.0, 0.0]);
    }

    #[test]
    fn faces_stay_in_their_pictures() {
        assert_eq!(held((0, 3), [4, 4]), [0.0, 3.0]);
        assert_eq!(held((4, 11), [4, 4]), [3.0, 3.0]);
        assert_eq!(held((255, 31), [32, 32]), [0.0, 31.0], "one below 0");
        assert_eq!(held((255, 200), [256, 128]), [255.0, 0.0], "a picture as large as they come");
    }

    /// The card counts columns where a frame counts rows.
    #[test]
    fn frames_as_the_card_wants_them() {
        let frame = Frame { turn: [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]], place: [10.0, 20.0, 30.0] };
        let m = matrix(&frame);
        let point = |v: [f32; 4]| [0, 1, 2].map(|row| (0..4).map(|column| m[4 * column + row] * v[column]).sum::<f32>());
        assert_eq!(point([1.0, 1.0, 1.0, 1.0]).map(|v| v as i16), frame.point([1, 1, 1]));
    }
}
