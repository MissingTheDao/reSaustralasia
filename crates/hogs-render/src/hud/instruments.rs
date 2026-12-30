//! The clock of the turn, the strength of a shot and the angle of a gun.

use hogs_sim::pig::Pig;
use hogs_sim::thing::Kind;
use hogs_sim::world::World;

use super::art::Picture;
use super::list::{opaque, strip, turned, Colour, Group, Layer, Mirror, Painter, Side, WHITE};
use super::moving::{between_angles, Glide, Slide};

/// The pig whose turn it is.
pub fn pig_at_play(world: &World) -> Option<&Pig> {
    let id = world.stage.players.get(world.stage.at_play)?.pig?;
    if !world.exists(id) {
        return None;
    }
    match &world.thing(id).kind {
        Kind::Pig(pig) => Some(pig),
        _ => None,
    }
}

// ---------------------------------------------------------------- the clock

/// Shows how many seconds of the turn are left.
#[derive(Debug, Clone, Default)]
pub struct Clock {
    slide: Slide,
    /// Hundredths of a second that are left, in this step and the one before.
    left: Glide,
    lamp: Lamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Lamp {
    #[default]
    Green,
    Yellow,
    Red,
}

impl Lamp {
    /// Its light when it is off and on.
    fn colours(self) -> [[u8; 3]; 2] {
        match self {
            Lamp::Green => [[0, 90, 0], [0, 255, 0]],
            Lamp::Yellow => [[158, 107, 14], [239, 186, 86]],
            Lamp::Red => [[90, 0, 0], [255, 0, 0]],
        }
    }
}

/// How far a digit has rolled on, for every twelfth of the second in which it changes.
const ROLL: [f32; 12] = [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 22.0, 24.0, 23.0, 23.0, 24.0, 24.0];

impl Clock {
    pub fn step(&mut self, world: &World) {
        self.slide.step(true);
        let left = (world.stage.turn_length - world.stage.turn_time).max(0);
        self.left.step(left as f32);
        // It stays green after the first moment of the turn until the last ten seconds.
        self.lamp = match left {
            ..=499 => Lamp::Red,
            500..=999 => Lamp::Yellow,
            _ if left == world.stage.turn_length => Lamp::Green,
            _ => self.lamp,
        };
    }

    pub fn draw(&self, painter: &mut Painter, part: f32) {
        painter.side(Side::BOTTOM_RIGHT);
        let below = self.slide.at(part);
        // Between two turns the clock jumps up again.
        let is_new = self.left.now() > self.left.at(0.0);
        let left = self.left.at(if is_new { 1.0 } else { part }) as i32;
        painter.piece(Picture::Dash(12), [553.0, 376.0 + below], lamp_colour(self.lamp, left), Layer::Front);
        for (picture, x, y) in [(8, 503.0, 377.0), (9, 567.0, 377.0), (10, 503.0, 405.0), (11, 567.0, 405.0)] {
            painter.piece(Picture::Dash(picture), [x, y + below], WHITE, Layer::Front);
        }
        let seconds = (left + 100) / 100;
        let rolled = ROLL[(rolling(left) * 12.0) as usize];
        draw_digit(painter, 539.0, below, seconds / 10 % 10, if seconds % 10 == 0 { rolled } else { 0.0 });
        draw_digit(painter, 565.0, below, seconds % 10, rolled);
    }
}

/// How much of a second is over, from 0 to nearly 1.
fn rolling(left: i32) -> f32 {
    0.999 - (left % 100) as f32 * 0.01
}

/// The lamp glows up and down in the last ten seconds, and faster in the last five.
fn lamp_colour(lamp: Lamp, left: i32) -> Colour {
    const HALF: i32 = 127;
    let beat = match left {
        ..=499 => (left & HALF) * 2,
        500..=999 => left & 0xff,
        _ => 0,
    };
    let beat = if beat > HALF { 255 - beat } else { beat };
    let [off, on] = lamp.colours();
    let light = beat as f32 / HALF as f32;
    opaque([0, 1, 2].map(|i| (f32::from(off[i]) + (f32::from(on[i]) - f32::from(off[i])) * light) as u8))
}

/// A digit and the next one below it, as far as the window of the clock shows them.
fn draw_digit(painter: &mut Painter, x: f32, below: f32, digit: i32, rolled: f32) {
    const DIGITS: u8 = 13;
    const TOP: f32 = 415.0;
    const WIDTH: f32 = 28.0;
    const HEIGHT: f32 = 27.0;
    /// From one digit to the next.
    const STEP: f32 = 25.0;
    /// The window is so much higher than a digit, above and below.
    const RIM: f32 = 6.0;
    for (row, digit) in [(0.0, digit), (1.0, (digit + 9) % 10)] {
        let top = TOP + row * STEP - rolled;
        // The edges stop at the window and the picture is squeezed, as in the original.
        let [upper, lower] = [top, top + HEIGHT].map(|y| y.clamp(TOP - RIM, TOP + HEIGHT + RIM));
        if lower > upper {
            painter.picture(Group::Pictures, Picture::Dash(DIGITS + digit as u8), [x, upper + below, WIDTH, lower - upper], WHITE, Layer::Front, Mirror::NONE);
        }
    }
}

// ---------------------------------------------------------------- strength

/// How strong the shot will be, for weapons that are thrown or fired in an arc.
#[derive(Debug, Clone, Default)]
pub struct Strength {
    pub is_wanted: bool,
    slide: Slide,
    charge: Glide,
    has_lamp: bool,
}

impl Strength {
    pub fn step(&mut self, world: &World) {
        self.slide.step(self.is_wanted);
        self.charge.step(world.stage.charge as f32);
        self.has_lamp = !(0x13..=0x1a).contains(&world.stage.weapon);
    }

    pub fn draw(&self, painter: &mut Painter, part: f32) {
        const PIECES: [(u8, f32, f32); 7] =
            [(0, 160.0, 419.0), (1, 224.0, 419.0), (2, 288.0, 419.0), (3, 352.0, 419.0), (4, 416.0, 419.0), (5, 160.0, 399.0), (6, 224.0, 399.0)];
        /// The way of the pointer, and what a shot can be at most.
        const WAY: f32 = 151.0;
        const MOST: f32 = 4095.0;
        if !self.slide.is_seen() {
            return;
        }
        painter.side(Side::BOTTOM);
        let below = self.slide.at(part);
        // When the shot is gone the pointer is back at once.
        let is_gone = self.charge.now() < self.charge.at(0.0);
        let charge = self.charge.at(if is_gone { 1.0 } else { part });
        painter.piece(Picture::Dash(7), [255.0 + charge / MOST * WAY, 426.0 + below], WHITE, Layer::Between);
        if self.has_lamp {
            painter.piece(Picture::Dash(25), [210.0, 423.0 + below], WHITE, Layer::Between);
        }
        for (picture, x, y) in PIECES {
            painter.piece(Picture::Dash(picture), [x, y + below], WHITE, Layer::Between);
        }
    }
}

// ---------------------------------------------------------------- the angle of a gun

/// The instrument in the upper right corner: how high a gun points, and how far it can be turned.
#[derive(Debug, Clone, Default)]
pub struct Elevation {
    fade: Glide,
    angle: [i32; 2],
    range: Range,
}

/// What a gun can do: the four fields around the pointer, green where it can go, and what is drawn over them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Range {
    can: [bool; 4],
    /// The bar across the upper field, the one below the pointer and the upper one once more, mirrored.
    above: bool,
    level: bool,
    below: bool,
}

/// The pointer lies level; a raised gun turns it up.
const LEVEL: i32 = 0xc00;
const RAISED: i32 = 0xe00;

impl Range {
    const FREE: Range = Range { can: [true; 4], above: false, level: false, below: false };
    const ARC: Range = Range { can: [true, false, false, false], above: true, level: false, below: false };

    /// `None` when the original keeps what it showed before.
    fn of(world: &World, pig: &Pig) -> Option<Range> {
        const BIG_GUN: i32 = 0;
        const NEST: i32 = 3;
        /// Weapons that only fire in a high arc.
        const ARCS: [i32; 3] = [0x1c, 0x32, 0x10];
        if !Pig::ABOARD.contains(&pig.state) {
            return Some(if ARCS.contains(&world.stage.weapon) { Range::ARC } else { Range::FREE });
        }
        match pig.inside.filter(|&id| world.exists(id)).map(|id| &world.thing(id).kind)? {
            Kind::Vehicle(_) => Some(Range { can: [true, true, false, false], above: false, level: true, below: false }),
            Kind::Building(building) if building.sort == BIG_GUN => Some(Range { can: [false, true, false, false], above: true, level: true, below: false }),
            Kind::Building(building) if building.sort == NEST => Some(Range { can: [false, true, false, true], above: true, level: false, below: true }),
            _ => None,
        }
    }
}

/// Where the pointer is while the instrument appears.
fn first_angle(world: &World, pig: &Pig) -> i32 {
    let is_high = matches!(world.stage.weapon, 0x10 | 0x13..=0x22 | 0x27..=0x2c | 0x2f..=0x32);
    if is_high && !Pig::ABOARD.contains(&pig.state) { RAISED } else { LEVEL }
}

/// How high the pig aims, or the gun it sits at.
fn rise(world: &World, pig: &Pig) -> i32 {
    match pig.inside.filter(|&id| Pig::ABOARD.contains(&pig.state) && world.exists(id)).map(|id| &world.thing(id).kind) {
        Some(Kind::Vehicle(vehicle)) => vehicle.gun.rise.into(),
        Some(Kind::Building(building)) => building.gun.rise.into(),
        _ if Pig::ABOARD.contains(&pig.state) => 0,
        _ => i32::from(pig.rise as i16),
    }
}

impl Elevation {
    const SEEN: f32 = 51.0;

    pub fn step(&mut self, world: &World) {
        const FADES: f32 = 3.0;
        let fade = self.fade.now();
        let aims = pig_at_play(world).filter(|pig| pig.has_drawn && matches!(pig.weapon, 6..=0x22 | 0x27..=0x32));
        let Some(pig) = aims else {
            self.fade.step((fade - FADES).max(0.0));
            self.angle[0] = self.angle[1];
            return;
        };
        self.range = Range::of(world, pig).unwrap_or(self.range);
        let angle = if fade >= Elevation::SEEN { (rise(world, pig) - 0x400) & 0xfff } else { first_angle(world, pig) };
        let angle = if angle < RAISED && self.range == Range::ARC { RAISED } else { angle };
        self.angle = if fade == 0.0 { [angle; 2] } else { [self.angle[1], angle] };
        self.fade.step((fade + FADES).min(Elevation::SEEN));
    }

    pub fn draw(&self, painter: &mut Painter, part: f32) {
        const CASE: [(u8, f32, f32); 5] = [(36, 480.0, 11.0), (37, 544.0, 33.0), (38, 480.0, 75.0), (39, 544.0, 75.0), (40, 608.0, 41.0)];
        painter.side(Side::TOP_RIGHT);
        for (picture, x, y) in CASE {
            painter.piece(Picture::Dash(picture), [x, y], WHITE, Layer::Front);
        }
        if self.fade.is_zero() {
            return;
        }
        let fade = self.fade.at(part);
        self.draw_pointer(painter, part, [255, 255, 255, (fade * 5.0) as u8]);
        let bar = [255, 255, 255, (fade * 5.0) as u8];
        if self.range.above {
            painter.piece(Picture::Dash(41), [496.0, 33.0], bar, Layer::Front);
        }
        if self.range.level {
            painter.piece(Picture::Dash(42), [483.0, 71.0], bar, Layer::Front);
        }
        if self.range.below {
            painter.picture(Group::Pictures, Picture::Dash(41), [496.0, 71.0, 36.0, 42.0], bar, Layer::Front, Mirror::UPSIDE_DOWN);
        }
        const FIELDS: [(u8, [f32; 4], Mirror); 4] = [
            (43, [499.0, 16.0, 38.0, 56.0], Mirror::NONE),
            (44, [482.0, 34.0, 56.0, 38.0], Mirror::NONE),
            (43, [499.0, 71.0, 38.0, 56.0], Mirror::UPSIDE_DOWN),
            (44, [482.0, 71.0, 56.0, 38.0], Mirror::UPSIDE_DOWN),
        ];
        for ((picture, place, mirror), can) in FIELDS.into_iter().zip(self.range.can) {
            let [red, green, blue] = if can { [0x32, 0xc8, 0x32] } else { [0xc8, 0x32, 0x32] };
            painter.picture(Group::Pictures, Picture::Dash(picture), place, [red, green, blue, fade as u8], Layer::Front, mirror);
        }
    }

    fn draw_pointer(&self, painter: &mut Painter, part: f32, colour: Colour) {
        const POINT: [f32; 2] = [536.0, 73.0];
        const LENGTH: f32 = 50.0;
        const HALF: f32 = 7.0;
        let angle = between_angles(self.angle[0], self.angle[1], part) as i32;
        let corners = strip(POINT, angle, [-LENGTH, 0.0], HALF);
        if let Some(quad) = turned(painter.art(), Picture::Dash(45), corners, colour, Layer::Front) {
            painter.quad(Group::Pictures, quad);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::art::Art;
    use super::super::list::Layout;
    use super::*;

    #[test]
    fn the_lamp_glows() {
        assert_eq!(lamp_colour(Lamp::Green, 5000), [0, 90, 0, 255]);
        assert_eq!(lamp_colour(Lamp::Red, 0), [90, 0, 0, 255]);
        assert_eq!(lamp_colour(Lamp::Red, 63), [253, 0, 0, 255], "nearly on");
        assert_eq!(lamp_colour(Lamp::Yellow, 0x200 + 0x80), [239, 186, 86, 255]);
        assert_eq!(lamp_colour(Lamp::Yellow, 0x2ff), [158, 107, 14, 255]);
    }

    #[test]
    fn digits_roll_at_the_end_of_a_second() {
        let rolled = |left: i32| ROLL[(rolling(left) * 12.0) as usize];
        assert_eq!([99, 50, 0].map(rolled), [0.0, 10.0, 24.0]);
    }

    #[test]
    fn a_digit_stays_inside_the_clock() {
        let art = Art::for_tests(&[(Picture::Dash(16), 24, 25), (Picture::Dash(15), 24, 25)]);
        let mut painter = Painter::new(&art, Layout::of((640, 480)));
        draw_digit(&mut painter, 565.0, 0.0, 3, 6.0);
        // The one named last is drawn first: the 2 below the 3.
        let quads = painter.finish();
        assert_eq!([quads[1].corners[0].at, quads[1].corners[2].at], [[565.0, 409.0], [593.0, 436.0]]);
        assert_eq!([quads[0].corners[0].at, quads[0].corners[2].at], [[565.0, 434.0], [593.0, 448.0]]);
    }
}
