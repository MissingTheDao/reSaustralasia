//! The pigs: a body for each calling in the clothes of each nation, a face that moves, and what they wear and carry.

use hogs_formats::model::BONES;
use hogs_formats::Files;
use hogs_sim::bones::Frame;
use retro_wgpu::{Gpu, Renderer};
use std::collections::BTreeMap;

use super::models::{read_archive, Build, Look, Mesh, Painter};
use super::snapshot::Figure;
use super::textures::{read_things, Points, Sheet, Wash};

/// By the number of their nation.
pub const NATIONS: [&str; 7] = ["british", "american", "french", "german", "russian", "japanese", "teamlard"];

/// Bones that carry the pack on its back, the hat, and the weapon.
pub const BACK: usize = 1;
pub const HEAD: usize = 2;
pub const HAND: usize = 5;

/// The build whose hat shows the nation. All others wear theirs as a part of the body.
pub const HEAVY: usize = 2;

/// Three models for each build: for near, for farther away, and for far away.
pub const VERSIONS: usize = 3;
pub const FARTHER: [f32; 2] = [1500.0, 4500.0];

/// Two pictures in the archive of a nation stand for the eyes and the mouth of the moment. Those are in an archive of their own,
/// seven of each.
pub const EYES: usize = 118;
pub const MOUTH: usize = 119;
const FACES: usize = 7;

struct Nation {
    sheet: Sheet,
    bodies: Vec<Mesh>,
    /// How many pictures stand before those of the face.
    first_face: usize,
}

pub struct Pigs {
    nations: BTreeMap<usize, Nation>,
    weapons: Vec<Mesh>,
    weapon_sheet: Sheet,
    hats: Vec<Mesh>,
    hat_sheet: Sheet,
}

/// What pigs carry stands on its head as they do, and is turned half round.
pub const CARRIED: Build = Build { size: [-1.0, 1.0, -1.0], without_gaps: false, has_bones: false, face: [None; 2], is_repaired: false };

fn carried(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, name: &str, wash: &Wash, is_repaired: bool) -> Result<(Vec<Mesh>, Sheet), String> {
    let sheet = Sheet::new(gpu, renderer, &read_things(files, &format!("chars/{name}.mtd"), wash)?)?;
    let models = read_archive(files, &format!("chars/{name}.mad"))?;
    let meshes = models.iter().map(|model| Mesh::new(gpu, renderer, model, &sheet, &Build { is_repaired, ..CARRIED })).collect::<Result<_, _>>()?;
    Ok((meshes, sheet))
}

impl Pigs {
    pub fn sheets_mut(&mut self) -> impl Iterator<Item = &mut Sheet> {
        self.nations.values_mut().map(|nation| &mut nation.sheet).chain([&mut self.weapon_sheet, &mut self.hat_sheet])
    }

    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        for nation in self.nations.into_values() {
            nation.sheet.close(renderer);
            nation.bodies.into_iter().for_each(|mesh| mesh.close(renderer));
        }
        self.weapons.into_iter().chain(self.hats).for_each(|mesh| mesh.close(renderer));
        self.weapon_sheet.close(renderer);
        self.hat_sheet.close(renderer);
    }

    /// `nations` are those that take part.
    pub fn load(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, wash: &Wash, nations: &[usize], is_repaired: bool) -> Result<Pigs, String> {
        let faces = read_things(files, "chars/faces.mtd", wash)?;
        // All nations have the same bodies.
        let models = read_archive(files, "chars/british.mad")?;
        let mut all = BTreeMap::new();
        for &number in nations {
            let Some(name) = NATIONS.get(number) else { continue };
            let mut pictures: Vec<Points> = read_things(files, &format!("chars/{name}.mtd"), wash)?;
            let first_face = pictures.len();
            pictures.extend(faces.iter().cloned());
            if first_face <= MOUTH || faces.len() < 2 * FACES {
                return Err(format!("{name}: pictures of the face are missing"));
            }
            let sheet = Sheet::new(gpu, renderer, &pictures)?;
            let build = Build { size: [1.0; 3], without_gaps: false, has_bones: true, face: [Some(EYES), Some(MOUTH)], is_repaired };
            let bodies = models.iter().map(|model| Mesh::new(gpu, renderer, model, &sheet, &build)).collect::<Result<_, _>>()?;
            all.insert(number, Nation { sheet, bodies, first_face });
        }
        let (weapons, weapon_sheet) = carried(gpu, renderer, files, "weapons", wash, is_repaired)?;
        let (hats, hat_sheet) = carried(gpu, renderer, files, "fhats", wash, is_repaired)?;
        Ok(Pigs { nations: all, weapons, weapon_sheet, hats, hat_sheet })
    }

    /// `ahead` is how far away the pig is.
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, painter: &Painter, pig: &Figure, bones: &[Frame; BONES], ahead: f32) {
        let Some(nation) = self.nations.get(&pig.nation) else { return };
        let solid = pig.solid as f32;
        let version = FARTHER.iter().filter(|&&far| ahead >= far).count();
        if let Some(body) = nation.bodies.get(pig.build * VERSIONS + version) {
            let spot = |number: usize| nation.sheet.spots[number];
            let shifts = [
                [0.0; 2],
                nation.sheet.way(spot(EYES), spot(nation.first_face + pig.face[0])),
                nation.sheet.way(spot(MOUTH), spot(nation.first_face + FACES + pig.face[1])),
            ];
            for (part, shift) in shifts.into_iter().enumerate() {
                painter.draw_jointed(gpu, renderer, body, &Look { sheet: &nation.sheet, part, shift, solid }, bones);
            }
        }
        let mut carry = |mesh: Option<&Mesh>, sheet: &Sheet, bone: usize| {
            if let Some(mesh) = mesh {
                painter.draw_rigid(gpu, renderer, mesh, &Look { sheet, part: 0, shift: [0.0; 2], solid }, &bones[bone]);
            }
        };
        carry(pig.weapon.and_then(|i| self.weapons.get(i)), &self.weapon_sheet, HAND);
        carry(self.hats.get(pig.nation).filter(|_| pig.build == HEAVY), &self.hat_sheet, HEAD);
        carry(pig.pack.and_then(|i| self.weapons.get(i)), &self.weapon_sheet, BACK);
    }
}

/// Bones between two steps: their places on the straight way, their turns as well, but brought back to their size.
pub fn between(before: &[Frame; BONES], now: &[Frame; BONES], part: f32) -> [Frame; BONES] {
    std::array::from_fn(|i| mix_frames(&before[i], &now[i], part))
}

pub fn mix_frames(before: &Frame, now: &Frame, part: f32) -> Frame {
    let mix = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * part);
    let length = |v: [f32; 3]| v.iter().map(|v| v * v).sum::<f32>().sqrt();
    let turn = [0, 1, 2].map(|row| {
        let mixed = mix(before.turn[row], now.turn[row]);
        let (is, wanted) = (length(mixed), length(now.turn[row]));
        // Two opposite directions have nothing in between.
        if is < wanted * 0.1 { now.turn[row] } else { mixed.map(|v| v / is * wanted) }
    });
    Frame { turn, place: mix(before.place, now.place) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bones_keep_their_size_on_the_way() {
        let half = |turn: [[f32; 3]; 3], x: f32| Frame { turn: turn.map(|row| row.map(|v| v * 0.5)), place: [x, 0.0, 0.0] };
        let before = half([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], 0.0);
        let now = half([[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], 8.0);
        let mixed = mix_frames(&before, &now, 0.5);
        assert_eq!(mixed.place, [4.0, 0.0, 0.0]);
        assert!((mixed.turn[0][0] - 0.353_55).abs() < 1e-4 && (mixed.turn[0][1] - 0.353_55).abs() < 1e-4);
        assert_eq!(mix_frames(&before, &now, 1.0).turn, now.turn);
        let back = half([[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]], 0.0);
        assert_eq!(mix_frames(&before, &back, 0.5).turn[0], back.turn[0]);
    }
}
