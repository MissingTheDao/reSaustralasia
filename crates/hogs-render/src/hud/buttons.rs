//! Pictures of the buttons of pads. The game has those of the first PlayStation among its small letters: four signs on a grey disc, and
//! names on a grey key. Pads with other names get these on the same disc and key.

use super::art::Image;

/// A button as it looks on a pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Cross,
    Circle,
    Square,
    Triangle,
    GreenA,
    RedB,
    BlueX,
    YellowY,
    PlainA,
    PlainB,
    PlainX,
    PlainY,
    /// Half a pair, held sideways.
    ToTheLeft,
    ToTheRight,
    Upwards,
    Downwards,
    /// One of four, by its place.
    Lowest,
    Rightmost,
    Leftmost,
    Highest,
    /// The small one in the middle on the left.
    Minus,
    Back,
    View,
    Select,
    Share,
    Create,
    /// Those at the edge above: as the first pad for the PlayStation has them, then as others name them.
    L1,
    L2,
    R1,
    R2,
    Lb,
    Lt,
    Rb,
    Rt,
    L,
    R,
    Zl,
    Zr,
    Z,
    Sl,
    Sr,
}

/// Kinds of pads that name their buttons differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pad {
    Xbox360,
    XboxOne,
    /// The first three.
    PlayStation,
    PlayStation4,
    PlayStation5,
    Switch,
    SwitchLeft,
    SwitchRight,
    GameCube,
    /// The first one of Valve, with coloured letters.
    Steam,
    /// Those after it, and the Steam Deck.
    SteamDeck,
    /// Nobody knows what is written on it.
    Other,
}

impl Pad {
    pub const ALL: [Pad; 12] = [
        Pad::Xbox360, Pad::XboxOne, Pad::PlayStation, Pad::PlayStation4, Pad::PlayStation5, Pad::Switch, Pad::SwitchLeft, Pad::SwitchRight,
        Pad::GameCube, Pad::Steam, Pad::SteamDeck, Pad::Other,
    ];

    /// The four on the right by their places: below, right, left, above.
    pub fn four(self) -> [Button; 4] {
        use Button::*;
        match self {
            Pad::Xbox360 | Pad::XboxOne | Pad::Steam => [GreenA, RedB, BlueX, YellowY],
            Pad::PlayStation | Pad::PlayStation4 | Pad::PlayStation5 => [Cross, Circle, Square, Triangle],
            Pad::Switch => [PlainB, PlainA, PlainY, PlainX],
            // Turned so that the side with the rail is above.
            Pad::SwitchLeft => [ToTheLeft, Downwards, Upwards, ToTheRight],
            Pad::SwitchRight => [PlainA, PlainX, PlainB, PlainY],
            Pad::GameCube => [GreenA, PlainX, RedB, PlainY],
            Pad::SteamDeck => [PlainA, PlainB, PlainX, PlainY],
            Pad::Other => [Lowest, Rightmost, Leftmost, Highest],
        }
    }

    /// Those at the edge above: left, the one below it, right, the one below it.
    pub fn edge(self) -> [Option<Button>; 4] {
        use Button::*;
        match self {
            Pad::Xbox360 | Pad::XboxOne | Pad::Steam => [Lb, Lt, Rb, Rt].map(Some),
            Pad::Switch => [L, Zl, R, Zr].map(Some),
            // Held sideways the rail is above.
            Pad::SwitchLeft | Pad::SwitchRight => [Some(Sl), None, Some(Sr), None],
            Pad::GameCube => [None, Some(L), Some(Z), Some(R)],
            Pad::PlayStation | Pad::PlayStation4 | Pad::PlayStation5 | Pad::SteamDeck | Pad::Other => [L1, L2, R1, R2].map(Some),
        }
    }

    /// The small one in the middle on the left.
    pub fn middle(self) -> Button {
        match self {
            Pad::Xbox360 | Pad::Steam => Button::Back,
            Pad::XboxOne | Pad::SteamDeck => Button::View,
            Pad::PlayStation4 => Button::Share,
            Pad::PlayStation5 => Button::Create,
            Pad::Switch | Pad::SwitchLeft | Pad::SwitchRight => Button::Minus,
            Pad::PlayStation | Pad::GameCube | Pad::Other => Button::Select,
        }
    }
}

/// Eight by eight on the disc, eight by six on the key. `#` is the colour, `+` its darker shade, `-` a light grey.
type Drawing = &'static [&'static [u8; 8]];

const A: Drawing = &[b"...##...", b"..+##+..", b"..#++#..", b".+#..#+.", b".##..##.", b".######.", b"+#+..+#+", b"##....##"];
const B: Drawing = &[b".#####+.", b".##.+##.", b".##.+##.", b".#####+.", b".##.+##.", b".##..##.", b".##.+##.", b".#####+."];
const X: Drawing = &[b"##....##", b"+##..##+", b".+####+.", b"..+##+..", b"..+##+..", b".+####+.", b"+##..##+", b"##....##"];
const Y: Drawing = &[b"##....##", b"+##..##+", b".+####+.", b"..+##+..", b"...##...", b"...##...", b"...##...", b"...##..."];
const ARROW: Drawing = &[b"...##...", b"...##...", b"..+##+..", b"..####..", b".+####+.", b".######.", b"+######+", b"########"];
const PLACE: Drawing = &[b"...##...", b"..####..", b"...##...", b"--....--", b"--....--", b"........", b"...--...", b"...--..."];
const MINUS: Drawing = &[b"........", b"........", b"........", b".######.", b".######.", b"........", b"........", b"........"];
const BACK: Drawing = &[b"...+#...", b".+###...", b"########", b"########", b".+###...", b"...+#..."];
const VIEW: Drawing = &[b"######..", b"#....#..", b"#.######", b"###....#", b"..#....#", b"..######"];
const SELECT: Drawing = &[b"........", b"########", b"########", b"########", b"########", b"........"];
const SHARE: Drawing = &[b"..+##+..", b"..####..", b"..####..", b"..####..", b"..####..", b"..+##+.."];
const LB: Drawing = &[b"#...##..", b"#...#.#.", b"#...##..", b"#...#.#.", b"###.##..", b"........"];
const LT: Drawing = &[b"#...###.", b"#....#..", b"#....#..", b"#....#..", b"###..#..", b"........"];
const RB: Drawing = &[b"##..##..", b"#.#.#.#.", b"##..##..", b"#.#.#.#.", b"#.#.##..", b"........"];
const RT: Drawing = &[b"##..###.", b"#.#..#..", b"##...#..", b"#.#..#..", b"#.#..#..", b"........"];
const L: Drawing = &[b"..#.....", b"..#.....", b"..#.....", b"..#.....", b"..###...", b"........"];
const R: Drawing = &[b"..##....", b"..#.#...", b"..##....", b"..#.#...", b"..#.#...", b"........"];
const ZL: Drawing = &[b"###.#...", b"..#.#...", b".#..#...", b"#...#...", b"###.###.", b"........"];
const ZR: Drawing = &[b"###.##..", b"..#.#.#.", b".#..##..", b"#...#.#.", b"###.#.#.", b"........"];
const Z: Drawing = &[b"..###...", b"....#...", b"...#....", b"..#.....", b"..###...", b"........"];
const SL: Drawing = &[b"###.#...", b"#...#...", b"###.#...", b"..#.#...", b"###.###.", b"........"];
const SR: Drawing = &[b"###.##..", b"#...#.#.", b"###.##..", b"..#.#.#.", b"###.#.#.", b"........"];
const CREATE: Drawing = &[b"#..##..#", b"+#.##.#+", b"........", b"..####..", b"..####..", b"........"];

impl Button {
    pub const ALL: [Button; 41] = {
        use Button::*;
        [
            Cross, Circle, Square, Triangle, GreenA, RedB, BlueX, YellowY, PlainA, PlainB, PlainX, PlainY, ToTheLeft, ToTheRight, Upwards, Downwards,
            Lowest, Rightmost, Leftmost, Highest, Minus, Back, View, Select, Share, Create, L1, L2, R1, R2, Lb, Lt, Rb, Rt, L, R, Zl, Zr, Z, Sl, Sr,
        ]
    };

    /// `letters` gives the picture of a letter of the game's small font by its number.
    pub(super) fn image(self, letters: &dyn Fn(u8) -> Option<Image>) -> Option<Image> {
        const TRIANGLE: u8 = 0x42;
        const CIRCLE: u8 = 0x43;
        const CROSS: u8 = 0x44;
        const SQUARE: u8 = 0x45;
        /// The key with "L1" on it. L2, R1 and R2 follow.
        const KEY: u8 = 0x46;
        let own = match self {
            Button::Triangle => Some(TRIANGLE),
            Button::Circle => Some(CIRCLE),
            Button::Cross => Some(CROSS),
            Button::Square => Some(SQUARE),
            Button::L1 => Some(KEY),
            Button::L2 => Some(KEY + 1),
            Button::R1 => Some(KEY + 2),
            Button::R2 => Some(KEY + 3),
            _ => None,
        };
        if let Some(own) = own {
            return letters(own);
        }
        let is_on_key = Button::ALL.iter().position(|&button| button == self) >= Button::ALL.iter().position(|&button| button == Button::Back);
        // The sign on the disc is the only thing that has a colour, that on the key the only white one.
        let mut image = emptied(letters(if is_on_key { KEY } else { CIRCLE })?);
        let [width, height] = image.size;
        let drawing = self.drawing();
        let (left, top) = (width.checked_sub(8)? / 2, height.checked_sub(drawing.len())? / 2);
        let [full, dark] = self.colours();
        for (y, row) in drawing.iter().enumerate() {
            for (x, &mark) in row.iter().enumerate() {
                let colour = match mark {
                    b'#' => full,
                    b'+' => dark,
                    b'-' => [130; 3],
                    _ => continue,
                };
                let [red, green, blue] = colour;
                image.pixels[(top + y) * width + left + x] = [red, green, blue, 255];
            }
        }
        Some(image)
    }

    fn drawing(self) -> Vec<[u8; 8]> {
        let (drawing, turns) = match self {
            Button::GreenA | Button::PlainA => (A, 0),
            Button::RedB | Button::PlainB => (B, 0),
            Button::BlueX | Button::PlainX => (X, 0),
            Button::YellowY | Button::PlainY => (Y, 0),
            Button::Upwards => (ARROW, 0),
            Button::ToTheRight => (ARROW, 1),
            Button::Downwards => (ARROW, 2),
            Button::ToTheLeft => (ARROW, 3),
            Button::Highest => (PLACE, 0),
            Button::Rightmost => (PLACE, 1),
            Button::Lowest => (PLACE, 2),
            Button::Leftmost => (PLACE, 3),
            Button::Minus => (MINUS, 0),
            Button::Back => (BACK, 0),
            Button::View => (VIEW, 0),
            Button::Select => (SELECT, 0),
            Button::Share => (SHARE, 0),
            Button::Create => (CREATE, 0),
            Button::Lb => (LB, 0),
            Button::Lt => (LT, 0),
            Button::Rb => (RB, 0),
            Button::Rt => (RT, 0),
            Button::L => (L, 0),
            Button::R => (R, 0),
            Button::Zl => (ZL, 0),
            Button::Zr => (ZR, 0),
            Button::Z => (Z, 0),
            Button::Sl => (SL, 0),
            Button::Sr => (SR, 0),
            // The game has these.
            Button::Cross | Button::Circle | Button::Square | Button::Triangle | Button::L1 | Button::L2 | Button::R1 | Button::R2 => (&[] as Drawing, 0),
        };
        (0..turns).fold(drawing.iter().map(|row| **row).collect(), |rows, _| turned(&rows))
    }

    /// In full and as its darker shade, as strong as those of the four signs.
    fn colours(self) -> [[u8; 3]; 2] {
        match self {
            Button::GreenA => [[70, 220, 70], [30, 150, 40]],
            Button::RedB => [[255, 107, 115], [173, 74, 99]],
            Button::BlueX => [[60, 200, 255], [0, 130, 200]],
            Button::YellowY => [[255, 214, 60], [180, 140, 30]],
            _ => [[255; 3], [170; 3]],
        }
    }
}

/// A square drawing with its upper side to the right.
fn turned(rows: &[[u8; 8]]) -> Vec<[u8; 8]> {
    (0..8).map(|y| std::array::from_fn(|x| rows.get(7 - x).map_or(b'.', |row| row[y]))).collect()
}

/// The disc or the key without what is on it.
fn emptied(mut image: Image) -> Image {
    let [width, height] = image.size;
    let ground = image.pixels.get(height / 2 * width + width / 2).copied().unwrap_or([82, 82, 82, 255]);
    for pixel in image.pixels.iter_mut().filter(|pixel| pixel[3] != 0) {
        let [red, green, blue, _] = *pixel;
        let (least, most) = (red.min(green).min(blue), red.max(green).max(blue));
        if most - least > 24 || least > 190 {
            *pixel = ground;
        }
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREY: [u8; 4] = [82, 82, 82, 255];

    fn letters(number: u8) -> Option<Image> {
        // The disc has a sign with a colour and a light spot, the key a white sign.
        let mut pixels = vec![GREY; 144];
        pixels[0] = [0; 4];
        pixels[13] = [181, 181, 181, 255];
        pixels[40] = if number == 0x46 { [255; 4] } else { [255, 107, 115, 255] };
        Some(Image { size: [12, 12], pixels })
    }

    #[test]
    fn signs_lie_on_the_games_own_disc() {
        let empty = emptied(letters(0x43).unwrap());
        assert_eq!((empty.pixels[0], empty.pixels[13], empty.pixels[40]), ([0; 4], [181, 181, 181, 255], GREY));
        assert_eq!(emptied(letters(0x46).unwrap()).pixels[40], GREY);
        assert_eq!(Button::Cross.image(&letters), letters(0x44), "as it is");
        let minus = Button::Minus.image(&letters).unwrap();
        assert_eq!((minus.pixels[5 * 12 + 3], minus.pixels[4 * 12 + 3]), ([255; 4], GREY));
        assert!(Button::ALL.iter().all(|button| button.image(&letters).is_some() && button.image(&|_| None).is_none()));
    }

    #[test]
    fn places_and_arrows_turn() {
        let lit = |button: Button| {
            let rows = button.drawing();
            [rows[0][3], rows[3][7], rows[7][3], rows[3][0]].map(|mark| mark == b'#')
        };
        assert_eq!([Button::Highest, Button::Rightmost, Button::Lowest, Button::Leftmost].map(lit), [0, 1, 2, 3].map(|at| std::array::from_fn(|i| i == at)));
        let right = Button::ToTheRight.drawing();
        assert_eq!((right[3], right[0]), (*b"########", *b"#+......"));
    }

    #[test]
    fn every_pad_has_four_different_ones() {
        for pad in Pad::ALL {
            let four = pad.four();
            assert!((0..4).all(|i| (0..i).all(|j| four[i] != four[j])), "{pad:?}");
            assert!(pad.edge()[2].is_some(), "{pad:?}");
        }
    }
}
