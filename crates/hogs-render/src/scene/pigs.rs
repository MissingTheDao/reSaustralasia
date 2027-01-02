//! The pigs: a body for each calling in the clothes of each nation, a face that moves, and what they wear and carry.

use hogs_formats::model::{Model, BONES};
use hogs_formats::Files;
use hogs_sim::bones::Frame;
use retro_wgpu::{Gpu, Renderer};
use std::collections::BTreeMap;

use super::finer_pigs::{dress, fetch, key, Dressed, Key, PigDetail};
use super::models::{read_archive, Build, Look, Mesh, Painter};
use super::snapshot::Figure;
use super::textures::{read_things, Points, Sheet, Spot, Wash};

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
pub const FACES: usize = 7;

struct Nation {
    sheet: Sheet,
    /// Which of the sets of bodies fits its sheet.
    bodies: usize,
    /// How many pictures stand before those of the face.
    first_face: usize,
}

/// What pigs are made of, without what they carry.
struct Wardrobe {
    nations: BTreeMap<usize, Nation>,
    /// The bodies, by where their pictures lie. That is the same for all nations whose pictures have the same sizes.
    bodies: Vec<(Vec<Spot>, Vec<Mesh>)>,
    hats: Vec<Mesh>,
    hat_sheet: Sheet,
}

pub struct Pigs {
    wardrobe: Wardrobe,
    weapons: Vec<Mesh>,
    weapon_sheet: Sheet,
    /// Finer ones that are still to come.
    better: Option<Better>,
}

struct Better {
    wanted: Key,
    now: Option<PigDetail>,
    models: Vec<Model>,
    hat_models: Vec<Model>,
    is_repaired: bool,
    coming: Option<Coming>,
}

impl Better {
    /// The new ones, when all of them lies on the graphics card.
    fn step(&mut self, gpu: &Gpu, renderer: &mut Renderer) -> Result<Option<Wardrobe>, String> {
        if self.coming.is_none() {
            self.coming = fetch(self.wanted, self.now).map(Coming::new);
        }
        let Some(coming) = &mut self.coming else { return Ok(None) };
        if !coming.step(gpu, renderer, &self.models, &self.hat_models, self.is_repaired)? {
            return Ok(None);
        }
        self.now = Some(coming.dressed.detail);
        self.coming.take().map(Coming::done).transpose()
    }
}

/// Finer pigs on their way to the graphics card.
struct Coming {
    dressed: Dressed,
    nations: BTreeMap<usize, Nation>,
    bodies: Vec<(Vec<Spot>, Vec<Mesh>)>,
    hats: Vec<Mesh>,
    hat_sheet: Option<Sheet>,
}

impl Coming {
    fn new(dressed: Dressed) -> Coming {
        Coming { dressed, nations: BTreeMap::new(), bodies: Vec::new(), hats: Vec::new(), hat_sheet: None }
    }

    /// One sheet or one body. `true`: nothing is left.
    fn step(&mut self, gpu: &Gpu, renderer: &mut Renderer, models: &[Model], hat_models: &[Model], is_repaired: bool) -> Result<bool, String> {
        if let Some((number, canvas, first_face)) = self.dressed.nations.pop() {
            let sheet = Sheet::of_canvas(gpu, renderer, &canvas)?;
            let set = self.bodies.iter().position(|(spots, _)| *spots == sheet.spots).unwrap_or_else(|| {
                self.bodies.push((sheet.spots.clone(), Vec::new()));
                self.bodies.len() - 1
            });
            self.nations.insert(number, Nation { sheet, bodies: set, first_face });
            return Ok(false);
        }
        let made = &self.dressed.bodies;
        if let Some((set, (_, bodies))) = self.bodies.iter_mut().enumerate().find(|(_, (_, bodies))| bodies.len() < models.len()) {
            let Some(nation) = self.nations.values().find(|nation| nation.bodies == set) else { return Err("bodies of nobody".into()) };
            let (number, model) = (bodies.len(), &models[bodies.len()]);
            bodies.push(match made.pigs.get(number).and_then(Option::as_ref) {
                Some(body) => Mesh::of_finer(gpu, renderer, body, model, &nation.sheet, [1.0; 3], Some(made.rest))?,
                None => Mesh::new(gpu, renderer, model, &nation.sheet, &body_build(is_repaired))?,
            });
            return Ok(false);
        }
        let Some(sheet) = &self.hat_sheet else {
            self.hat_sheet = Some(Sheet::of_canvas(gpu, renderer, &self.dressed.hats)?);
            return Ok(false);
        };
        let Some((hat, model)) = made.hats.iter().zip(hat_models).nth(self.hats.len()) else { return Ok(true) };
        self.hats.push(Mesh::of_finer(gpu, renderer, hat, model, sheet, CARRIED.size, None)?);
        Ok(false)
    }

    fn done(self) -> Result<Wardrobe, String> {
        Ok(Wardrobe { nations: self.nations, bodies: self.bodies, hats: self.hats, hat_sheet: self.hat_sheet.ok_or("no sheet of hats")? })
    }

    fn close(self, renderer: &mut Renderer) {
        self.nations.into_values().map(|nation| nation.sheet).chain(self.hat_sheet).for_each(|sheet| sheet.close(renderer));
        self.bodies.into_iter().flat_map(|(_, bodies)| bodies).chain(self.hats).for_each(|mesh| mesh.close(renderer));
    }
}

impl Wardrobe {
    fn close(self, renderer: &mut Renderer) {
        self.nations.into_values().map(|nation| nation.sheet).chain([self.hat_sheet]).for_each(|sheet| sheet.close(renderer));
        self.bodies.into_iter().flat_map(|(_, bodies)| bodies).chain(self.hats).for_each(|mesh| mesh.close(renderer));
    }
}

fn body_build(is_repaired: bool) -> Build {
    Build { size: [1.0; 3], without_gaps: false, has_bones: true, face: [Some(EYES), Some(MOUTH)], is_repaired }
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
        let Wardrobe { nations, hat_sheet, .. } = &mut self.wardrobe;
        nations.values_mut().map(|nation| &mut nation.sheet).chain([&mut self.weapon_sheet, hat_sheet])
    }

    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        self.wardrobe.close(renderer);
        if let Some(coming) = self.better.and_then(|better| better.coming) {
            coming.close(renderer);
        }
        self.weapons.into_iter().for_each(|mesh| mesh.close(renderer));
        self.weapon_sheet.close(renderer);
    }

    /// `nations` are those that take part. `detail`: they are finer than the game's own, and it is waited for.
    pub fn load(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, wash: &Wash, nations: &[usize], is_repaired: bool, detail: Option<PigDetail>) -> Result<Pigs, String> {
        let dressed = detail.map(|detail| dress(files, nations, detail, wash)).transpose()?;
        Pigs::dressed(gpu, renderer, files, wash, nations, is_repaired, dressed)
    }

    /// The same without waiting: the best that are ready, or the game's own. [`Pigs::go_on`] brings the better ones.
    pub fn load_now(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, wash: &Wash, nations: &[usize], is_repaired: bool, detail: Option<PigDetail>) -> Result<Pigs, String> {
        let wanted = detail.map(|detail| key(files, nations, detail, wash)).transpose()?;
        let dressed = wanted.and_then(|wanted| fetch(wanted, None));
        let now = dressed.as_ref().map(|dressed| dressed.detail);
        let pigs = Pigs::dressed(gpu, renderer, files, wash, nations, is_repaired, dressed)?;
        let better = wanted.filter(|&(_, detail)| Some(detail) > now).map(|wanted| -> Result<_, String> {
            Ok(Better { wanted, now, models: read_archive(files, "chars/british.mad")?, hat_models: read_archive(files, "chars/fhats.mad")?, is_repaired, coming: None })
        });
        Ok(Pigs { better: better.transpose()?, ..pigs })
    }

    fn dressed(gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, wash: &Wash, nations: &[usize], is_repaired: bool, dressed: Option<Dressed>) -> Result<Pigs, String> {
        // All nations have the same bodies.
        let models = read_archive(files, "chars/british.mad")?;
        let (weapons, weapon_sheet) = carried(gpu, renderer, files, "weapons", wash, is_repaired)?;
        let wardrobe = if let Some(dressed) = dressed {
            let hat_models = read_archive(files, "chars/fhats.mad")?;
            let mut coming = Coming::new(dressed);
            while !coming.step(gpu, renderer, &models, &hat_models, is_repaired)? {}
            coming.done()?
        } else {
            let faces = read_things(files, "chars/faces.mtd", wash)?;
            let mut all = BTreeMap::new();
            let mut sets: Vec<(Vec<Spot>, Vec<Mesh>)> = Vec::new();
            for &number in nations {
                let Some(name) = NATIONS.get(number) else { continue };
                let mut pictures: Vec<Points> = read_things(files, &format!("chars/{name}.mtd"), wash)?;
                let first_face = pictures.len();
                pictures.extend(faces.iter().cloned());
                if first_face <= MOUTH || faces.len() < 2 * FACES {
                    return Err(format!("{name}: pictures of the face are missing"));
                }
                let sheet = Sheet::new(gpu, renderer, &pictures)?;
                let set = sets.iter().position(|(spots, _)| *spots == sheet.spots);
                if set.is_none() {
                    let own = models.iter().map(|model| Mesh::new(gpu, renderer, model, &sheet, &body_build(is_repaired))).collect::<Result<_, _>>()?;
                    sets.push((sheet.spots.clone(), own));
                }
                all.insert(number, Nation { sheet, bodies: set.unwrap_or(sets.len() - 1), first_face });
            }
            let (hats, hat_sheet) = carried(gpu, renderer, files, "fhats", wash, is_repaired)?;
            Wardrobe { nations: all, bodies: sets, hats, hat_sheet }
        };
        Ok(Pigs { wardrobe, weapons, weapon_sheet, better: None })
    }

    /// Before every picture: if better pigs are ready, a small part of them goes to the graphics card, and when all is there they take the place of the others.
    pub fn go_on(&mut self, gpu: &Gpu, renderer: &mut Renderer) {
        let Some(better) = &mut self.better else { return };
        match better.step(gpu, renderer) {
            Ok(Some(new)) => {
                std::mem::replace(&mut self.wardrobe, new).close(renderer);
                if better.now == Some(better.wanted.1) {
                    self.better = None;
                }
            }
            Ok(None) => {}
            // They stay as they are.
            Err(_) => self.better = None,
        }
    }

    /// Waits for the best pigs.
    pub fn finish(&mut self, gpu: &Gpu, renderer: &mut Renderer, files: &dyn Files, wash: &Wash, nations: &[usize]) -> Result<(), String> {
        let Some(mut better) = self.better.take() else { return Ok(()) };
        if let Some(coming) = better.coming.take() {
            coming.close(renderer);
        }
        let mut coming = Coming::new(dress(files, nations, better.wanted.1, wash)?);
        while !coming.step(gpu, renderer, &better.models, &better.hat_models, better.is_repaired)? {}
        std::mem::replace(&mut self.wardrobe, coming.done()?).close(renderer);
        Ok(())
    }

    pub fn are_dressed(&self) -> bool {
        self.better.is_none()
    }

    /// What they are now, if better ones are still to come.
    pub fn now(&self) -> Option<Option<PigDetail>> {
        self.better.as_ref().map(|better| better.now)
    }

    /// `ahead` is how far away the pig is.
    pub fn draw(&self, gpu: &Gpu, renderer: &mut Renderer, painter: &Painter, pig: &Figure, bones: &[Frame; BONES], ahead: f32) {
        let wardrobe = &self.wardrobe;
        let Some(nation) = wardrobe.nations.get(&pig.nation) else { return };
        let solid = pig.solid as f32;
        let version = FARTHER.iter().filter(|&&far| ahead >= far).count();
        if let Some(body) = wardrobe.bodies[nation.bodies].1.get(pig.build * VERSIONS + version) {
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
        carry(wardrobe.hats.get(pig.nation).filter(|_| pig.build == HEAVY), &wardrobe.hat_sheet, HEAD);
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
