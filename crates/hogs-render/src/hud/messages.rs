//! The box at the upper edge that brings messages, one after the other, and the larger one with the health of all sides.

use hogs_sim::thing::Kind;
use hogs_sim::world::{Text, World};

use super::art::{Art, Face, Picture};
use super::list::{opaque, Group, Layer, Mirror, Painter, Quad, Side, WHITE};
use super::marks::side_colour;
use super::moving::Glide;
use super::prompts::{button_of, with_buttons, Prompts};
use super::text::{letters, write, Letters, Texts, Word};

/// There is room for so many, one of them stays empty. More push all that wait out of the row.
const ROOM: usize = 8;

/// How far a box has come down, out of 100, for each step.
const WAY: [i32; 10] = [0, 10, 15, 30, 40, 90, 100, 95, 100, 100];

/// The window of the box through which a message is seen, and its middle.
const WINDOW: [f32; 2] = [218.0, 424.0];

#[derive(Debug, Clone, PartialEq, Default)]
enum Content {
    #[default]
    Nothing,
    Words(Letters),
    /// A bar for each side.
    Scores,
}

#[derive(Debug, Clone, Default)]
struct Message {
    content: Content,
    /// Hundredths of a second it stays, unless it is longer than the window: then it stays until it has gone by.
    time: i32,
    /// Pixels it moves in a step.
    pace: i32,
    /// Longer than the window.
    runs: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Move {
    ComesDown,
    GoesUp,
    Stays,
}

#[derive(Debug, Clone)]
pub struct Messages {
    /// The original shows no letters with an accent except a few in its box, so `GEBÄUDE` loses its `Ä`. With this they are all there.
    /// And without it the health of all sides stays until something else ends it if a long message had its place in the row before.
    pub all_letters: bool,
    row: [Message; ROOM],
    /// The one that is shown, and the first place that is free. The same when nothing is shown.
    first: usize,
    free: usize,
    state: Move,
    /// It has come down and not gone up again yet.
    is_down: bool,
    /// The step in which one message gives way to the next: nothing is seen.
    is_between: bool,
    steps: i32,
    /// Pixels.
    down: Glide,
    ends_at: i32,
    /// The letters of the words that are shown now, by their number in the font, and where each begins; how wide they are.
    line: Vec<(u8, f32)>,
    width: f32,
    /// How far the words still are from the left edge of the window, and how much of them has gone by.
    ahead: Glide,
    gone_by: Glide,
    /// The health the bars show, and what they will show next. It follows the true one by a point a step.
    health: Vec<i32>,
    next_health: Vec<i32>,
}

impl Default for Messages {
    fn default() -> Messages {
        Messages {
            all_letters: false,
            row: Default::default(),
            first: 0,
            free: 0,
            state: Move::Stays,
            is_down: false,
            is_between: false,
            steps: 0,
            down: Glide::default(),
            ends_at: 0,
            line: Vec::new(),
            width: 0.0,
            ahead: Glide::default(),
            gone_by: Glide::default(),
            health: Vec::new(),
            next_health: Vec::new(),
        }
    }
}

/// The words of a message, with what is put into it.
pub fn words_of(text: Text, texts: &Texts, all_letters: bool, prompts: &Prompts) -> Letters {
    /// Text 172 tells about a pig; its number is given behind these.
    const NAMES: i32 = 0x30;
    match text {
        Text::Plain(number) => with_buttons(number, texts.get(number), prompts),
        Text::Times(name, count) => [texts.get(name), &letters(&format!(" X{count}"))].concat(),
        Text::With(number, name) => texts.filled(number, &[Word::Letters(texts.of_menus(name - NAMES))]),
        Text::OutOfReach => foreign("Your arms don't reach that far...", all_letters),
        Text::NothingToSteal => foreign("This pig has nothing left to steal....poor little porker.", all_letters),
    }
}

/// Two messages were never translated, and the original takes their letters for others: most of what one sees is question marks.
fn foreign(words: &str, is_mended: bool) -> Letters {
    const APART: u8 = 31;
    if is_mended { letters(words) } else { words.bytes().map(|letter| letter + APART).collect() }
}

impl Messages {
    pub fn say(&mut self, words: Letters, time: i32, pace: i32) {
        // One letter alone is no message, and while the last box goes away nothing new is taken.
        if words.len() > 1 && (self.first != self.free || !self.is_down) {
            self.push(Message { content: Content::Words(words), time, pace, runs: false });
        }
    }

    pub fn show_scores(&mut self, pace: i32) {
        const TIME: i32 = 400;
        self.push(Message { content: Content::Scores, time: TIME, pace, runs: false });
    }

    fn push(&mut self, message: Message) {
        let runs = self.row[self.free].runs && !self.all_letters;
        self.row[self.free] = Message { runs, ..message };
        if !self.is_down {
            self.state = Move::ComesDown;
        }
        self.free = (self.free + 1) % ROOM;
    }

    /// The box that is shown goes up.
    pub fn end(&mut self) {
        self.state = Move::GoesUp;
    }

    /// All that wait are forgotten, and the one that is shown goes up.
    pub fn forget(&mut self) {
        if self.first != self.free {
            self.free = if self.is_down { (self.first + 1) % ROOM } else { self.first };
            self.end();
        }
    }

    fn is_shown(&self) -> bool {
        self.first != self.free
    }

    pub fn step(&mut self, world: &World, art: &Art) {
        self.is_between = false;
        if self.is_shown() {
            self.move_box(world.battle.clock, art);
        }
        if !self.is_shown() {
            self.down.step(0.0);
            return;
        }
        /// How far the two boxes come down.
        const SMALL: i32 = 45;
        const LARGE: i32 = 105;
        let whole = if self.row[self.first].content == Content::Scores { LARGE } else { SMALL };
        let way = WAY[self.steps.clamp(0, WAY.len() as i32 - 1) as usize];
        self.down.step((way * whole / 100) as f32);
        if !self.is_between {
            self.move_words();
            self.count_health(world);
        }
    }

    fn move_box(&mut self, clock: i32, art: &Art) {
        const LAST: i32 = 9;
        match self.state {
            Move::ComesDown => {
                if self.steps == 0 {
                    self.begin(clock, art);
                }
                if self.steps < LAST {
                    self.steps += 1;
                } else {
                    (self.state, self.is_down) = (Move::Stays, true);
                }
            }
            Move::GoesUp if self.steps < 1 => {
                self.first = (self.first + 1) % ROOM;
                if self.first == self.free {
                    self.is_down = false;
                } else {
                    (self.state, self.is_between) = (Move::ComesDown, true);
                }
            }
            Move::GoesUp => self.steps -= 1,
            Move::Stays if !self.row[self.first].runs && self.ends_at < clock => self.state = Move::GoesUp,
            Move::Stays => {}
        }
    }

    fn begin(&mut self, clock: i32, art: &Art) {
        const SHORT: i32 = 300;
        let message = &mut self.row[self.first];
        let mut time = message.time;
        (self.line, self.width) = (Vec::new(), 0.0);
        if let Content::Words(words) = &message.content {
            (self.line, self.width) = line_up(art, words, self.all_letters);
            message.runs = self.width > WINDOW[1] - WINDOW[0];
            if !message.runs {
                time = SHORT;
            }
        }
        (self.ahead, self.gone_by) = (Glide::at_rest(WINDOW[1] - WINDOW[0]), Glide::default());
        self.ends_at = time + clock;
    }

    /// Long words run through the window, short ones stand in its middle.
    fn move_words(&mut self) {
        if !matches!(self.row[self.first].content, Content::Words(_)) {
            return;
        }
        let (ahead, gone_by) = (self.ahead.now(), self.gone_by.now());
        if !self.row[self.first].runs {
            let middle = ((WINDOW[1] - WINDOW[0]) / 2.0).floor() - (self.width / 2.0).floor();
            self.ahead = Glide::at_rest(middle);
        } else if gone_by >= self.width {
            if self.state == Move::Stays {
                self.end();
            }
        } else {
            let pace = self.row[self.first].pace as f32;
            if ahead < 1.0 {
                self.ahead.step(0.0);
                self.gone_by.step(gone_by + pace);
            } else {
                self.ahead.step(ahead - pace);
                self.gone_by.step(gone_by);
            }
            if self.gone_by.now() >= self.width {
                self.end();
            }
        }
    }

    fn count_health(&mut self, world: &World) {
        if self.row[self.first].content != Content::Scores {
            return;
        }
        let health = world.stage.players.iter().map(|seat| seat.health >> 7);
        if self.next_health.len() != world.stage.players.len() {
            self.next_health = health.clone().collect();
        }
        self.health.clone_from(&self.next_health);
        for (shown, now) in self.next_health.iter_mut().zip(health) {
            if now < *shown {
                *shown -= 1;
            }
        }
    }

    pub fn draw(&self, painter: &mut Painter, world: &World, names: &[Letters], part: f32) {
        if !self.is_shown() || self.is_between {
            return;
        }
        painter.side(Side::TOP);
        let down = self.down.at(part);
        if self.row[self.first].content != Content::Scores {
            draw_small_box(painter, down);
            return;
        }
        self.draw_bars(painter, world, down - 75.0);
        draw_large_box(painter, down - 110.0);
        if world.battle.crates_return {
            draw_points(painter, world, names);
        }
    }

    /// A bar as wide as the box, shared by all sides.
    fn draw_bars(&self, painter: &mut Painter, world: &World, y: f32) {
        const LEFT: f32 = 201.0;
        const WIDTH: f32 = 240.0;
        const HEIGHT: f32 = 8.0;
        const DARKER: u8 = 70;
        const FOOT: [u8; 3] = [0x80, 0x78, 0x10];
        let all: i32 = self.health.iter().sum();
        let count = self.health.len();
        let mut left = LEFT;
        for (side, &health) in self.health.iter().enumerate().filter(|(_, &health)| health != 0) {
            let is_last = side + 1 == count;
            let width = if is_last { LEFT + WIDTH - left } else { (health as f32 / all as f32 * WIDTH).floor() };
            let colour = side_colour(nation(world, side));
            // One dark row between two bars.
            let seen = if is_last { width } else { width - 1.0 };
            painter.plain([left, y, seen, HEIGHT], opaque(colour.map(|part| part.saturating_sub(DARKER))), opaque(colour), Layer::Front);
            painter.plain([left, y + HEIGHT, seen, HEIGHT], opaque(colour), opaque(FOOT), Layer::Front);
            left += width;
        }
    }

    /// The words themselves, copied over the finished picture and cut off at the edges of the window.
    pub fn draw_words(&self, painter: &mut Painter, part: f32) {
        const BELOW: f32 = -17.0;
        if !self.is_shown() || self.is_between || !matches!(self.row[self.first].content, Content::Words(_)) {
            return;
        }
        painter.side(Side::TOP);
        let top = self.down.at(part) + BELOW;
        let ahead = self.ahead.at(part);
        let left = WINDOW[0] + ahead - self.gone_by.at(part);
        // The step that brings the first letter to the edge may go a little beyond it.
        let window = [WINDOW[0] + ahead.min(0.0), WINDOW[1]];
        for &(number, x) in &self.line {
            if let Some(quad) = letter_in_window(painter.art(), number, [left + x, top], window) {
                painter.quad(Group::Copies, quad);
            }
        }
    }
}

/// The nation of a side is that of its first pig.
fn nation(world: &World, side: usize) -> i32 {
    let of_pig = world.pigs.iter().find_map(|&id| match &world.thing(id).kind {
        Kind::Pig(pig) if pig.owner == Some(side) => Some(pig.side),
        _ => None,
    });
    of_pig.or_else(|| world.stage.players.get(side)?.nation).unwrap_or(-1)
}

/// Where each letter begins, and how wide all are together. They stand a little closer than elsewhere.
fn line_up(art: &Art, words: &[u8], all_letters: bool) -> (Vec<(u8, f32)>, f32) {
    const GAP: f32 = 8.0;
    let mut x = 0.0;
    let mut line = Vec::new();
    for &letter in words {
        if letter == b' ' {
            x += GAP;
            continue;
        }
        if button_of(letter).is_some() {
            line.push((letter, x));
            x += BUTTON + 1.0;
            continue;
        }
        let Some(number) = number_in_font(letter, all_letters) else { continue };
        let width = art.letters(Face::Message).get(usize::from(number)).map_or(0, |picture| picture.width);
        if width > 0 {
            line.push((number, x));
            x += f32::from(width) - 1.0;
        }
    }
    (line, x)
}

/// Which letter of the font is shown for a letter. The original makes capitals of all first, though its letters are counted from
/// another beginning, and puts right only those that this has changed.
fn number_in_font(letter: u8, all_letters: bool) -> Option<u8> {
    const APART: u8 = 31;
    /// Behind this all are moved, whether they were changed or not.
    const LAST_USUAL: u8 = 0x3c;
    /// The font's list begins with two empty places.
    const EMPTY: u8 = 2;
    let counted = letter.checked_sub(APART)?;
    let changed = counted.to_ascii_uppercase();
    let shown = if changed <= LAST_USUAL {
        changed
    } else if all_letters {
        counted
    } else {
        changed.wrapping_add(0x20)
    };
    shown.checked_sub(EMPTY)
}

/// Side of a button among the letters.
const BUTTON: f32 = 20.0;

fn button_in_window(art: &Art, place: u8, [x, y]: [f32; 2], window: [f32; 2]) -> Option<Quad> {
    let picture = Picture::Button(place);
    let [width, height] = art.size(picture);
    let [left, right] = [x, x + BUTTON].map(|at| at.clamp(window[0], window[1]));
    if right <= left || height == 0.0 {
        return None;
    }
    let [from, to] = [left - x, right - x].map(|part| part / BUTTON * width);
    art.part(picture, [from, 0.0, to, height], [left, y + 1.0, right - left, BUTTON], WHITE, Layer::Front, Mirror::NONE)
}

/// A letter as far as the window shows it. It is squeezed a little to fit into the box.
fn letter_in_window(art: &Art, number: u8, [x, y]: [f32; 2], window: [f32; 2]) -> Option<Quad> {
    const HEIGHT: f32 = 22.0;
    if let Some(place) = button_of(number) {
        return button_in_window(art, place, [x, y], window);
    }
    let picture = Picture::Letter(Face::Message, number);
    let [width, height] = art.size(picture);
    let [left, right] = [x, x + width].map(|at| at.clamp(window[0], window[1]));
    if right <= left || height == 0.0 {
        return None;
    }
    art.part(picture, [left - x, 0.0, right - x, height], [left, y, right - left, HEIGHT], WHITE, Layer::Front, Mirror::NONE)
}

fn draw_small_box(painter: &mut Painter, y: f32) {
    const END: u8 = 2;
    const MIDDLE: u8 = 3;
    let end = |x: f32| [x, y - 50.0, 32.0, 64.0];
    painter.picture(Group::Pictures, Picture::Box(END), end(186.0), WHITE, Layer::Front, Mirror::SIDEWAYS);
    painter.picture(Group::Pictures, Picture::Box(END), end(424.0), WHITE, Layer::Front, Mirror::NONE);
    for i in 0..4 {
        painter.picture(Group::Pictures, Picture::Box(MIDDLE), [218.0 + 48.0 * i as f32, y - 39.0, 64.0, 64.0], WHITE, Layer::Front, Mirror::NONE);
    }
}

fn draw_large_box(painter: &mut Painter, y: f32) {
    const END: u8 = 0;
    const MIDDLE: u8 = 1;
    let piece = |x: f32| [x, y, 64.0, 64.0];
    painter.picture(Group::Pictures, Picture::Box(END), piece(136.0), WHITE, Layer::Front, Mirror::SIDEWAYS);
    painter.picture(Group::Pictures, Picture::Box(END), piece(442.0), WHITE, Layer::Front, Mirror::NONE);
    for i in 0..4 {
        painter.picture(Group::Pictures, Picture::Box(MIDDLE), piece(200.0 + 64.0 * i as f32), WHITE, Layer::Front, Mirror::NONE);
    }
}

/// Where the dead come back points decide: the sides one below the other, the best first.
fn draw_points(painter: &mut Painter, world: &World, names: &[Letters]) {
    const LINE: f32 = 24.0;
    painter.side(Side::TOP_LEFT);
    let mut order: Vec<usize> = (0..world.stage.players.len()).collect();
    order.sort_by_key(|&side| std::cmp::Reverse(world.stage.players[side].score));
    for (place, side) in order.into_iter().enumerate() {
        let seat = &world.stage.players[side];
        let name = names.get(side).map(Vec::as_slice).unwrap_or_default();
        let words = [name, &letters(&format!(" : {}", seat.score))].concat();
        let colour = opaque(side_colour(seat.nation.unwrap_or(-1)));
        write(painter, Face::Small, &vec![(colour, words)], [10.0, 10.0 + LINE * place as f32], Layer::Front);
    }
}

#[cfg(test)]
mod tests {
    use hogs_sim::ground::{Ground, Tile, SIDE};

    use super::*;

    fn world_at(clock: i32) -> World {
        let mut world = World::new(Ground { heights: vec![0; SIDE * SIDE], tiles: vec![Tile::default(); SIDE * SIDE] });
        world.battle.clock = clock;
        world
    }

    fn step(messages: &mut Messages, art: &Art, clock: &mut i32) {
        *clock += 4;
        messages.step(&world_at(*clock), art);
    }

    #[test]
    fn a_short_message_comes_and_goes() {
        let art = Art::for_tests(&[]);
        let (mut messages, mut clock) = (Messages::default(), 0);
        messages.say(b"HALT".to_vec(), 1000, 5);
        (0..10).for_each(|_| step(&mut messages, &art, &mut clock));
        assert_eq!((messages.state, messages.is_down, messages.down.now()), (Move::Stays, true, 45.0));
        // Four letters of 8, each standing 7 behind the one before.
        assert_eq!((messages.width, messages.ahead.now(), messages.row[messages.first].runs), (28.0, 89.0, false));
        assert_eq!(messages.ends_at, 304);
        while clock < 304 {
            step(&mut messages, &art, &mut clock);
        }
        assert_eq!(messages.state, Move::Stays);
        (0..2).for_each(|_| step(&mut messages, &art, &mut clock));
        assert_eq!((messages.state, messages.steps), (Move::GoesUp, 8));
        (0..9).for_each(|_| step(&mut messages, &art, &mut clock));
        assert!(!messages.is_shown() && !messages.is_down);
    }

    #[test]
    fn a_long_one_runs_through() {
        let art = Art::for_tests(&[]);
        let (mut messages, mut clock) = (Messages::default(), 0);
        messages.say(vec![b'A'; 40], 1000, 5);
        messages.say(b"NEXT".to_vec(), 1000, 5);
        let mut steps = 0;
        while messages.state != Move::GoesUp {
            step(&mut messages, &art, &mut clock);
            steps += 1;
        }
        // 206 pixels to the edge and 280 of its own, 5 in a step.
        assert_eq!((messages.width, steps), (280.0, 42 + 56));
        messages.forget();
        assert_eq!(messages.free, 1, "the next one is forgotten");
    }

    #[test]
    fn some_letters_get_lost_in_the_original() {
        // Usual ones, then those that take the way through the capitals and back.
        assert_eq!(number_in_font(b'A', false), Some(b'A' - b'!'));
        assert_eq!(number_in_font(0x86, false), Some(0x86 - b'!'));
        assert_eq!(number_in_font(0x73, true), Some(0x73 - b'!'));
        assert_eq!(number_in_font(0x73, false), Some(0x93 - b'!'), "behind the end of the font");
    }

    #[test]
    fn letters_are_cut_at_the_window() {
        let art = Art::for_tests(&[(Picture::Letter(Face::Message, 0), 8, 32)]);
        assert_eq!(letter_in_window(&art, 0, [200.0, 0.0], WINDOW), None);
        let quad = letter_in_window(&art, 0, [215.0, 0.0], WINDOW).unwrap();
        assert_eq!((quad.corners[0].at, quad.corners[0].from), ([218.0, 0.0], [4.0, 1.0]));
        assert_eq!((quad.corners[2].at, quad.corners[2].from), ([223.0, 22.0], [9.0, 33.0]));
    }
}
