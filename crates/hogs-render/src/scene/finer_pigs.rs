//! Pigs with more in them: rounder bodies, and clothes and faces drawn anew, all made from the player's own files. What was made once is kept, because
//! every page of the menus loads its pigs again.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hogs_formats::model::{read_skeleton, Model, BONES};
use hogs_formats::Files;
use hogs_pigs::body::{self, Finer, Heights, Plate};
use hogs_pigs::canvas::{Drawn, Picture};
use hogs_pigs::{dyed, faces, hats, heights, patterns};

use super::fine::at_once;
use super::models::{read_archive, Rest};
use super::pigs::{EYES, FACES, MOUTH, NATIONS, VERSIONS};
use super::textures::{read_textures, read_things, Canvas, Points, Wash};

/// How much is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PigDetail {
    /// Four times as many faces, and pictures four times as fine.
    Light,
    /// Twenty times as many faces, with what stands out of the clothes, and pictures eight times as fine.
    Full,
}

impl PigDetail {
    pub const fn side(self) -> usize {
        match self {
            PigDetail::Light => 4,
            PigDetail::Full => 8,
        }
    }
}

/// The nations whose signs stand on white.
const SIGN_ON_WHITE: std::ops::RangeInclusive<usize> = 3..=5;
/// Heights are always taken from pictures this fine.
const HEIGHT_SIDE: usize = 8;

/// A set of pictures as they are in the file, and drawn anew from them. One that nothing is known about only gets larger.
pub struct Skins {
    plain: Vec<Points>,
    drawn: Vec<Picture>,
}

/// The bodies, and the hats, which are made from their own pictures.
pub struct Bodies {
    /// By the number of the model. What is far away stays as it is.
    pub pigs: Vec<Option<Finer>>,
    pub hats: Vec<Finer>,
    pub rest: Rest,
}

impl Skins {
    /// The finer pictures in the colours of a mission, `washed` being the plain ones in them.
    pub fn dyed(&self, washed: &[Points]) -> Vec<Vec<[u8; 4]>> {
        let all: Vec<usize> = (0..self.drawn.len().min(washed.len())).collect();
        at_once(&all, |&i| if self.plain[i] == washed[i] { self.drawn[i].points.clone() } else { dyed(&self.drawn[i], &picture(&self.plain[i]), &picture(&washed[i])).points })
    }
}

fn picture(points: &Points) -> Picture {
    Picture { size: points.size, points: points.points.clone() }
}

/// What was made, by the sum of the files it was made from.
struct Kept<T>(Mutex<BTreeMap<u64, Arc<T>>>);

impl<T> Kept<T> {
    /// More than all nations with their faces and hats, light and full, are never wanted together.
    const MOST: usize = 18;

    fn get(&self, key: u64, make: impl FnOnce() -> Result<T, String>) -> Result<Arc<T>, String> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(made) = all.get(&key) {
            return Ok(made.clone());
        }
        let made = Arc::new(make()?);
        if all.len() >= Self::MOST {
            all.clear();
        }
        all.insert(key, made.clone());
        Ok(made)
    }
}

static SKINS: Kept<Skins> = Kept(Mutex::new(BTreeMap::new()));
static BODIES: Kept<Bodies> = Kept(Mutex::new(BTreeMap::new()));

fn sum(files: &dyn Files, names: &[&str], more: usize) -> Result<u64, String> {
    let mut sum = 0xcbf2_9ce4_8422_2325 ^ more as u64;
    for name in names {
        sum = files.read(name)?.iter().fold(sum, |sum, &byte| (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    }
    Ok(sum)
}

fn plain(files: &dyn Files, name: &str) -> Result<Vec<Points>, String> {
    Ok(read_textures(files, name)?.iter().map(Points::of_thing).collect())
}

fn skins(files: &dyn Files, name: &str, side: usize, draw: impl Fn(usize, &Picture) -> Option<Drawn> + Sync) -> Result<Arc<Skins>, String> {
    SKINS.get(sum(files, &[name], side)?, || {
        let plain = plain(files, name)?;
        let numbered: Vec<(usize, &Points)> = plain.iter().enumerate().collect();
        let drawn = at_once(&numbered, |&(n, points)| {
            let own = picture(points);
            let drawn = draw(n, &own).map(|drawn| drawn.picture).filter(|drawn| drawn.size == own.size.map(|length| length * side));
            drawn.unwrap_or_else(|| larger(&own, side))
        });
        Ok(Skins { plain, drawn })
    })
}

fn larger(own: &Picture, side: usize) -> Picture {
    let [w, h] = own.size;
    let points = (0..w * h * side * side).map(|at| own.points[at / (w * side) / side * w + at % (w * side) / side]).collect();
    Picture { size: [w * side, h * side], points }
}

/// The pigs of some nations in the colours of a mission, with all that can be made before it goes to the graphics card.
pub struct Dressed {
    pub detail: PigDetail,
    /// By number: the sheet, and how many pictures stand before those of the face.
    pub nations: Vec<(usize, Canvas, usize)>,
    pub hats: Canvas,
    pub bodies: Arc<Bodies>,
}

pub fn dress(files: &dyn Files, nations: &[usize], detail: PigDetail, wash: &Wash) -> Result<Dressed, String> {
    let bodies = bodies(files, detail)?;
    let washed_faces = read_things(files, "chars/faces.mtd", wash)?;
    let faces = looks(files, detail)?.dyed(&washed_faces);
    let mut all = Vec::new();
    for &number in nations {
        let Some(name) = NATIONS.get(number) else { continue };
        let mut pictures = read_things(files, &format!("chars/{name}.mtd"), wash)?;
        let first_face = pictures.len();
        if first_face <= MOUTH || washed_faces.len() < 2 * FACES {
            return Err(format!("{name}: pictures of the face are missing"));
        }
        let drawn = clothes(files, number, detail)?.dyed(&pictures);
        pictures.extend(washed_faces.iter().cloned());
        all.push((number, canvas(&pictures, drawn.iter().chain(&faces), detail)?, first_face));
    }
    let caps_washed = read_things(files, "chars/fhats.mtd", wash)?;
    let hats = canvas(&caps_washed, caps(files, detail)?.dyed(&caps_washed).iter(), detail)?;
    Ok(Dressed { detail, nations: all, hats, bodies })
}

fn canvas<'a>(plain: &[Points], drawn: impl Iterator<Item = &'a Vec<[u8; 4]>>, detail: PigDetail) -> Result<Canvas, String> {
    let both: Vec<(&Points, &[[u8; 4]])> = plain.iter().zip(drawn.map(Vec::as_slice)).collect();
    Canvas::of(&both, detail.side())
}

/// Which pigs are meant: the files, the nations, the colours and the detail.
pub type Key = (u64, PigDetail);

pub fn key(files: &dyn Files, nations: &[usize], detail: PigDetail, wash: &Wash) -> Result<Key, String> {
    let mut sum = DefaultHasher::new();
    (nations, wash, files.read("chars/british.mad")?, files.read("chars/faces.mtd")?).hash(&mut sum);
    Ok((sum.finish(), detail))
}

/// Pigs that are dressed for a battle or a page and have not been fetched yet, and whether nobody wants them any more.
static READY: Mutex<Vec<(Key, Dressed, Arc<AtomicBool>)>> = Mutex::new(Vec::new());

/// Dresses pigs before they are wanted, or while lesser ones are shown: light ones first, because they are soon done. What goes wrong is told by whoever wants
/// them.
pub fn prepare(files: &dyn Files, nations: &[usize], detail: PigDetail, wash: &Wash, stops: &Arc<AtomicBool>) {
    let Ok((own, _)) = key(files, nations, detail, wash) else { return };
    for detail in [PigDetail::Light, detail].into_iter().take(if detail == PigDetail::Light { 1 } else { 2 }) {
        if stops.load(Ordering::Relaxed) {
            return;
        }
        let Ok(dressed) = dress(files, nations, detail, wash) else { return };
        let mut ready = READY.lock().unwrap_or_else(PoisonError::into_inner);
        ready.push(((own, detail), dressed, stops.clone()));
        ready.retain(|(_, _, stops)| !stops.load(Ordering::Relaxed));
    }
}

/// The best of these pigs that are ready, if they are better than `than` and not better than wanted.
pub fn fetch((own, wanted): Key, than: Option<PigDetail>) -> Option<Dressed> {
    let mut ready = READY.lock().unwrap_or_else(PoisonError::into_inner);
    let best = (0..ready.len()).filter(|&i| ready[i].0.0 == own && ready[i].0.1 <= wanted && Some(ready[i].0.1) > than).max_by_key(|&i| ready[i].0.1)?;
    let (_, dressed, _) = ready.swap_remove(best);
    // Lesser ones are of no use any more.
    ready.retain(|((its, detail), ..)| *its != own || *detail > dressed.detail);
    Some(dressed)
}

/// How much suits this PC. `own`: the memory of a graphics card that has its own, as far as it is known. `all`: that of the PC.
pub fn that_suits(has_own: bool, own: Option<u64>, all: Option<u64>) -> Option<PigDetail> {
    const GIB: u64 = 1 << 30;
    match () {
        // A PC with 4 GB says it has a little less, because the system and the graphics take theirs first. One with 3 GB never has more than these.
        _ if all.is_some_and(|all| all <= 3 * GIB) => None,
        _ if has_own && own.is_none_or(|own| own >= 2 * GIB - GIB / 4) => Some(PigDetail::Full),
        _ => Some(PigDetail::Light),
    }
}

/// The clothes of a nation.
pub fn clothes(files: &dyn Files, nation: usize, detail: PigDetail) -> Result<Arc<Skins>, String> {
    let name = NATIONS.get(nation).ok_or("a nation that is not there")?;
    skins(files, &format!("chars/{name}.mtd"), detail.side(), |n, own| (n < EYES).then(|| patterns::uniform(n, own, detail.side(), SIGN_ON_WHITE.contains(&nation))).flatten())
}

/// Eyes, then mouths.
pub fn looks(files: &dyn Files, detail: PigDetail) -> Result<Arc<Skins>, String> {
    skins(files, "chars/faces.mtd", detail.side(), |n, own| (n < 2 * FACES).then(|| faces::face(n, own, detail.side())).flatten())
}

pub fn caps(files: &dyn Files, detail: PigDetail) -> Result<Arc<Skins>, String> {
    /// So many pictures the hats are known to have.
    const CAPS: usize = 25;
    skins(files, "chars/fhats.mtd", detail.side(), |n, own| (n < CAPS).then(|| hats::hat(n, own, detail.side())))
}

fn plain_model(model: &Model) -> body::Model {
    let face = |corners: &[usize], points: &[(u8, u8)], picture| body::Face { corners: corners.to_vec(), points: points.iter().map(|&(x, y)| [x, y]).collect(), picture };
    let triangles = model.triangles.iter().map(|one| face(&one.corners, &one.texture_places, one.texture));
    let quads = model.quads.iter().map(|one| face(&one.corners, &one.texture_places, one.texture));
    body::Model { corners: model.corners.iter().map(|corner| (corner.place, corner.bone)).collect(), faces: triangles.chain(quads).collect() }
}

/// The bodies are the same for all nations.
pub fn bodies(files: &dyn Files, detail: PigDetail) -> Result<Arc<Bodies>, String> {
    const ARCHIVE: &str = "chars/british.mad";
    const PICTURES: &str = "chars/british.mtd";
    const SKELETON: &str = "chars/pig.hir";
    BODIES.get(sum(files, &[ARCHIVE, PICTURES, SKELETON, "chars/fhats.mad", "chars/fhats.mtd"], detail.side())?, || {
        let skeleton = read_skeleton(&files.read(SKELETON)?).map_err(|e| format!("{SKELETON}: {e}"))?;
        let mut rest = [[0.0_f64; 3]; BONES];
        for (i, bone) in skeleton.iter().enumerate() {
            let from = if bone.parent == i { [0.0; 3] } else { rest[bone.parent] };
            rest[i] = std::array::from_fn(|axis| from[axis] + f64::from(bone.place[axis]));
        }
        let (mut of_body, of_faces, of_hats) = (plain(files, PICTURES)?, plain(files, "chars/faces.mtd")?, plain(files, "chars/fhats.mtd")?);
        if of_body.len() <= MOUTH || of_faces.len() <= FACES {
            return Err("pictures of the face are missing".into());
        }
        (of_body[EYES], of_body[MOUTH]) = (of_faces[0].clone(), of_faces[FACES].clone());
        let plates = |all: &[Points]| all.iter().map(|points| Plate::of(points.size, &points.points)).collect::<Vec<_>>();
        let numbered = |all: &[Points]| all.iter().map(picture).enumerate().collect::<Vec<_>>();
        let gathered = |drawn: Vec<Option<(usize, body::Height)>>, is_body| -> Heights { heights(drawn.into_iter().flatten(), is_body) };
        let hat_heights = gathered(at_once(&numbered(&of_hats), |(n, own)| hats::hat(*n, own, HEIGHT_SIDE).height.map(|height| (*n, height))), false);
        // Only the full ones have anything that stands out.
        let pig_heights = (detail == PigDetail::Full).then(|| {
            gathered(at_once(&numbered(&of_body[..EYES]), |(n, own)| patterns::uniform(*n, own, HEIGHT_SIDE, false)?.height.map(|height| (*n, height))), true)
        });
        let (pig_plates, hat_plates) = (plates(&of_body[..=MOUTH]), plates(&of_hats));
        let models: Vec<(usize, body::Model)> = read_archive(files, ARCHIVE)?.iter().map(plain_model).enumerate().collect();
        let pigs = at_once(&models, |(number, model)| match number % VERSIONS {
            0 => Some(body::body(model, &rest, &pig_plates, pig_heights.as_ref())),
            1 => Some(body::body(model, &rest, &pig_plates, None)),
            _ => None,
        });
        let hats: Vec<(String, body::Model)> = read_archive(files, "chars/fhats.mad")?.iter().map(|model| (model.name.clone(), plain_model(model))).collect();
        let hats = at_once(&hats, |(name, model)| body::hat(model, name, &hat_plates, &hat_heights));
        Ok(Bodies { pigs, hats, rest: rest.map(|place| place.map(|v| v as f32)) })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weak_pcs_get_less() {
        const GB: u64 = 1 << 30;
        assert_eq!(that_suits(true, Some(8 * GB), Some(16 * GB)), Some(PigDetail::Full));
        assert_eq!(that_suits(true, Some(2 * GB), None), Some(PigDetail::Full));
        assert_eq!(that_suits(true, None, Some(16 * GB)), Some(PigDetail::Full), "a card of its own, and nobody knows how large");
        assert_eq!(that_suits(true, Some(GB), Some(16 * GB)), Some(PigDetail::Light));
        assert_eq!(that_suits(false, Some(8 * GB), Some(32 * GB)), Some(PigDetail::Light), "it shares the PC's memory");
        assert_eq!(that_suits(false, None, Some(4 * GB - GB / 2)), Some(PigDetail::Light));
        assert_eq!(that_suits(true, Some(8 * GB), Some(3 * GB)), None);
    }
}
