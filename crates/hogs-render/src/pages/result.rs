//! The page after a battle: how the squad came home, and the medals it has won.

use hogs_formats::Files;
use hogs_sim::war::{Fate, Name, Report};

use crate::hud::art::{Art, Face, Source, KEYS};
use crate::hud::list::{Layer, WHITE};
use crate::hud::text::{write_centred, Letters, Texts};

use super::help::Signs;
use super::medals::Medal;
use super::{sides, Brush, Drawing, Order, SIDES};

const FOLDER: &str = "language/tims/debrief";
/// Of whole and of battered pigs, then the grave.
const FACES: usize = 9;
/// By the number the battle gives the nations.
const UNIFORMS: [&str; 7] = ["unifeng", "unifusa", "uniffren", "unifgerm", "unifruss", "unifjap", "uniflard"];
const SIGNS: [&str; 7] = ["pcheavy", "pcsniper", "pcengine", "pcmedic", "pccmmndo", "pclegend", "pcpip1"];
const SECOND_STRIPE: &str = "pcpip2";

/// Pictures by their places on the sheet.
mod picture {
    use super::{FACES, KEYS, SIGNS, UNIFORMS};
    pub const PAGE: u16 = 0;
    pub const SIDES: u16 = PAGE + 1 + KEYS as u16;
    pub const FACE: u16 = SIDES + 1;
    pub const GRAVE: u16 = FACE + 2 * FACES as u16;
    pub const UNIFORM: u16 = GRAVE + 1;
    pub const SIGN: u16 = UNIFORM + UNIFORMS.len() as u16;
    /// Behind the signs stands the second stripe.
    pub const BUTTONS: u16 = SIGN + SIGNS.len() as u16 + 1;
}

/// Signs in the order of [`SIGNS`].
mod sign {
    pub const HEAVY: u16 = 0;
    pub const SPY: u16 = 1;
    pub const ENGINEER: u16 = 2;
    pub const MEDIC: u16 = 3;
    pub const COMMANDO: u16 = 4;
    pub const LEGEND: u16 = 5;
    pub const STRIPE: u16 = 6;
    pub const STRIPES: u16 = 7;
}

/// What shows a rank: the sign of its calling, and how far it has come in it.
fn signs(rank: i32) -> &'static [u16] {
    use sign::*;
    match rank {
        1 => &[HEAVY],
        2 => &[HEAVY, STRIPE],
        3 => &[HEAVY, STRIPES],
        4 => &[COMMANDO],
        5 => &[ENGINEER],
        6 => &[ENGINEER, STRIPE],
        7 => &[ENGINEER, STRIPES],
        8 => &[SPY],
        9 => &[SPY, STRIPE],
        10 => &[SPY, STRIPES],
        11 => &[MEDIC],
        12 => &[MEDIC, STRIPE],
        13 => &[MEDIC, STRIPES],
        14 | 15 => &[LEGEND],
        16 => &[LEGEND, LEGEND],
        _ => &[],
    }
}

pub struct ResultPage {
    pub art: Art,
    report: Report,
}

impl ResultPage {
    pub fn load(files: &dyn Files, report: &Report) -> Result<ResultPage, String> {
        let name = |stem: &str| format!("{FOLDER}/{stem}.bmp");
        let faces = ["facepc", "facepcw"].into_iter().flat_map(|kind| (1..=FACES).map(move |face| format!("{kind}{face}")));
        let small: Vec<String> = faces
            .chain(["r_i_p".to_string()])
            .chain(UNIFORMS.iter().chain(&SIGNS).chain([&SECOND_STRIPE]).map(|stem| stem.to_string()))
            .map(|stem| name(&stem))
            .collect();
        let page = name(if report.won { "pigbkpc1" } else { "pigbkpc2" });
        let sources: Vec<Source> = [Source::Board(&page)].into_iter().chain([SIDES]).chain(small.iter().map(|name| Source::Keyed(name))).chain([Source::Buttons]).collect();
        Ok(ResultPage { art: Art::of_page(files, &sources)?, report: report.clone() })
    }

    /// `signs`: of the pad, if its buttons are to be named and not the keys.
    pub fn draw(&self, texts: &Texts, signs: Option<Signs>, window: (u32, u32)) -> Drawing {
        const TITLE: [f32; 2] = [320.0, 5.0];
        let mut brush = Brush::new(&self.art, window, Order::Up);
        brush.put(picture::PAGE, [0.0; 2]);
        if let Some(signs) = signs {
            brush.buttons_for_keys(picture::PAGE, picture::BUTTONS, signs);
        }
        write(&mut brush, Face::Big, letters(&self.report.squad, texts), TITLE);
        for i in 0..self.report.rows.len() {
            self.draw_row(&mut brush, texts, i);
        }
        self.draw_words(&mut brush, texts);
        Drawing { sides: sides(&self.art, picture::SIDES, window), quads: brush.finish(), ..Drawing::default() }
    }

    /// What a press of the mouse means there: go on, or fight once more. Nothing: none of the two buttons.
    pub fn chosen_at([x, y]: [f32; 2]) -> Option<bool> {
        match x {
            _ if !(434.0..480.0).contains(&y) => None,
            110.0..355.0 => Some(true),
            365.0..615.0 => Some(false),
            _ => None,
        }
    }

    fn draw_row(&self, brush: &mut Brush, texts: &Texts, i: usize) {
        const FACE: [f32; 2] = [77.0, 74.0];
        const SIGN: [f32; 2] = [114.0, 73.0];
        const SIGN_WIDTH: f32 = 52.0;
        /// The middle of the signs and of the name.
        const MIDDLE: f32 = 215.0;
        const NAME_ABOVE: f32 = 24.0;
        let row = &self.report.rows[i];
        let y = |[first, each]: [f32; 2]| first + each * i as f32;
        let face = u16::from(row.face).min(FACES as u16 - 1);
        let face = match row.fate {
            Fate::Buried => None,
            Fate::Unhurt => Some(picture::FACE + face),
            Fate::Wounded => Some(picture::FACE + FACES as u16 + face),
        };
        match face {
            Some(face) => {
                let uniform = (self.report.nation as usize).min(UNIFORMS.len() - 1) as u16;
                brush.put(picture::UNIFORM + uniform, [86.0, y(FACE) - 4.0]);
                brush.put(face, [82.0, y(FACE) - 12.0]);
            }
            None => brush.put(picture::GRAVE, [94.0, y(FACE)]),
        }
        let signs = signs(row.rank);
        for (k, &sign) in signs.iter().enumerate() {
            // Two of them lie half over each other.
            let left = if signs.len() == 1 { SIGN_WIDTH / 2.0 } else { SIGN_WIDTH * (3.0 - 2.0 * k as f32) / 4.0 };
            brush.put(picture::SIGN + sign, [MIDDLE - left, y(SIGN)]);
        }
        write(brush, Face::Small, letters(&row.name, texts), [MIDDLE, y(SIGN) - NAME_ABOVE]);
    }

    fn draw_words(&self, brush: &mut Brush, texts: &Texts) {
        const RESULT: i32 = 187;
        const FAILED: i32 = 188;
        const DONE: i32 = 190;
        const ALL_HOME: i32 = 191;
        const NONE: i32 = 96;
        const SPECIAL: i32 = 192;
        const X: f32 = 456.0;
        let mut line = |text: i32, y: f32| write(brush, Face::Small, texts.get(text).to_vec(), [X, y]);
        line(RESULT, 84.0);
        if !self.report.won {
            return line(FAILED, 226.0);
        }
        line(DONE, 140.0);
        line(ALL_HOME, 225.0);
        if !self.report.all_are_home {
            line(NONE, 260.0);
        }
        if !self.report.medals.is_empty() {
            line(SPECIAL, 305.0);
        }
    }

    /// The medals beside the words: one for the mission, one if all came home, and those that could be found, fainter if they were not.
    pub fn medals(&self) -> Vec<Medal> {
        const X: f32 = 1950.0;
        const FAR: f32 = 7000.0;
        const EACH: i32 = 750;
        const FAINT: f32 = 100.0;
        const FULL: f32 = 255.0;
        if !self.report.won {
            return Vec::new();
        }
        let mut medals = vec![Medal { place: [X, 700.0, FAR], solid: FULL }];
        if self.report.all_are_home {
            medals.push(Medal { place: [X, -500.0, FAR], solid: FULL });
        }
        let first = X + ((1 - self.report.medals.len() as i32) * EACH / 2) as f32;
        medals.extend(self.report.medals.iter().enumerate().map(|(i, &is_found)| Medal {
            place: [first + i as f32 * EACH as f32, -1700.0, FAR],
            solid: if is_found { FULL } else { FAINT },
        }));
        medals
    }
}

pub(crate) fn letters(name: &Name, texts: &Texts) -> Letters {
    name.letters(|number| texts.of_menus(number))
}

pub(super) fn write(brush: &mut Brush, face: Face, words: Letters, at: [f32; 2]) {
    write_centred(&mut brush.painter, face, &vec![(WHITE, words)], at, Layer::Front);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::art::Picture;
    use hogs_sim::war::Row;

    fn page(won: bool, medals: Vec<bool>) -> ResultPage {
        let row = |fate, rank| Row { fate, face: 2, rank, name: Name::Text(0) };
        let rows = vec![row(Fate::Unhurt, 0), row(Fate::Wounded, 1), row(Fate::Buried, 7)];
        let report = Report { won, nation: 3, squad: Name::Text(0), rows, medals, all_are_home: true, points: 0 };
        let sizes: Vec<_> = (0..=picture::SIGN + sign::STRIPES).map(|i| (Picture::Page(i), 52, 24)).collect();
        ResultPage { art: Art::for_tests(&sizes), report }
    }

    #[test]
    fn a_row_has_uniform_face_and_signs() {
        let page = page(true, Vec::new());
        let drawing = page.draw(&Texts::default(), None, (640, 480));
        let at: Vec<[f32; 2]> = drawing.quads.iter().map(|quad| quad.corners[0].at).collect();
        assert_eq!(at, [[0.0, 0.0], [86.0, 73.0], [82.0, 65.0], [86.0, 147.0], [82.0, 139.0], [189.0, 187.0], [94.0, 225.0], [176.0, 260.0], [202.0, 260.0]]);
        let place = |picture| page.art.place(Picture::Page(picture)).map(|[x, y, ..]| [x as f32, y as f32]).unwrap();
        assert_eq!(drawing.quads[1].corners[0].from, place(picture::UNIFORM + 3));
        assert_eq!(drawing.quads[4].corners[0].from, place(picture::FACE + 9 + 2));
        assert_eq!(drawing.quads[6].corners[0].from, place(picture::GRAVE));
    }

    #[test]
    fn medals_stand_in_a_row() {
        assert!(page(false, vec![true]).medals().is_empty());
        let medals = page(true, vec![true, false]).medals();
        let places: Vec<f32> = medals.iter().map(|medal| medal.place[0]).collect();
        assert_eq!(places, [1950.0, 1950.0, 1575.0, 2325.0]);
        assert_eq!((medals[2].solid, medals[3].solid), (255.0, 100.0));
    }
}
