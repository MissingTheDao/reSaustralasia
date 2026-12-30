//! The game's little pictures, coloured as the land asks for it and put together on larger sheets, so that a whole model or the
//! whole ground is one draw.

use hogs_formats::archive::Archive;
use hogs_formats::texture::Texture;
use hogs_formats::Files;
use retro_wgpu::{Address, Filter, Gpu, Renderer, Sampler, TexFormat, TextureId};

/// How the sheets are looked at. The original blends neighbouring points and has no smaller copies for what is far away.
pub const SAMPLER: Sampler =
    Sampler { min: Filter::Linear, mag: Filter::Linear, mip: None, address_u: Address::Clamp, address_v: Address::Clamp, anisotropy: 1 };

/// What a mission does to the colours of its ground, its things and its pigs, but not to its sky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wash {
    /// So many steps towards grey, of 32; 5 is all the way.
    grey: i32,
    /// Added to each part of a colour, on top of what all missions add.
    lighter: i32,
    /// So much out of a hundred is replaced by a tint of the same brightness.
    tinted: i32,
    /// Red, green and blue of it.
    tint: [i32; 3],
    under_lamps: bool,
}

impl Wash {
    /// The version for the PC makes everything lighter and every tint stronger. Under the lamps of the other one nothing is.
    pub fn under_lamps(self) -> Wash {
        Wash { under_lamps: true, ..self }
    }

    pub fn of_mission(mission: i32) -> Wash {
        let wash = |grey, lighter, tinted, tint| Wash { grey, lighter, tinted, tint, under_lamps: false };
        match mission {
            0 | 9 | 15 | 21 | 25 | 30 | 33 | 35 | 38 | 44 | 45 => wash(0, 0, 15, [0, 25, 0]),
            1 | 12 | 19 | 24 | 39 => wash(0, 2, 0, [0; 3]),
            2 => wash(0, 1, 0, [0; 3]),
            3 | 6 | 7 | 14 | 17 | 22 | 26 | 47 | 48 | 52 => wash(0, -2, 10, [25, 0, 0]),
            8 | 34 => wash(2, 0, 25, [11, 5, 0]),
            10 | 13 | 18 | 20 | 23 | 29 | 36 | 46 | 49 => wash(0, -2, 0, [0; 3]),
            16 | 32 | 37 | 42 | 43 => wash(2, 3, 60, [3, 3, 13]),
            _ => Wash::default(),
        }
    }

    /// A colour of 0 is no colour and stays so; no other becomes 0.
    fn dye(&self, colour: u16) -> u16 {
        let (usual_lighter, usual_tint) = if self.under_lamps { (0, 0) } else { (3, 8) };
        const ALL_GREY: i32 = 5;
        if colour == 0 {
            return 0;
        }
        let split = |colour: u16| [0, 5, 10].map(|shift| i32::from(colour >> shift & 0x1f));
        let join = |parts: [i32; 3]| {
            let [red, green, blue] = if parts == [0; 3] { [1, 0, 0] } else { parts };
            (blue << 10 | green << 5 | red) as u16
        };
        let mean = |parts: [i32; 3]| parts.iter().sum::<i32>() / 3;
        let mut parts = split(colour);
        if self.grey != 0 {
            let mean = mean(parts);
            parts = parts.map(|part| if self.grey == ALL_GREY { mean } else { part + (mean - part).clamp(-self.grey, self.grey) });
            parts = split(join(parts));
        }
        parts = parts.map(|part| (part + usual_lighter + self.lighter).clamp(0, 0x1f));
        parts = split(join(parts));
        if self.tinted > 0 {
            let mean = mean(parts);
            for (part, tint) in parts.iter_mut().zip(self.tint) {
                let tint = ((tint + usual_tint) * mean >> 4).min(0x1f);
                *part = (tint * self.tinted + (100 - self.tinted) * *part) / 100;
            }
        }
        join(parts) | colour & Holes::THROUGH
    }

    /// Colours of things and pigs. Only the first sixteen are touched, also where there are 256: a fault of the original.
    pub fn on_things(&self, texture: &mut Texture) {
        let touched = if self.under_lamps { texture.colours.len() } else { 16 };
        for colour in texture.colours.iter_mut().take(touched) {
            *colour = self.dye(*colour);
        }
    }

    pub fn on_ground(&self, texture: &mut Texture) {
        for colour in &mut texture.colours {
            *colour = self.dye(*colour);
        }
    }
}

/// Where a picture of the ground lets the sea through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holes {
    None,
    Some,
    /// Nothing of it is drawn.
    All,
}

impl Holes {
    /// The bit of a colour that lets something through.
    const THROUGH: u16 = 0x8000;

    pub fn of(texture: &Texture) -> Holes {
        let mut real = texture.colours.iter().filter(|&&colour| colour != 0);
        if real.clone().all(|colour| colour & Holes::THROUGH != 0) {
            Holes::All
        } else if real.any(|colour| colour & Holes::THROUGH != 0) {
            Holes::Some
        } else {
            Holes::None
        }
    }
}

fn in_bytes(colour: u16) -> [u8; 3] {
    [0, 5, 10].map(|shift| {
        let part = (colour >> shift & 0x1f) as u8;
        part << 3 | part >> 2
    })
}

/// Red, green, blue and how solid it is, point by point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Points {
    pub size: [usize; 2],
    pub points: Vec<[u8; 4]>,
    /// Some point of it is not there.
    pub has_gaps: bool,
}

impl Points {
    /// A picture of a thing: a point without colour is not there.
    pub fn of_thing(texture: &Texture) -> Points {
        let colour = |&i: &u8| texture.colours[usize::from(i)];
        let has_gaps = texture.pixels.iter().any(|i| colour(i) == 0);
        let point = |i: &u8| {
            let colour = colour(i);
            if has_gaps && colour & !Holes::THROUGH == 0 {
                return [0; 4];
            }
            let [red, green, blue] = in_bytes(colour);
            [red, green, blue, 255]
        };
        Points { size: [texture.width, texture.height], points: texture.pixels.iter().map(point).collect(), has_gaps }
    }

    /// A picture of the ground: where the sea may shine through, black is a hole, too. Everywhere else black is black.
    pub fn of_ground(texture: &Texture) -> Points {
        let has_gaps = Holes::of(texture) == Holes::Some;
        let point = |i: &u8| {
            let colour = texture.colours[usize::from(*i)];
            if has_gaps && (colour == 0 || colour & Holes::THROUGH != 0) {
                return [0; 4];
            }
            let [red, green, blue] = in_bytes(colour);
            [red, green, blue, 255]
        };
        Points { size: [texture.width, texture.height], points: texture.pixels.iter().map(point).collect(), has_gaps }
    }

    pub fn white() -> Points {
        Points { size: [1, 1], points: vec![[255; 4]], has_gaps: false }
    }
}

/// Where a picture lies on its sheet, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub at: [usize; 2],
    pub size: [usize; 2],
    pub has_gaps: bool,
}

/// Which place every picture gets, and how high the sheet becomes. They stand in rows, each with a rim that repeats its edge.
fn arrange(sizes: &[[usize; 2]], width: usize) -> (Vec<[usize; 2]>, usize) {
    const RIM: usize = 1;
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(sizes[i][1]));
    let mut places = vec![[0; 2]; sizes.len()];
    let (mut x, mut y, mut row) = (0, 0, 0);
    for i in order {
        let [w, h] = sizes[i].map(|side| side + 2 * RIM);
        if x + w > width {
            (x, y, row) = (0, y + row, 0);
        }
        places[i] = [x + RIM, y + RIM];
        x += w;
        row = row.max(h);
    }
    (places, (y + row).max(1))
}

#[derive(Debug)]
pub struct Sheet {
    pub texture: TextureId,
    pub spots: Vec<Spot>,
    /// How it is looked at.
    pub sampler: Sampler,
    size: [usize; 2],
}

impl Sheet {
    const WIDTH: usize = 1024;

    pub fn new(gpu: &Gpu, renderer: &mut Renderer, pictures: &[Points]) -> Result<Sheet, String> {
        let sizes: Vec<[usize; 2]> = pictures.iter().map(|picture| picture.size).collect();
        if sizes.iter().any(|&[w, h]| w == 0 || h == 0 || w + 2 > Sheet::WIDTH) {
            return Err("a picture that fits on no sheet".into());
        }
        let (places, height) = arrange(&sizes, Sheet::WIDTH);
        let mut bytes = vec![0; Sheet::WIDTH * height * 4];
        for (picture, &[left, top]) in pictures.iter().zip(&places) {
            let [w, h] = picture.size;
            for y in 0..h + 2 {
                for x in 0..w + 2 {
                    let from = y.saturating_sub(1).min(h - 1) * w + x.saturating_sub(1).min(w - 1);
                    let to = ((top + y - 1) * Sheet::WIDTH + left + x - 1) * 4;
                    bytes[to..to + 4].copy_from_slice(&picture.points[from]);
                }
            }
        }
        let texture = renderer.upload_texture(gpu, Sheet::WIDTH as u32, height as u32, TexFormat::Rgba8, &[&bytes], None, false)?;
        let spots = pictures.iter().zip(places).map(|(picture, at)| Spot { at, size: picture.size, has_gaps: picture.has_gaps }).collect();
        Ok(Sheet { texture, spots, sampler: SAMPLER, size: [Sheet::WIDTH, height] })
    }

    /// Gives back what lies on the graphics card.
    pub fn close(self, renderer: &mut Renderer) {
        renderer.destroy_texture(self.texture);
    }

    /// The middle of a point of a picture, as a part of the sheet.
    pub fn point(&self, spot: Spot, [column, row]: [f32; 2]) -> [f32; 2] {
        [(spot.at[0] as f32 + column + 0.5) / self.size[0] as f32, (spot.at[1] as f32 + row + 0.5) / self.size[1] as f32]
    }

    /// The middles of the first and the last point of a picture.
    pub fn ends(&self, spot: Spot) -> [[f32; 2]; 2] {
        [self.point(spot, [0.0; 2]), self.point(spot, spot.size.map(|side| (side - 1) as f32))]
    }

    /// How far it is from one picture to another of the same size.
    pub fn way(&self, from: Spot, to: Spot) -> [f32; 2] {
        [0, 1].map(|i| (to.at[i] as f32 - from.at[i] as f32) / self.size[i] as f32)
    }
}

pub fn read_texture(files: &dyn Files, name: &str) -> Result<Texture, String> {
    Texture::read(&files.read(name)?).map_err(|e| format!("{name}: {e}"))
}

/// All pictures of an archive, in its order.
pub fn read_textures(files: &dyn Files, name: &str) -> Result<Vec<Texture>, String> {
    let bytes = files.read(name)?;
    let archive = Archive::read(&bytes).map_err(|e| format!("{name}: {e}"))?;
    archive.files.iter().map(|file| Texture::read(file.bytes).map_err(|e| format!("{name}, {}: {e}", file.name))).collect()
}

/// The pictures of things, coloured for a mission.
pub fn read_things(files: &dyn Files, name: &str, wash: &Wash) -> Result<Vec<Points>, String> {
    let mut textures = read_textures(files, name)?;
    textures.iter_mut().for_each(|texture| wash.on_things(texture));
    Ok(textures.iter().map(Points::of_thing).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(colours: Vec<u16>, pixels: Vec<u8>) -> Texture {
        Texture { width: pixels.len(), height: 1, place: (0, 0), colours_place: (0, 0), pixels, colours }
    }

    #[test]
    fn a_wash_keeps_what_is_no_colour() {
        let plain = Wash::default();
        assert_eq!(plain.dye(0), 0);
        assert_eq!(plain.dye(1), 3 << 10 | 3 << 5 | 4, "all missions make everything lighter");
        assert_eq!(plain.dye(0xffff), 0xffff);
        let green = Wash::of_mission(25);
        // The mean is 13: the tint is 6, 26, 6, and 15 of 100 parts of it come in.
        assert_eq!(green.dye(10 << 10 | 10 << 5 | 10), 11 << 10 | 14 << 5 | 11);
        assert_eq!(Wash::of_mission(10).dye(5), 1 << 10 | 1 << 5 | 6);
    }

    #[test]
    fn grey_comes_in_steps() {
        let wash = Wash { grey: 2, lighter: -3, ..Wash::default() };
        assert_eq!(wash.dye(9 << 10 | 3 << 5 | 6), 7 << 10 | 5 << 5 | 6);
        assert_eq!(Wash { grey: 5, ..wash }.dye(9 << 10 | 3 << 5 | 6), 6 << 10 | 6 << 5 | 6);
    }

    #[test]
    fn holes_and_gaps() {
        let land = texture(vec![0, 5, 6], vec![0, 1, 2]);
        let shore = texture(vec![0, 5, 0x8006], vec![0, 1, 2]);
        let sea = texture(vec![0, 0x8005, 0x8006], vec![0, 1, 2]);
        assert_eq!([&land, &shore, &sea].map(Holes::of), [Holes::None, Holes::Some, Holes::All]);
        let solid = |points: Points| points.points.iter().map(|point| point[3]).collect::<Vec<_>>();
        assert_eq!(solid(Points::of_ground(&land)), [255; 3]);
        assert_eq!(solid(Points::of_ground(&shore)), [0, 255, 0]);
        assert_eq!(solid(Points::of_thing(&shore)), [0, 255, 255]);
        assert!(Points::of_thing(&land).has_gaps && !Points::of_thing(&texture(vec![0, 5], vec![1, 1])).has_gaps);
    }

    #[test]
    fn pictures_do_not_lie_on_each_other() {
        let sizes = [[30, 5], [8, 60], [40, 40], [62, 1], [1, 1]];
        let (places, height) = arrange(&sizes, 64);
        for (i, (a, [w, h])) in places.iter().zip(sizes).enumerate() {
            assert!(a[0] >= 1 && a[1] >= 1 && a[0] + w < 64 && a[1] + h < height + 1);
            for (b, [bw, bh]) in places.iter().zip(sizes).skip(i + 1) {
                let apart = a[0] + w < b[0] || b[0] + bw < a[0] || a[1] + h < b[1] || b[1] + bh < a[1];
                assert!(apart, "{a:?} and {b:?}");
            }
        }
    }
}
