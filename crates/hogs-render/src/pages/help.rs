//! The help of the PlayStation's version: a small bar in the corner names the button for it, and that opens a box which says what the
//! buttons do on this page. The version for the PC still has the texts, the size of the box for each and the code that chooses
//! between them, but never shows it.
//!
//! In a text `/N` begins a line and `/S` leaves a little room; `/Z(w,h)` in front is the size of the box, and `/` with a digit or a
//! letter is the picture of a button.

use hogs_formats::Files;

use crate::hud::art::{Art, Face, Picture, Source};
use crate::hud::buttons::{Button, Pad};
use crate::hud::list::{opaque, Colour, Group, Layer, Layout, Mirror, Painter, Quad, Side, WHITE};
use crate::hud::text::{letters, line_height, width, write, Texts};

use super::flight;

/// What a page has to say about its buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Topic {
    /// Number of the text among those of the menus.
    text: i32,
    /// The open box hangs at the upper edge, where the page is empty, and not at the lower one.
    is_above: bool,
    /// The word for no, where one button says no and another goes back.
    no: Option<i32>,
}

impl Topic {
    const fn below(text: i32) -> Topic {
        Topic { text, is_above: false, no: None }
    }
    const fn above(text: i32) -> Topic {
        Topic { text, is_above: true, no: None }
    }

    /// A question. `no`: the number of that answer.
    pub const fn question(no: i32) -> Topic {
        Topic { no: Some(no), ..Topic::CHOOSE_OR_GO_BACK }
    }

    pub const CHOOSE: Topic = Topic::below(0x2fe);
    pub const CHOOSE_OR_GO_BACK: Topic = Topic::below(0x300);
    pub const SQUAD: Topic = Topic::above(0x301);
    pub const NAME: Topic = Topic::above(0x302);
    pub const SWAP: Topic = Topic::above(0x304);
    pub const CALLING: Topic = Topic::above(0x305);
    pub const SOUND: Topic = Topic::below(0x306);
    pub const CREDITS: Topic = Topic::below(0x308);
    pub const PLAYERS: Topic = Topic::below(0x30a);
    pub const PARTY_SQUAD: Topic = Topic::above(0x30b);
    pub const PARTY_RANKS: Topic = Topic::above(0x30c);
    pub const LEVELS: Topic = Topic::above(0x30d);
}

/// Milliseconds from one step of the box to the next. Only the version for the PlayStation shows it: with every picture of a television.
const PASS: f32 = 20.0;

/// The buttons that the texts name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signs {
    pub yes: Sign,
    pub back: Sign,
    /// The other one for going back.
    pub also_back: Sign,
    pub gap: Sign,
    pub help: Sign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Button(Button),
    /// A key of the keyboard by its name.
    Key(&'static str),
}

impl Signs {
    pub const KEYS: Signs =
        Signs { yes: Sign::Key("SPACE"), back: Sign::Key("BACKSPACE"), also_back: Sign::Key("ESC"), gap: Sign::Key("SPACE"), help: Sign::Key("F1") };

    /// The four on the right by their places - below, right, left, above - and the small one in the middle. Pads without that one leave the help
    /// to the keyboard. `has_no`: the right one goes back.
    pub fn of_pad(pad: Pad, has_middle: bool, has_no: bool) -> Signs {
        let [south, east, west, north] = pad.four();
        let (back, also_back) = if has_no { (east, north) } else { (north, north) };
        Signs { yes: Sign::Button(south), back: Sign::Button(back), also_back: Sign::Button(also_back), gap: Sign::Button(west), help: if has_middle { Sign::Button(pad.middle()) } else { Signs::KEYS.help } }
    }
}

mod picture {
    use super::super::flight;
    use crate::hud::buttons::Button;

    /// The promotion point among the pictures of the flight.
    pub const POINT: u16 = 1;
    pub const BUTTONS: u16 = flight::COUNT;
    /// The frame begins with this one of the pictures of the instruments.
    pub const FRAME: u16 = BUTTONS + Button::ALL.len() as u16 + 28;
}

/// A piece of a line.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Letters(Vec<u8>),
    Sign(Sign),
    Point,
}

struct Line {
    /// How far under the beginning.
    down: f32,
    pieces: Vec<Piece>,
}

/// Where the box is and how large. All as the original counts it: its lines are twice as high as its pixels are wide.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Shape {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

pub struct Help {
    pub art: Art,
    pub is_open: bool,
    now: Shape,
    /// How dark the page behind is, of 20.
    shade: f32,
    /// Time that has not been a whole pass yet.
    since: f32,
}

/// Twice as large as in the font, as the lines are.
const SIGN: f32 = 24.0;
const POINT: [f32; 2] = [37.0, 20.0];

impl Help {
    pub fn load(files: &dyn Files) -> Result<Help, String> {
        let art = Art::of_page(files, &[Source::Textures(flight::PICTURES), Source::Buttons, Source::Textures("language/tims/dashtims.mad")])?;
        Ok(Help { art, is_open: false, now: Shape::default(), shade: 0.0, since: 0.0 })
    }

    /// The box as it lies over the page. `milliseconds` since the last picture.
    pub fn draw(&mut self, topic: Topic, signs: Signs, texts: &Texts, milliseconds: f32, window: (u32, u32)) -> Vec<Quad> {
        const HELP: i32 = 0x2fc;
        const CLOSE_HELP: i32 = 0x2fd;
        let text = texts.of_menus(if self.is_open { topic.text } else { HELP });
        let refusing = topic.no.filter(|_| self.is_open).and_then(|no| with_no(text, texts.of_menus(no), signs));
        let text = refusing.as_deref().unwrap_or(text);
        let mut lines = broken(read(text, signs, 2.0 * ROOM, line_height(&self.art, Face::Small)), &self.art);
        if self.is_open {
            let down = lines.last().map_or(0.0, |line| line.down) + line_height(&self.art, Face::Small);
            lines.extend(read(texts.of_menus(CLOSE_HELP), signs, down, line_height(&self.art, Face::Small)));
        }
        let bar = texts.of_menus(HELP);
        let bar_width = self.width_for(size_of(bar)[0], &read(bar, signs, 0.0, line_height(&self.art, Face::Small)));
        let wanted = self.wanted(topic, size_of(text), &lines, beside_page(Layout::of(window).shift(Side::MIDDLE)[0], bar_width));
        self.since += milliseconds;
        while self.since >= PASS {
            self.since -= PASS;
            self.step(wanted);
        }
        self.draw_all(if self.now == wanted { &lines } else { &[] }, window)
    }

    /// The box is as large as the text says, and larger if names of keys need more.
    /// `beside`: where it begins if there is room beside the page.
    fn wanted(&self, topic: Topic, [width, height]: [f32; 2], lines: &[Line], beside: Option<f32>) -> Shape {
        const X: f32 = 27.0;
        const ABOVE: f32 = 16.0;
        /// Without room beside the page the bar goes to the upper corner of the pages that are full below.
        const CORNER: f32 = 5.0;
        /// The lowest line of the box. The PlayStation shows a few more lines than there are here.
        const FOOT: f32 = 231.0;
        let written = lines.last().map_or(0.0, |line| (line.down + line_height(&self.art, Face::Small)) / 2.0 + ROOM);
        let height = height.max(written);
        let y = match (topic.is_above, self.is_open, beside) {
            (true, true, _) => ABOVE,
            (true, false, None) => CORNER,
            _ => FOOT - height,
        };
        Shape { x: beside.unwrap_or(X), y, width: self.width_for(width, lines), height }
    }

    fn width_for(&self, width: f32, lines: &[Line]) -> f32 {
        /// The frame leaves this much beside the size that the text says.
        const BESIDE: f32 = 20.0;
        let longest = lines.iter().map(|line| line.pieces.iter().map(|piece| self.width_of(piece)).sum::<f32>()).fold(0.0, f32::max);
        width.max((longest - BESIDE).ceil())
    }

    fn step(&mut self, wanted: Shape) {
        const ASIDE: f32 = 60.0;
        const DOWN: f32 = 40.0;
        const DARKEST: f32 = 20.0;
        let to = |from: f32, to: f32, by: f32| from + (to - from).clamp(-by, by);
        let Shape { x, y, width, height } = self.now;
        self.now = Shape { x: to(x, wanted.x, ASIDE), y: to(y, wanted.y, DOWN), width: to(width, wanted.width, ASIDE), height: to(height, wanted.height, DOWN) };
        self.shade = to(self.shade, if self.is_open { DARKEST } else { 0.0 }, 5.0);
    }

    fn width_of(&self, piece: &Piece) -> f32 {
        match piece {
            Piece::Letters(words) => width(&self.art, Face::Small, words),
            Piece::Sign(Sign::Button(_)) => SIGN,
            Piece::Sign(Sign::Key(name)) => width(&self.art, Face::Small, &letters(name)),
            Piece::Point => POINT[0],
        }
    }

    fn draw_all(&self, lines: &[Line], window: (u32, u32)) -> Vec<Quad> {
        const GREY: Colour = [150, 150, 150, 255];
        const GREEN: Colour = [96, 224, 64, 255];
        const BLACK: Colour = [16, 14, 12, 235];
        let layout = Layout::of(window);
        let mut painter = Painter::new(&self.art, layout);
        painter.side(Side::MIDDLE);
        let Shape { x, y, width, height } = self.now;
        for line in lines {
            let mut x = x;
            let y = y * 2.0 + line.down;
            for piece in &line.pieces {
                match piece {
                    Piece::Letters(words) => write(&mut painter, Face::Small, &vec![(GREY, words.clone())], [x, y], Layer::Front),
                    Piece::Sign(Sign::Key(name)) => write(&mut painter, Face::Small, &vec![(GREEN, letters(name))], [x, y], Layer::Front),
                    Piece::Sign(Sign::Button(button)) => {
                        let number = Button::ALL.iter().position(|other| other == button).unwrap_or(0) as u16;
                        painter.picture(Group::Pictures, Picture::Page(picture::BUTTONS + number), [x, y + 1.0, SIGN, SIGN], WHITE, Layer::Front, Mirror::NONE);
                    }
                    Piece::Point => painter.picture(Group::Pictures, Picture::Page(picture::POINT), [x, y + 2.0, POINT[0], POINT[1]], WHITE, Layer::Front, Mirror::NONE),
                }
                x += self.width_of(piece);
            }
        }
        if width > 0.0 {
            draw_frame(&mut painter, [x - 6.0, y * 2.0 - 2.0, width + 30.0, height * 2.0 + 4.0], BLACK);
        }
        let mut quads = painter.finish();
        if self.shade > 0.0 {
            let whole = [0.0, 0.0, layout.size[0], layout.size[1]];
            let dark = [0, 0, 0, (self.shade * 4.0) as u8];
            quads.splice(0..0, self.art.quad(Picture::Plain, whole, dark, Layer::Front, Mirror::NONE));
        }
        quads
    }
}

/// Where the bar begins so that it stands left of the page, or at least at the edge of the window. Nothing if there is hardly any room.
fn beside_page(room: f32, width: f32) -> Option<f32> {
    /// So little has to be free, so that the bar covers no more than the margin of a page.
    const LEAST: f32 = 60.0;
    /// The frame begins before the words and ends behind them.
    const BEFORE: f32 = 15.0;
    const BEHIND: f32 = 33.0;
    const GAP: f32 = 6.0;
    (room >= LEAST).then(|| (-GAP - BEHIND - width).max(BEFORE + GAP - room))
}

/// `/S` in pixels of the original.
const ROOM: f32 = 2.0;

/// The text "choose, back" with a line between the two for the button that says no. Nothing: there is no such button, or no such text.
fn with_no(text: &[u8], no: &[u8], signs: Signs) -> Option<Vec<u8>> {
    if signs.back == signs.also_back || !matches!(signs.back, Sign::Button(_)) {
        return None;
    }
    let back = text.windows(2).position(|code| code == b"/B")?;
    Some([&text[..back], b"/B ", no, b"/N/S/S/A", &text[back + 2..]].concat())
}

/// The size in front of a text.
fn size_of(text: &[u8]) -> [f32; 2] {
    let text = String::from_utf8_lossy(text);
    let size = text.strip_prefix("/Z(").and_then(|rest| rest.split_once(')')).and_then(|(size, _)| size.split_once(','));
    size.and_then(|(width, height)| Some([width.parse().ok()?, height.parse().ok()?])).unwrap_or_default()
}

fn read(text: &[u8], signs: Signs, down: f32, line_height: f32) -> Vec<Line> {
    let mut lines = vec![Line { down, pieces: Vec::new() }];
    let mut rest = text;
    while let Some((&letter, behind)) = rest.split_first() {
        rest = behind;
        let line = lines.last_mut().expect("there is always one");
        let mut put = |letter: u8| match line.pieces.last_mut() {
            Some(Piece::Letters(words)) => words.push(letter),
            _ => line.pieces.push(Piece::Letters(vec![letter])),
        };
        let Some((&code, behind)) = behind.split_first().filter(|_| letter == b'/') else {
            put(letter);
            continue;
        };
        rest = behind;
        match code {
            b'/' => put(b'/'),
            b'N' => {
                let down = line.down + line_height;
                lines.push(Line { down, pieces: Vec::new() });
                // The next line does not begin with a gap.
                rest = rest.strip_prefix(b" ").unwrap_or(rest);
            }
            // Before a line begins: what is written already stays where it is.
            b'S' => line.down += 2.0 * ROOM,
            b'Z' => rest = rest.iter().position(|&letter| letter == b')').map_or(rest, |end| &rest[end + 1..]),
            b'3' => line.pieces.push(Piece::Sign(signs.yes)),
            b'B' => line.pieces.push(Piece::Sign(signs.back)),
            b'A' => line.pieces.push(Piece::Sign(signs.also_back)),
            b'8' => line.pieces.push(Piece::Sign(signs.gap)),
            b'9' => line.pieces.push(Piece::Sign(signs.help)),
            b'C' => line.pieces.push(Piece::Point),
            _ => {}
        }
    }
    lines
}

/// Lines of nothing but words that are too long go on in the next one.
fn broken(lines: Vec<Line>, art: &Art) -> Vec<Line> {
    const LONGEST: f32 = 420.0;
    let mut out = Vec::new();
    let mut more = 0.0;
    for Line { down, mut pieces } in lines {
        while let [Piece::Letters(words)] = pieces.as_mut_slice() {
            let fits = |&end: &usize| width(art, Face::Small, &words[..end]) <= LONGEST;
            if fits(&words.len()) {
                break;
            }
            let Some(end) = (0..words.len()).rev().filter(|&at| words[at] == b' ').find(fits) else { break };
            let rest = words.split_off(end + 1);
            out.push(Line { down: down + more, pieces: std::mem::replace(&mut pieces, vec![Piece::Letters(rest)]) });
            more += line_height(art, Face::Small);
        }
        out.push(Line { down: down + more, pieces });
    }
    out
}

fn draw_frame(painter: &mut Painter, [left, top, width, height]: [f32; 4], ground: Colour) {
    const SIDE: f32 = 16.0;
    let (right, bottom) = (left + width, top + height);
    let pieces = [
        (0, [left - 9.0, top - 14.0, SIDE, SIDE]),
        (2, [right - 7.0, top - 14.0, SIDE, SIDE]),
        (7, [right - 7.0, bottom - 2.0, SIDE, SIDE]),
        (5, [left - 9.0, bottom - 2.0, SIDE, SIDE]),
        (1, [left - 9.0, top - 14.0, width + 2.0, SIDE]),
        (4, [right - 7.0, top - 14.0, SIDE, height + 12.0]),
        (6, [left + 5.0, bottom - 2.0, width + 2.0, SIDE]),
        (3, [left - 9.0, top - 14.0, SIDE, height + 12.0]),
    ];
    for (piece, place) in pieces {
        painter.picture(Group::Pictures, Picture::Page(picture::FRAME + piece), place, opaque([255; 3]), Layer::Front, Mirror::NONE);
    }
    painter.plain([left, top, width, height], ground, ground, Layer::Front);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNS: Signs = Signs::KEYS;

    #[test]
    fn reads_a_text() {
        let lines = read(b"/Z(115,32)/3 TAKE/N/S/S/B ODER // BACK", SIGNS, 4.0, 26.0);
        assert_eq!(size_of(b"/Z(115,32)/3 TAKE"), [115.0, 32.0]);
        assert_eq!(size_of(b"TAKE"), [0.0; 2]);
        let words = |words: &[u8]| Piece::Letters(words.to_vec());
        assert_eq!(lines.iter().map(|line| line.down).collect::<Vec<_>>(), [4.0, 38.0]);
        assert_eq!(lines[0].pieces, [Piece::Sign(SIGNS.yes), words(b" TAKE")]);
        assert_eq!(lines[1].pieces, [Piece::Sign(SIGNS.back), words(b" ODER / BACK")]);
    }

    #[test]
    fn a_question_tells_no_from_back() {
        let text = b"/Z(115,32)/3 TAKE/N/S/S/B BACK";
        let signs = Signs::of_pad(Pad::XboxOne, true, true);
        assert_eq!(with_no(text, b"NO", signs).unwrap(), b"/Z(115,32)/3 TAKE/N/S/S/B NO/N/S/S/A BACK");
        let lines = read(&with_no(text, b"NO", signs).unwrap(), signs, 0.0, 26.0);
        assert_eq!([&lines[1].pieces[0], &lines[2].pieces[0]], [&Piece::Sign(Sign::Button(Button::RedB)), &Piece::Sign(Sign::Button(Button::YellowY))]);
        // The keyboard and the original's pad have one key for both.
        assert_eq!((with_no(text, b"NO", Signs::KEYS), with_no(text, b"NO", Signs::of_pad(Pad::XboxOne, true, false))), (None, None));
    }

    #[test]
    fn long_lines_are_broken() {
        // Each letter is 8 wide, a gap too: 52 of them fit.
        let art = Art::for_tests(&[(Picture::Letter(Face::Small, 0), 8, 12)]);
        let lines = broken(read(&[b"/Z(1,1)", b"ABCDEFGHI ".repeat(6).as_slice(), b"END/NLAST"].concat(), SIGNS, 0.0, 26.0), &art);
        let length = |line: &Line| match line.pieces.as_slice() {
            [Piece::Letters(words)] => words.len(),
            _ => 0,
        };
        assert_eq!(lines.iter().map(|line| (line.down, length(line))).collect::<Vec<_>>(), [(0.0, 50), (26.0, 13), (52.0, 4)]);
    }

    #[test]
    fn the_box_goes_to_its_place() {
        let mut help = Help { art: Art::for_tests(&[]), is_open: false, now: Shape::default(), shade: 0.0, since: 0.0 };
        let closed = help.wanted(Topic::CHOOSE, [28.0, 5.0], &[], None);
        assert_eq!(closed, Shape { x: 27.0, y: 226.0, width: 28.0, height: 5.0 });
        (0..5).for_each(|_| help.step(closed));
        assert_eq!(help.now, Shape { y: 200.0, ..closed });
        help.step(closed);
        assert_eq!(help.now, closed);
        help.is_open = true;
        assert_eq!(help.wanted(Topic::CHOOSE, [117.0, 20.0], &[], None).y, 211.0);
        assert_eq!(help.wanted(Topic::SQUAD, [241.0, 106.0], &[], None).y, 16.0);
    }

    #[test]
    fn the_bar_stands_beside_the_page() {
        let room = |window| Layout::of(window).shift(Side::MIDDLE)[0];
        assert_eq!(beside_page(room((640, 480)), 50.0), None);
        // 21:9, 16:9: right before the page. 16:10: at the edge of the window, and over no more than a small margin of the page.
        assert_eq!([(3440, 1440), (1920, 1080)].map(|window| beside_page(room(window), 50.0).map(f32::round)), [Some(-89.0), Some(-86.0)]);
        assert_eq!(beside_page(room((1920, 1200)), 50.0), Some(-43.0));
    }
}
