//! The map of the war, before every mission: whose land is whose, where the next battle is, and that part of the map from near by.

use hogs_formats::Files;
use hogs_sim::war::MISSIONS;

use crate::hud::art::{Art, Source};
use crate::hud::list::{opaque, Colour, Quad, WHITE};

use super::{sides, Brush, Drawing, Order, SIDES};

/// By the number the battle gives the nations.
pub(super) const COLOURS: [[u8; 3]; 7] = [[39, 170, 105], [143, 172, 212], [110, 125, 195], [130, 130, 130], [214, 123, 133], [205, 187, 98], [158, 46, 158]];
const WORDS: Colour = [250, 240, 235, 255];

/// Where the land of each mission lies on the map.
const LANDS: [[i32; 2]; MISSIONS] = [
    [92, 159], [140, 256], [99, 233], [155, 183], [136, 113], [239, 166], [248, 110], [210, 189], [196, 113], [266, 165], [267, 256], [242, 242], [198, 285],
    [217, 326], [241, 265], [370, 185], [302, 198], [309, 159], [312, 109], [345, 94], [446, 169], [426, 254], [410, 168], [406, 215], [498, 189],
];
/// And its flag on the map of its region.
const FLAGS: [[i32; 2]; MISSIONS] = [
    [88, 159], [154, 310], [70, 270], [175, 231], [135, 123], [153, 239], [177, 105], [93, 279], [77, 159], [207, 244], [203, 128], [155, 55], [69, 168],
    [104, 219], [145, 147], [156, 199], [85, 225], [54, 167], [103, 83], [171, 119], [123, 99], [89, 253], [56, 71], [63, 169], [72, 92],
];
/// The names on the map.
const NAMES: [[i32; 2]; 6] = [[129, 230], [209, 170], [226, 284], [320, 148], [414, 209], [476, 173]];

/// A part of the map from near by: its file, where that is laid, how large it is, and which missions are in it, counted from 0.
struct Region {
    file: &'static str,
    at: [i32; 2],
    size: [i32; 2],
    missions: std::ops::Range<usize>,
}

static REGIONS: [Region; 6] = [
    Region { file: "hogphy", at: [226, 81], size: [250, 322], missions: 0..5 },
    Region { file: "sauphy", at: [321, 84], size: [250, 319], missions: 5..10 },
    Region { file: "trophy", at: [330, 193], size: [250, 250], missions: 10..15 },
    Region { file: "belphy", at: [10, 99], size: [294, 291], missions: 15..20 },
    Region { file: "arsphy", at: [481, 86], size: [150, 326], missions: 20..24 },
    Region { file: "iosphy", at: [334, 160], size: [150, 150], missions: 24..25 },
];

/// Pictures by their places on the sheet.
mod picture {
    pub const MAP: u16 = 0;
    pub const SIDES: u16 = 1;
    pub const LAND: u16 = 2;
    pub const ARROWS: [u16; 4] = [LAND + 25, LAND + 26, LAND + 27, LAND + 28];
    pub const FLAG: u16 = LAND + 29;
    pub const POLE: u16 = LAND + 30;
    pub const NAME: u16 = LAND + 31;
    pub const REGION: u16 = NAME + 6;
}

/// One step of what moves.
const TICK: u32 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The land of the next mission flickers.
    Flickers,
    /// It grows until it is the map of its region.
    Grows,
    /// The flags come up one after the other, then arrows point to the one that is meant.
    Flags,
}

impl Part {
    /// In milliseconds. The middle one cannot be cut short.
    const fn lasts(self) -> u32 {
        match self {
            Part::Flickers => 2000,
            Part::Grows => GROWTH.len() as u32 * TICK,
            Part::Flags => 10_000,
        }
    }
}

/// How far the land has grown, of 100.
const GROWTH: [i32; 32] =
    [0, 1, 2, 3, 5, 7, 9, 11, 14, 17, 20, 23, 27, 31, 35, 39, 44, 49, 54, 59, 65, 71, 77, 83, 90, 97, 100, 100, 100, 100, 100, 100];

pub struct WarMap {
    pub art: Art,
    /// The mission that comes, counted from 0, and who holds the land of each.
    mission: usize,
    holders: [i32; MISSIONS],
    own: i32,
    /// The last name stands more to the left in German, where it is longer and would run over the edge of the map. The shipped game
    /// means to do so, but does not where its installation names another language.
    is_german: bool,
    part: Part,
    /// When the part has begun.
    since: u32,
}

fn colour_of(nation: i32) -> [u8; 3] {
    usize::try_from(nation).ok().and_then(|nation| COLOURS.get(nation)).copied().unwrap_or(COLOURS[COLOURS.len() - 1])
}

fn whole([x, y]: [i32; 2]) -> [f32; 2] {
    [x as f32, y as f32]
}

/// A part of the way from one number to the other, cut off.
fn between(from: i32, to: i32, part: f32) -> f32 {
    (((to - from) as f32 * part) as i32 + from) as f32
}

impl WarMap {
    /// `place` in the campaign, 1 to 25; `holders` and `own` as the battle counts the nations.
    pub fn load(files: &dyn Files, place: usize, holders: [i32; MISSIONS], own: i32, is_german: bool, is_tidy: bool) -> Result<WarMap, String> {
        const FOLDER: &str = "language/tims/pigmap";
        let mission = place.clamp(1, MISSIONS) - 1;
        let region = format!("{FOLDER}/{}.mad", region_of(mission).file);
        let [map, lands, names] = ["bigmap.bmp", "pmaptims.mad", "langtims.mad"].map(|name| format!("{FOLDER}/{name}"));
        let mut art = Art::of_page(files, &[Source::Whole(&map), SIDES, Source::Lands(&lands, &LANDS), Source::Light(&names), Source::Relief(&region)])?;
        // Only what is drawn in a size of its own.
        if !is_tidy {
            art.soft_pictures = vec![picture::REGION, picture::FLAG, picture::POLE];
        }
        Ok(WarMap { art, mission, holders, own, is_german, part: Part::Flickers, since: 0 })
    }

    /// Goes on with the next part when it is time. `true`: the page is over.
    pub fn step(&mut self, milliseconds: u32) -> bool {
        while milliseconds.saturating_sub(self.since) >= self.part.lasts() {
            let since = self.since + self.part.lasts();
            if !self.next(since) {
                return true;
            }
        }
        false
    }

    /// Any key was pressed. `true`: the page is over.
    pub fn press(&mut self, milliseconds: u32) -> bool {
        self.part != Part::Grows && !self.next(milliseconds)
    }

    fn next(&mut self, since: u32) -> bool {
        self.part = match self.part {
            Part::Flickers => Part::Grows,
            Part::Grows => Part::Flags,
            Part::Flags => return false,
        };
        self.since = since;
        true
    }

    pub fn draw(&self, milliseconds: u32, window: (u32, u32)) -> Drawing {
        let since = milliseconds.saturating_sub(self.since);
        let ticks = since.saturating_sub(1) / TICK;
        let flickers = self.part == Part::Flickers && milliseconds & 16 != 0;
        let mut map = Brush::new(&self.art, window, Order::Up);
        map.put(picture::MAP, [0.0; 2]);
        let mut over = Brush::new(&self.art, window, Order::Up);
        match self.part {
            Part::Flickers => {}
            Part::Grows => self.draw_growth(&mut over, GROWTH[(ticks as usize).min(GROWTH.len() - 1)]),
            Part::Flags => {
                self.draw_growth(&mut over, 100);
                self.draw_flags(&mut over, ticks);
            }
        }
        Drawing { sides: sides(&self.art, picture::SIDES, window), quads: map.finish(), light: self.lands(window, flickers), over: over.finish(), ..Drawing::default() }
    }

    /// The lands are holes in the map, and get their colours as light.
    fn lands(&self, window: (u32, u32), flickers: bool) -> Vec<Quad> {
        const MORE_LEFT: i32 = 20;
        let mut brush = Brush::new(&self.art, window, Order::Up);
        for (i, at) in LANDS.into_iter().enumerate() {
            let colour = if flickers && i == self.mission { WHITE } else { opaque(colour_of(self.holders[i])) };
            brush.tinted(picture::LAND + i as u16, whole(at), colour);
        }
        for (i, [x, y]) in NAMES.into_iter().enumerate() {
            let x = if self.is_german && i == NAMES.len() - 1 { x - MORE_LEFT } else { x };
            brush.tinted(picture::NAME + i as u16, whole([x, y]), WORDS);
        }
        brush.finish()
    }

    /// The land on its way to its region, with a shadow that stays behind.
    fn draw_growth(&self, brush: &mut Brush, hundredths: i32) {
        const SHADOW_BEHIND: f32 = 0.75;
        const DARK: f32 = 64.0;
        let region = region_of(self.mission);
        let land = picture::LAND + self.mission as u16;
        let (from, size) = (LANDS[self.mission], brush.size(land).map(|side| side as i32));
        let place = |part: f32| {
            [between(from[0], region.at[0], part), between(from[1], region.at[1], part), between(size[0], region.size[0], part), between(size[1], region.size[1], part)]
        };
        let part = hundredths as f32 * 0.01;
        brush.plain(place(part * SHADOW_BEHIND), [0, 0, 0, (part * DARK) as u8]);
        let shown = (part * 255.0) as u8;
        let [red, green, blue] = colour_of(self.holders[self.mission]);
        brush.stretched(land, place(part), [red, green, blue, 255 - shown]);
        brush.stretched(picture::REGION, place(part), [255, 255, 255, shown]);
    }

    fn draw_flags(&self, brush: &mut Brush, ticks: u32) {
        /// Each flag comes so many steps after the one before.
        const EACH: usize = 3;
        let region = region_of(self.mission);
        let count = ((ticks as usize + 1) / EACH).min(region.missions.len());
        let place = |mission: usize| [0, 1].map(|i| region.at[i] + FLAGS[mission][i]);
        for mission in region.missions.clone().take(count) {
            let [x, y] = place(mission);
            let [x, y] = whole([x - 8, y - 62]);
            brush.stretched(picture::FLAG, [x, y, 40.0, 32.0], opaque(colour_of(self.holders[mission])));
            brush.stretched(picture::POLE, [x, y, 8.0, 62.0], WHITE);
        }
        if count == region.missions.len() {
            let [x, y] = place(self.mission);
            let far = swing(ticks);
            let places = [[x - far + 16, y - 45], [x + far - 64, y - 45], [x - 18, y + far - 91], [x - 18, y - far - 11]];
            for (arrow, at) in picture::ARROWS.into_iter().zip(places) {
                brush.tinted(arrow, whole(at), opaque(colour_of(self.own)));
            }
        }
    }
}

fn region_of(mission: usize) -> &'static Region {
    REGIONS.iter().find(|region| region.missions.contains(&mission)).unwrap_or(&REGIONS[REGIONS.len() - 1])
}

/// How far the arrows are from the flag: there and back in ten steps.
fn swing(ticks: u32) -> i32 {
    const FAR: [i32; 6] = [0, 1, 2, 4, 7, 12];
    let step = ticks as usize % 10;
    FAR[if step > 5 { 10 - step } else { step }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::art::Picture;

    fn map(place: usize) -> WarMap {
        let sizes: Vec<_> = (0..=picture::REGION).map(|i| (Picture::Page(i), 20 + usize::from(i), 30)).chain([(Picture::Plain, 4, 4)]).collect();
        let mut holders = [2; MISSIONS];
        holders[3] = 5;
        WarMap { art: Art::for_tests(&sizes), mission: place - 1, holders, own: 1, is_german: true, part: Part::Flickers, since: 0 }
    }

    #[test]
    fn regions_hold_all_missions() {
        let mut next = 0;
        for region in &REGIONS {
            assert_eq!(region.missions.start, next);
            next = region.missions.end;
        }
        assert_eq!(next, MISSIONS);
        assert_eq!((region_of(23).file, region_of(24).file), ("arsphy", "iosphy"));
    }

    #[test]
    fn the_parts_follow_each_other() {
        let mut map = map(4);
        assert!(!map.step(1999) && map.part == Part::Flickers);
        assert!(!map.press(500) && map.part == Part::Grows);
        assert!(!map.press(600) && map.part == Part::Grows, "cannot be cut short");
        assert!(!map.step(500 + 1600) && (map.part, map.since) == (Part::Flags, 2100));
        assert!(!map.step(12_099) && map.step(12_100));
        assert!(map.press(3000));
    }

    #[test]
    fn colours_and_the_german_name() {
        let map = map(4);
        let light = map.draw(0, (640, 480)).light;
        assert_eq!((light[3].corners[0].colour, light[4].corners[0].colour), ([205, 187, 98, 255], [110, 125, 195, 255]));
        assert_eq!(light[30].corners[0].at, [456.0, 173.0]);
        assert_eq!(map.draw(16, (640, 480)).light[3].corners[0].colour, WHITE);
    }

    #[test]
    fn a_land_grows_into_its_region() {
        let mut map = map(4);
        map.press(0);
        let start = map.draw(0, (640, 480)).over;
        assert_eq!((start[1].corners[0].at, start[1].corners[0].colour), ([155.0, 183.0], [205, 187, 98, 255]));
        let end = map.draw(1599, (640, 480)).over;
        assert_eq!((end[2].corners[0].at, end[2].corners[2].at, end[2].corners[0].colour), ([226.0, 81.0], [476.0, 403.0], WHITE));
        assert_eq!(end[1].corners[0].colour[3], 0);
    }

    #[test]
    fn flags_then_arrows() {
        let mut map = map(4);
        (map.part, map.since) = (Part::Flags, 0);
        let count = |ms: u32| map.draw(ms, (640, 480)).over.len() - 3;
        assert_eq!([0, 101, 251, 551].map(count), [0, 2, 4, 8]);
        assert_eq!(count(701), 10 + 4);
        assert_eq!([0, 1, 5, 6, 9, 10].map(swing), [0, 1, 12, 7, 1, 0]);
    }
}
