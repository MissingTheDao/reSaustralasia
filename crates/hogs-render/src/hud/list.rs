//! What is drawn flat over the battle, as one list of quads. All of it is placed on a screen of 640 x 480, as the art was made
//! for; on a larger or wider window each group keeps its distance to the edge it belongs to.

use super::art::{Art, Picture};

/// The screen the places are meant for.
pub const SCREEN: [f32; 2] = [640.0, 480.0];

/// Which edge a group belongs to: how much of the room that a window has more goes to its left, and how much above it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Side(pub [f32; 2]);

impl Side {
    pub const TOP_LEFT: Side = Side([0.0, 0.0]);
    pub const TOP: Side = Side([0.5, 0.0]);
    pub const TOP_RIGHT: Side = Side([1.0, 0.0]);
    pub const MIDDLE: Side = Side([0.5, 0.5]);
    pub const RIGHT: Side = Side([1.0, 0.5]);
    pub const BOTTOM_LEFT: Side = Side([0.0, 1.0]);
    pub const BOTTOM: Side = Side([0.5, 1.0]);
    pub const BOTTOM_RIGHT: Side = Side([1.0, 1.0]);
}

/// How the screen lies in a window. Nothing is ever stretched: a window of another shape is a larger screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    /// Pixels of the window for one of the screen.
    pub scale: f32,
    /// How large the screen is now, at least 640 x 480.
    pub size: [f32; 2],
}

impl Layout {
    pub fn of(window: (u32, u32)) -> Layout {
        let window = [window.0.max(1) as f32, window.1.max(1) as f32];
        let scale = (window[0] / SCREEN[0]).min(window[1] / SCREEN[1]);
        Layout { scale, size: window.map(|side| side / scale) }
    }

    /// On a window wider than 16 to 9 nothing goes further to the sides than on one of that shape: the eye should not have to wander.
    pub fn shift(&self, side: Side) -> [f32; 2] {
        let [width, height] = self.size;
        let beside = ((width - height * 16.0 / 9.0) / 2.0).max(0.0);
        [beside + (width - 2.0 * beside - SCREEN[0]) * side.0[0], (height - SCREEN[1]) * side.0[1]]
    }
}

/// How near something is. What is farther never covers what is nearer, in whichever order they are drawn: the original leaves
/// this to the depth of the picture, and so do we.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    Front,
    Between,
    /// The names over the pigs, which go behind all instruments.
    Behind,
}

impl Layer {
    pub fn depth(self) -> f32 {
        match self {
            Layer::Front => 0.0,
            Layer::Between => 0.25,
            Layer::Behind => 0.5,
        }
    }
}

pub type Colour = [u8; 4];
pub const WHITE: Colour = [255; 4];
/// The dark glass behind the pages.
pub const DIM: Colour = [0, 0, 0, 0x80];

pub fn opaque([red, green, blue]: [u8; 3]) -> Colour {
    [red, green, blue, 255]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// On the screen.
    pub at: [f32; 2],
    /// In pixels of the sheet with all pictures.
    pub from: [f32; 2],
    pub colour: Colour,
}

/// The corners go round. Two triangles: 0, 1, 2 and 0, 2, 3.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    pub corners: [Corner; 4],
    pub layer: Layer,
}

/// A picture lies turned over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mirror {
    pub sideways: bool,
    pub upside_down: bool,
}

impl Mirror {
    pub const NONE: Mirror = Mirror { sideways: false, upside_down: false };
    pub const SIDEWAYS: Mirror = Mirror { sideways: true, upside_down: false };
    pub const UPSIDE_DOWN: Mirror = Mirror { sideways: false, upside_down: true };
}

/// Left, top, width, height.
pub type Rect = [f32; 4];

/// Gathers what is to be drawn, in the order the original names it, and gives it back in the order in which it draws. Inside a
/// group the original draws the last thing named first, so what is named first lies on top.
pub struct Painter<'a> {
    art: &'a Art,
    pub layout: Layout,
    shift: [f32; 2],
    /// Things that stand in the world.
    marks: Vec<Quad>,
    pictures: Vec<Quad>,
    /// One entry for each text, so that the letters of a text keep their order.
    texts: Vec<Vec<Quad>>,
    ground: Vec<Quad>,
    /// Copied over the finished picture, in the order named.
    copies: Vec<Quad>,
}

/// To which of the groups something goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Marks,
    Pictures,
    Ground,
    Copies,
}

impl<'a> Painter<'a> {
    pub fn new(art: &'a Art, layout: Layout) -> Painter<'a> {
        Painter { art, layout, shift: [0.0; 2], marks: Vec::new(), pictures: Vec::new(), texts: Vec::new(), ground: Vec::new(), copies: Vec::new() }
    }

    pub fn art(&self) -> &'a Art {
        self.art
    }

    /// How large the window is, in the points of the original.
    pub fn window(&self) -> [f32; 2] {
        self.layout.size
    }

    /// What follows counts from the corner of the window.
    pub fn whole_window(&mut self) {
        self.shift = [0.0; 2];
    }

    /// What follows belongs to this edge.
    pub fn side(&mut self, side: Side) {
        self.shift = self.layout.shift(side);
    }

    pub fn quad(&mut self, group: Group, mut quad: Quad) {
        for corner in &mut quad.corners {
            corner.at = [corner.at[0] + self.shift[0], corner.at[1] + self.shift[1]];
        }
        match group {
            Group::Marks => self.marks.push(quad),
            Group::Pictures => self.pictures.push(quad),
            Group::Ground => self.ground.push(quad),
            Group::Copies => self.copies.push(quad),
        }
    }

    /// The place nearest to this one, across or down, that is a whole pixel of the window.
    fn whole(&self, at: f32, axis: usize) -> f32 {
        let scale = self.layout.scale;
        ((at + self.shift[axis]) * scale).round() / scale - self.shift[axis]
    }

    /// A text, letter by letter. It begins at a whole pixel of the window, so that it stays sharp.
    pub fn text(&mut self, mut letters: Vec<Quad>) {
        let Some(first) = letters.first() else { return };
        let by = [0, 1].map(|i| self.whole(first.corners[0].at[i], i) + self.shift[i] - first.corners[0].at[i]);
        for corner in letters.iter_mut().flat_map(|quad| &mut quad.corners) {
            corner.at = [corner.at[0] + by[0], corner.at[1] + by[1]];
        }
        self.texts.push(letters);
    }

    /// A whole picture, stretched to a place. One in hard points that stands alone begins at a whole pixel of the window, as a text does.
    pub fn picture(&mut self, group: Group, picture: Picture, mut place: Rect, colour: Colour, layer: Layer, mirror: Mirror) {
        if self.art.begins_at_a_pixel(picture) {
            for i in [0, 1] {
                place[i] = self.whole(place[i], i);
            }
        }
        if let Some(quad) = self.art.quad(picture, place, colour, layer, mirror) {
            self.quad(group, quad);
        }
    }

    /// A picture of the instruments as large as it is.
    pub fn piece(&mut self, picture: Picture, at: [f32; 2], colour: Colour, layer: Layer) {
        let [width, height] = self.art.size(picture);
        self.picture(Group::Pictures, picture, [at[0], at[1], width, height], colour, layer, Mirror::NONE);
    }

    pub fn copy(&mut self, picture: Picture, at: [f32; 2]) {
        let [width, height] = self.art.size(picture);
        self.picture(Group::Copies, picture, [at[0], at[1], width, height], WHITE, Layer::Front, Mirror::NONE);
    }

    /// Plain colour, one for the top and one for the bottom.
    pub fn plain(&mut self, place: Rect, top: Colour, bottom: Colour, layer: Layer) {
        if let Some(mut quad) = self.art.quad(Picture::Plain, place, top, layer, Mirror::NONE) {
            (quad.corners[2].colour, quad.corners[3].colour) = (bottom, bottom);
            self.quad(Group::Pictures, quad);
        }
    }

    /// Everything in the order in which it is drawn.
    pub fn finish(self) -> Vec<Quad> {
        let Painter { marks, pictures, texts, ground, copies, .. } = self;
        let texts = texts.into_iter().rev().flatten();
        marks.into_iter().chain(pictures.into_iter().rev()).chain(texts).chain(ground).chain(copies).collect()
    }
}

/// Four corners that need not be a rectangle, with a whole picture on them.
pub fn turned(art: &Art, picture: Picture, at: [[f32; 2]; 4], colour: Colour, layer: Layer) -> Option<Quad> {
    let mut quad = art.quad(picture, [0.0; 4], colour, layer, Mirror::NONE)?;
    for (corner, at) in quad.corners.iter_mut().zip(at) {
        corner.at = at;
    }
    Some(quad)
}

/// The four corners of a strip that is turned about a point. The strip goes from `along[0]` to `along[1]` away from the point,
/// and lies `half` to both sides. Without a turn it points down.
pub fn strip(point: [f32; 2], angle: i32, along: [f32; 2], half: f32) -> [[f32; 2]; 4] {
    let (sin, cos) = radians(angle).sin_cos();
    [(along[0], half), (along[1], half), (along[1], -half), (along[0], -half)]
        .map(|(far, across)| [point[0] + across * cos - far * sin, point[1] + across * sin + far * cos])
}

/// Angles are counted in 4096ths of a full turn.
pub fn radians(angle: i32) -> f32 {
    (angle & 0xfff) as f32 * (std::f32::consts::TAU / 4096.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_window_only_adds_room() {
        let layout = Layout::of((1920, 1080));
        assert_eq!(layout.scale, 2.25);
        assert!((layout.size[0] - 853.333).abs() < 0.01 && layout.size[1] == 480.0);
        assert!((layout.shift(Side::TOP_RIGHT)[0] - 213.333).abs() < 0.01);
        assert!((layout.shift(Side::MIDDLE)[0] - 106.666).abs() < 0.01);
        assert_eq!(layout.shift(Side::BOTTOM_LEFT), [0.0, 0.0]);
        // Wider than 16 to 9: as far from the middle as there.
        let wide = Layout::of((2560, 1080));
        let from_middle = |layout: Layout, side: Side| layout.shift(side)[0] - layout.shift(Side::MIDDLE)[0];
        for side in [Side::BOTTOM_LEFT, Side::TOP, Side::BOTTOM_RIGHT] {
            assert!((from_middle(wide, side) - from_middle(layout, side)).abs() < 0.01);
        }
        let same = Layout::of((640, 480));
        assert_eq!((same.scale, same.size), (1.0, SCREEN));
        let tall = Layout::of((640, 960));
        assert_eq!((tall.size, tall.shift(Side::BOTTOM)), ([640.0, 960.0], [0.0, 480.0]));
    }

    #[test]
    fn a_strip_turns() {
        let close = |a: [[f32; 2]; 4], b: [[f32; 2]; 4]| a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.001);
        assert!(close(strip([10.0, 20.0], 0, [-5.0, 0.0], 1.0), [[11.0, 15.0], [11.0, 20.0], [9.0, 20.0], [9.0, 15.0]]));
        // Three quarters round: level, and what lies before the point is to its left.
        assert!(close(strip([10.0, 20.0], 3072, [-5.0, 0.0], 1.0), [[5.0, 19.0], [10.0, 19.0], [10.0, 21.0], [5.0, 21.0]]));
    }

    #[test]
    fn what_is_named_first_lies_on_top() {
        let art = Art::for_tests(&[(Picture::Plain, 4, 4)]);
        let mut painter = Painter::new(&art, Layout::of((640, 480)));
        painter.plain([1.0, 0.0, 1.0, 1.0], WHITE, WHITE, Layer::Front);
        painter.plain([2.0, 0.0, 1.0, 1.0], WHITE, WHITE, Layer::Front);
        painter.copy(Picture::Plain, [3.0, 0.0]);
        let left: Vec<f32> = painter.finish().iter().map(|quad| quad.corners[0].at[0]).collect();
        assert_eq!(left, [2.0, 1.0, 3.0]);
    }
}
