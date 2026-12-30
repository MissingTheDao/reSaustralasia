//! The models of a map's things: crates, houses, trees, shells, animals, vehicles and planes.

use hogs_formats::program::{Program, ThingNames};
use hogs_formats::Files;
use hogs_sim::bones::Frame;
use retro_wgpu::{Gpu, Renderer};
use std::collections::BTreeMap;

use super::models::{read_archive, Build, Look, Mesh, Painter};
use super::textures::{read_things, Sheet, Wash};

/// Every map has an archive of its own with all its models, and one with their pictures.
pub struct Things {
    sheet: Sheet,
    /// By their numbers among all things.
    meshes: BTreeMap<i32, Mesh>,
    /// How wide they are, from one side to the other.
    widths: BTreeMap<i32, f32>,
}

/// The models are twice as large as the things, and stand on their heads.
pub const SIZE: [f32; 3] = [0.5, -0.5, 0.5];
/// Pieces of buildings. Their panes are left out, so that one can look and shoot through.
pub const PIECES: std::ops::Range<i32> = 0xad..0x17c;
/// Everything that is scenery. It becomes a veil when it stands before the pig one watches.
const VEILS: std::ops::Range<i32> = 0x1c..0x17c;

pub fn is_veil(number: i32) -> bool {
    VEILS.contains(&number)
}

impl Things {
    pub fn load(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, map: &str, wash: &Wash, is_repaired: bool) -> Result<Things, String> {
        const PROGRAM: &str = "warhogs_.exe";
        /// More than there are.
        const NUMBERS: i32 = 0x200;
        let program = files.read(PROGRAM)?;
        let names = Program::read(&program).and_then(|program| ThingNames::read(&program)).map_err(|e| format!("{PROGRAM}: {e}"))?;
        let sheet = Sheet::new(gpu, renderer, &read_things(files, &format!("maps/{map}.mtd"), wash)?)?;
        let models = read_archive(files, &format!("maps/{map}.mad"))?;
        let (mut meshes, mut widths) = (BTreeMap::new(), BTreeMap::new());
        for number in 0..NUMBERS {
            // Of two models with one name the last one counts.
            let is_it = |name: &str| models.iter().rev().find(|model| model.name.eq_ignore_ascii_case(name));
            let Some(model) = names.name(number).and_then(is_it) else { continue };
            let build = Build { size: SIZE, without_gaps: PIECES.contains(&number), has_bones: false, face: [None; 2], is_repaired };
            let across = || model.corners.iter().map(|corner| f32::from(corner.place[2]) * SIZE[2]);
            widths.insert(number, across().fold(f32::MIN, f32::max) - across().fold(f32::MAX, f32::min));
            meshes.insert(number, Mesh::new(gpu, renderer, model, &sheet, &build)?);
        }
        Ok(Things { sheet, meshes, widths })
    }

    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        self.sheet.close(renderer);
        self.meshes.into_values().for_each(|mesh| mesh.close(renderer));
    }

    pub fn sheet_mut(&mut self) -> &mut Sheet {
        &mut self.sheet
    }

    pub fn width(&self, number: i32) -> Option<f32> {
        self.widths.get(&number).copied()
    }

    /// Things without a model are not seen, and the original has some.
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, painter: &Painter, number: i32, frame: &Frame, solid: f32) {
        if let Some(mesh) = self.meshes.get(&number) {
            painter.draw_rigid(gpu, renderer, mesh, &Look { sheet: &self.sheet, part: 0, shift: [0.0; 2], solid }, frame);
        }
    }
}
