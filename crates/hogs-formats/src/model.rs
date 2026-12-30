//! Models: three files with one name in an archive. `.VTX` holds the corners, `.NO2` a direction for each corner, `.FAC` the faces.

use crate::archive::Archive;
use crate::{Error, Reader, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub name: String,
    pub corners: Vec<Corner>,
    pub triangles: Vec<Face<3>>,
    pub quads: Vec<Face<4>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub place: [i16; 3],
    /// The bone that moves this corner. Models without bones have it at 0.
    pub bone: usize,
    /// The direction for the light. In a third of all corners of the game's files these are chance numbers, some not even numbers;
    /// the game computes its light with them all the same. [`Corner::has_normal`] tells.
    pub normal: [f32; 3],
}

impl Corner {
    pub fn has_normal(&self) -> bool {
        let length = self.normal.iter().map(|x| x * x).sum::<f32>();
        (length - 1.0).abs() < 0.02
    }
}

/// In a quad the corners go round, not across.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Face<const N: usize> {
    /// Column and row in the texture.
    pub texture_places: [(u8, u8); N],
    pub corners: [usize; N],
    /// Number of the texture, counted from the first of the archive that belongs to the model.
    pub texture: usize,
}

/// The skeleton of the pigs has this many bones.
pub const BONES: usize = 15;

/// All models of an archive, in its order.
pub fn read_models(archive: &Archive) -> Result<Vec<Model>> {
    if archive.files.is_empty() || !archive.files.len().is_multiple_of(3) {
        return Err(Error::new(0, "an archive of models has three files for each"));
    }
    archive.files.chunks(3).map(|files| {
        let stem = |i: usize, ending: &str| {
            let (name, end) = files[i].name.rsplit_once('.')?;
            end.eq_ignore_ascii_case(ending).then_some(name)
        };
        match (stem(0, "VTX"), stem(1, "NO2"), stem(2, "FAC")) {
            (Some(name), Some(b), Some(c)) if name == b && name == c => {
                Model::read(name, files[0].bytes, files[1].bytes, files[2].bytes)
                    .map_err(|e| Error::new(e.at, format!("{name}: {}", e.what)))
            }
            _ => Err(Error::new(0, format!("{}, {}, {} are not one model", files[0].name, files[1].name, files[2].name))),
        }
    }).collect()
}

impl Model {
    pub fn read(name: &str, corners: &[u8], normals: &[u8], faces: &[u8]) -> Result<Self> {
        let mut c = Reader::new(corners);
        let mut n = Reader::new(normals);
        let mut list = Vec::new();
        while c.left() > 0 {
            let start = c.at();
            let place = [c.i16()?, c.i16()?, c.i16()?];
            let bone = c.u16()? as usize;
            if bone >= BONES {
                return Err(Error::new(start, format!("bone {bone}")));
            }
            let normal = [n.f32()?, n.f32()?, n.f32()?];
            // The fourth number repeats the bone.
            let again = n.f32()?;
            if again != bone as f32 {
                return Err(n.error(format!("normal {normal:?} for bone {again} at a corner of bone {bone}")));
            }
            list.push(Corner { place, bone, normal });
        }
        n.end()?;
        if list.is_empty() {
            return Err(c.error("no corners"));
        }
        let mut f = Reader::new(faces);
        // Four lists of faces without texture or light. No model of the game has any.
        f.zeros(16)?;
        let triangles = (0..f.u32()?).map(|_| triangle(&mut f, list.len())).collect::<Result<_>>()?;
        let quads = (0..f.u32()?).map(|_| quad(&mut f, list.len())).collect::<Result<_>>()?;
        f.end()?;
        Ok(Model { name: name.to_string(), corners: list, triangles, quads })
    }
}

fn triangle(f: &mut Reader, corner_count: usize) -> Result<Face<3>> {
    let texture_places = places(f)?;
    let corners = corners(f, corner_count)?;
    f.take(2)?; // left over from the tool that wrote the file
    face_end(f, texture_places, corners)
}

fn quad(f: &mut Reader, corner_count: usize) -> Result<Face<4>> {
    let texture_places = places(f)?;
    let corners = corners(f, corner_count)?;
    face_end(f, texture_places, corners)
}

fn places<const N: usize>(f: &mut Reader) -> Result<[(u8, u8); N]> {
    let mut places = [(0, 0); N];
    for place in &mut places {
        *place = (f.u8()?, f.u8()?);
    }
    Ok(places)
}

/// The numbers of the corners, then the same again for the normals.
fn corners<const N: usize>(f: &mut Reader, count: usize) -> Result<[usize; N]> {
    let start = f.at();
    let mut both = [[0; N]; 2];
    for corner in both.iter_mut().flatten() {
        *corner = f.u16()? as usize;
    }
    if both[0] != both[1] || both[0].iter().any(|&c| c >= count) {
        return Err(Error::new(start, format!("corners {both:?} of {count}")));
    }
    Ok(both[0])
}

fn face_end<const N: usize>(f: &mut Reader, texture_places: [(u8, u8); N], corners: [usize; N]) -> Result<Face<N>> {
    let texture = f.size()?;
    f.take(8)?; // filled in by the game when it loads the model
    Ok(Face { texture_places, corners, texture })
}

/// A bone of the pigs' skeleton (`pig.HIR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bone {
    /// The bone it hangs on. The first bone hangs on itself.
    pub parent: usize,
    pub place: [i16; 3],
}

pub fn read_skeleton(bytes: &[u8]) -> Result<[Bone; BONES]> {
    let mut r = Reader::new(bytes);
    let mut bones = [Bone { parent: 0, place: [0; 3] }; BONES];
    for (i, bone) in bones.iter_mut().enumerate() {
        let start = r.at();
        let parent = r.size()?;
        if parent > i || (parent == i && i > 0) {
            return Err(Error::new(start, format!("bone {i} hangs on {parent}")));
        }
        *bone = Bone { parent, place: [r.i16()?, r.i16()?, r.i16()?] };
        r.zeros(10)?;
    }
    r.end()?;
    Ok(bones)
}
