//! What the kind of land a map lies in does to the picture: its sky, its haze, what falls from the clouds, and the light.

use retro_wgpu::{AlphaTest, Blend, BlendEq, CompareFunction, DepthState, Face, Fog, FogMode, RenderState};

use super::textures::Sheet;

/// Colours in full light and without any, the same in all lands.
pub const LIGHT: [i32; 3] = [255, 219, 167];
pub const DARK: [i32; 3] = [43, 91, 168];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Falls {
    Snow,
    Rain,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Land {
    /// The archive with the four pictures of its sky.
    pub sky: &'static str,
    /// Where the haze begins and where nothing else is seen any more, and its colour.
    pub haze: [f32; 2],
    pub colour: [u8; 3],
    pub falls: Option<Falls>,
}

/// What the haze is measured in: the original gives its corners this part of their distance.
const HAZE_UNIT: i32 = 8;

impl Land {
    pub fn of(landscape: i32) -> Land {
        let land = |sky, from: i32, to: i32, colour| {
            Land { sky, haze: [from * HAZE_UNIT, to * HAZE_UNIT].map(|v| v as f32), colour, falls: None }
        };
        match landscape {
            0 => Land { falls: Some(Falls::Snow), ..land("chars/coldsky.mad", 238, 4524, [248, 248, 248]) },
            1 => land("chars/desert.mad", 238, 3571, [252, 192, 116]),
            2..=4 => land("chars/night1.mad", 238, 2749, [0, 0, 0]),
            5 => Land { falls: Some(Falls::Rain), ..land("chars/ominous.mad", 425, 2125, [143, 175, 205]) },
            7 => land("chars/sunrise.mad", 238, 4048, [229, 191, 128]),
            8 => land("chars/sunset.mad", 238, 4048, [255, 208, 159]),
            9 => land("chars/toy.mad", 238, 4048, [192, 255, 255]),
            10 => land("chars/space.mad", 238, 2749, [0, 0, 0]),
            _ => land("chars/sunny.mad", 238, 4048, [208, 215, 224]),
        }
    }

    /// The haze goes away from the eye when the map is seen from above. `lit` is how much of the sky is left, up to 255.
    pub fn haze_at(&self, lit: f32) -> [f32; 2] {
        const CLEARS: i32 = 30 * HAZE_UNIT;
        self.haze.map(|v| v + (255.0 - lit) * CLEARS as f32)
    }
}

pub fn in_parts(colour: [u8; 3]) -> [f32; 4] {
    let [red, green, blue] = colour.map(|part| f32::from(part) / 255.0);
    [red, green, blue, 1.0]
}

pub fn fog([start, end]: [f32; 2], colour: [u8; 3]) -> Fog {
    Fog { mode: FogMode::Linear { start, end }, color: in_parts(colour) }
}

/// How the original draws nearly everything: only faces whose corners go round with the clock, and nothing of a point that is
/// next to invisible.
pub fn solid(sheet: &Sheet, fog: Fog) -> RenderState {
    RenderState {
        blend: Some(Blend::ALPHA),
        cull: Some(Face::Front),
        alpha_test: AlphaTest { compare: CompareFunction::GreaterEqual, reference: FAINTEST / 255.0 },
        fog,
        ..RenderState::default()
    }
    .with_texture(sheet.texture, sheet.sampler)
}

pub const FAINTEST: f32 = 8.0;

/// Light that is added to what is there. It hides behind things but hides nothing itself. The original lets it, but goes from far to
/// near, so that hardly anything is lost by it.
pub fn glowing(sheet: &Sheet, fog: Fog) -> RenderState {
    RenderState {
        blend: Some(Blend::same(BlendEq::ADD)),
        cull: Some(Face::Front),
        depth: DepthState { compare: CompareFunction::LessEqual, write: false },
        fog,
        ..RenderState::default()
    }
    .with_texture(sheet.texture, sheet.sampler)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haze_clears_from_above() {
        let camp = Land::of(0);
        assert_eq!((camp.haze_at(255.0), camp.falls), ([1904.0, 36192.0], Some(Falls::Snow)));
        assert_eq!(camp.haze_at(0.0), [1904.0 + 61200.0, 36192.0 + 61200.0]);
        assert_eq!((Land::of(6).sky, Land::of(6).falls), ("chars/sunny.mad", None));
    }
}
