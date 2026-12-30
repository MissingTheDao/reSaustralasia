//! What is written over things in the world: names and health of the pigs, crosses in the view from above, seconds over a
//! grenade. And the frames around the view: the telescope and the one from above.

use hogs_formats::archive::Archive;
use hogs_formats::model::read_models;
use hogs_formats::Files;
use hogs_sim::ammunition::{State as Fuse, Trigger};
use hogs_sim::body::Shape;
use hogs_sim::camera::way;
use hogs_sim::pig::{Ailments, Pig};
use hogs_sim::stage::State;
use hogs_sim::thing::{Kind, Thing};
use hogs_sim::world::{ThingId, World};

use super::art::{Face, Picture};
use super::instruments::pig_at_play;
use super::lens::Lens;
use super::list::{opaque, strip, turned, Colour, Corner, Group, Layer, Mirror, Painter, Quad, Rect, Side, SCREEN, WHITE};
use super::moving::Glide;
use super::text::{phrase_width, width, write, write_centred, Phrase, Texts, HEARTS};

/// The colour of a side by the number the battle has for it; the last for one without a nation.
pub fn side_colour(side: i32) -> [u8; 3] {
    const SIDES: [[u8; 3]; 8] =
        [[70, 240, 70], [70, 240, 240], [70, 70, 240], [255, 255, 255], [240, 70, 70], [240, 240, 70], [255, 32, 255], [0, 90, 0]];
    SIDES[usize::try_from(side).ok().filter(|&side| side < SIDES.len()).unwrap_or(SIDES.len() - 1)]
}

/// Spies and their like: other sides do not see them.
pub fn is_hidden(world: &World, pig: &Pig) -> bool {
    (8..=10).contains(&pig.rank) && pig.owner != Some(world.stage.at_play)
}

/// Movements in which it hangs on its parachute.
fn floats_down(pig: &Pig) -> bool {
    matches!(pig.stance.legs.movement, Some(5 | 6 | 0x4a))
}

// ---------------------------------------------------------------- names

/// The names of all pigs, which show as long as the camera stands still.
#[derive(Debug, Clone, Default)]
pub struct Names {
    /// The original takes every name to be as wide as a short one, and loses the end of a long one at the edge of the screen.
    pub stay_inside: bool,
    shown: Glide,
}

/// The place for a name and what is written there.
struct Label<'a> {
    pig: &'a Pig,
    id: ThingId,
    /// Around the pig itself, larger when it is near.
    body: Rect,
    text: Rect,
    spot: Spot,
}

/// Where a name stands: over its pig, or beside it with an arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    Above,
    UpperRight,
    UpperLeft,
    LowerLeft,
    LowerRight,
}

impl Spot {
    const BESIDE: [Spot; 4] = [Spot::UpperRight, Spot::UpperLeft, Spot::LowerLeft, Spot::LowerRight];
    const ALL: [Spot; 5] = [Spot::Above, Spot::UpperRight, Spot::UpperLeft, Spot::LowerLeft, Spot::LowerRight];

    fn text(self, body: Rect) -> Rect {
        const WIDTH: f32 = 70.0;
        const HEIGHT: f32 = 48.0;
        /// With the arrow.
        const MORE: f32 = 78.0;
        let [x, y, width, height] = body;
        let half = (width / 2.0).floor();
        let (middle, level) = (x + half, y + (height / 2.0).floor());
        match self {
            Spot::Above => [middle - 35.0, level - (height / 2.0).floor() - 48.0, WIDTH, HEIGHT],
            Spot::UpperRight => [middle + half + 5.0, level - 73.0, WIDTH, MORE],
            Spot::UpperLeft => [middle - half - 75.0, level - 73.0, WIDTH, MORE],
            Spot::LowerLeft => [middle - half - 75.0, level - 5.0, WIDTH, MORE],
            Spot::LowerRight => [middle + half + 5.0, level - 5.0, WIDTH, MORE],
        }
    }

    /// Where the arrow lies in the text's place, and where the words begin.
    fn arrow(self, [x, y, _, height]: Rect) -> Option<(Rect, Mirror, f32)> {
        const WIDTH: f32 = 44.0;
        const HEIGHT: f32 = 30.0;
        let right = x + 70.0 - WIDTH;
        let low = y + height - HEIGHT;
        match self {
            Spot::Above => None,
            Spot::UpperRight => Some(([x, low, WIDTH, HEIGHT], Mirror::NONE, y)),
            Spot::UpperLeft => Some(([right, low, WIDTH, HEIGHT], Mirror::SIDEWAYS, y)),
            Spot::LowerLeft => Some(([right, y, WIDTH, HEIGHT], Mirror { sideways: true, upside_down: true }, y + HEIGHT)),
            Spot::LowerRight => Some(([x, y, WIDTH, HEIGHT], Mirror::UPSIDE_DOWN, y + HEIGHT)),
        }
    }
}

/// How much of two places is common to both.
fn overlap(a: Rect, b: Rect) -> f32 {
    let [across, down] = [0, 1].map(|i| (a[i] + a[i + 2]).min(b[i] + b[i + 2]) - a[i].max(b[i]));
    if across < 1.0 || down < 1.0 { 0.0 } else { across * down }
}

fn sticks_out([x, y, width, height]: Rect, size: [f32; 2]) -> bool {
    x < 0.0 || y < 0.0 || x + width > size[0] || y + height > size[1]
}

/// Moves names that cover each other, or a pig, or go over the edge, to where there is room.
fn arrange(labels: &mut [Label], size: [f32; 2]) {
    let others = |i: usize, count: usize| (0..count).filter(move |&other| other != i);
    let count = labels.len();
    for i in 0..count {
        for other in others(i, count) {
            if overlap(labels[i].text, labels[other].body) == 0.0 && !sticks_out(labels[i].text, size) {
                continue;
            }
            // Nowhere without a pig behind it: then over its own pig again.
            let is_free = |text: Rect| !sticks_out(text, size) && others(i, count).all(|other| overlap(text, labels[other].body) == 0.0);
            let spot = Spot::BESIDE.into_iter().find(|spot| is_free(spot.text(labels[i].body))).unwrap_or(Spot::Above);
            (labels[i].spot, labels[i].text) = (spot, spot.text(labels[i].body));
        }
    }
    for i in 0..count {
        for other in others(i, count) {
            if overlap(labels[i].text, labels[other].text) == 0.0 && !sticks_out(labels[i].text, size) {
                continue;
            }
            let covered = |spot: Spot| -> f32 {
                let text = spot.text(labels[i].body);
                others(i, count).map(|other| overlap(text, labels[other].text) + overlap(text, labels[other].body)).sum()
            };
            let free = Spot::ALL.into_iter().find(|&spot| covered(spot) == 0.0 && !sticks_out(spot.text(labels[i].body), size));
            // The first of those that cover the least.
            let least = || Spot::ALL.into_iter().reduce(|best, spot| if covered(spot) < covered(best) { spot } else { best });
            let spot = free.or_else(least).unwrap_or(Spot::Above);
            (labels[i].spot, labels[i].text) = (spot, spot.text(labels[i].body));
        }
    }
}

/// What the names need beside the world.
pub struct View<'a> {
    pub texts: &'a Texts,
    pub lens: &'a Lens,
    /// Where things are between two steps.
    pub places: &'a dyn Fn(ThingId) -> [f32; 3],
}

impl Names {
    pub fn step(&mut self, world: &World) {
        const MOST: f32 = 255.0;
        let shown = self.shown.now();
        self.shown.step(if world.camera.is_still { (shown + 25.0).min(MOST) } else { (shown - 40.0).max(0.0) });
    }

    pub fn draw(&self, painter: &mut Painter, world: &World, view: &View, part: f32) {
        painter.whole_window();
        // Pigs that come down show their names in any case.
        if world.camera.mode != way::ABOVE {
            for &id in world.pigs.iter().filter(|&&id| matches!(&world.thing(id).kind, Kind::Pig(pig) if floats_down(pig))) {
                for label in labels(world, view, painter.layout.size, &[id]) {
                    write_label(painter, world, view, &label, 255, self.stay_inside);
                }
            }
        }
        if self.shown.is_zero() {
            return;
        }
        let mut labels = labels(world, view, painter.layout.size, &world.pigs);
        if !matches!(world.camera.mode, way::ABOVE | way::OVERVIEW) {
            arrange(&mut labels, painter.layout.size);
        }
        let density = self.shown.at(part) as u8;
        for label in labels.iter().rev() {
            write_label(painter, world, view, label, density, self.stay_inside);
        }
    }
}

/// The pigs that can have a name, the farthest first.
fn labels<'a>(world: &'a World, view: &View, size: [f32; 2], pigs: &[ThingId]) -> Vec<Label<'a>> {
    /// The square around a pig is so large at a distance of 1.
    const NEAR: f32 = 182_400.0;
    let mut seen = Vec::new();
    for &id in pigs {
        let thing = world.thing(id);
        let Kind::Pig(pig) = &thing.kind else { continue };
        let is_there = (!pig.has_drawn || floats_down(pig)) && (thing.active || pig.inside.is_some()) && !is_hidden(world, pig);
        if !is_there || !speaks_for_its_crew(world, id, pig) {
            continue;
        }
        let Some(at) = view.lens.see((view.places)(id)) else { continue };
        let [x, y, ahead] = at;
        if ahead < 1.0 || !(1.0..size[0]).contains(&x) || !(1.0..size[1]).contains(&y) {
            continue;
        }
        let side = (NEAR / ahead).floor();
        let half = (side / 2.0).floor();
        let body = [x - half, y - half, side, side];
        seen.push((ahead, Label { pig, id, body, text: [x - 35.0, y - half - 48.0, 70.0, 48.0], spot: Spot::Above }));
    }
    seen.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    seen.into_iter().map(|(_, label)| label).collect()
}

/// Of several pigs in one vehicle or building only the first has a name.
fn speaks_for_its_crew(world: &World, id: ThingId, pig: &Pig) -> bool {
    if !Pig::ABOARD.contains(&pig.state) {
        return true;
    }
    shell(world, pig).is_some_and(|thing| match &thing.kind {
        Kind::Vehicle(vehicle) => vehicle.crew.first() == Some(&id),
        Kind::Building(building) => building.crew.first() == Some(&id),
        _ => false,
    })
}

/// What it sits in.
fn shell<'a>(world: &'a World, pig: &Pig) -> Option<&'a Thing> {
    pig.inside.filter(|&id| world.exists(id)).map(|id| world.thing(id))
}

fn write_label(painter: &mut Painter, world: &World, view: &View, label: &Label, density: u8, stays_inside: bool) {
    const LINE: f32 = 26.0;
    const DEAD: i32 = 271;
    const ARROW: u8 = 4;
    let colour = side_colour(label.pig.side);
    let faint = |[red, green, blue]: [u8; 3]| [red, green, blue, density];
    let arrow = label.spot.arrow(label.text);
    let [x, y, across, _] = label.text;
    let y = arrow.map_or(y, |(_, _, y)| y);
    let line = |painter: &mut Painter, phrase: Phrase, y: f32| {
        let width = phrase_width(painter.art(), Face::Small, &phrase);
        let left = x + ((across - width) / 2.0).trunc();
        let left = if stays_inside { left.min(painter.layout.size[0] - width).max(0.0) } else { left };
        write(painter, Face::Small, &phrase, [left, y], Layer::Behind);
    };
    let (name, health) = name_and_health(world, view.texts, label);
    line(painter, vec![(faint(colour), name)], y);
    if !world.battle.training {
        let phrase = if health > 0 {
            let heart = HEARTS.start + ((world.battle.clock >> 4) & 3) as u8;
            vec![(faint(heart_colour(label.pig)), vec![heart, b' ']), (faint(colour), health.to_string().into_bytes())]
        } else {
            vec![(faint(colour), view.texts.get(DEAD).to_vec())]
        };
        line(painter, phrase, y + LINE);
    }
    if let (Some((place, mirror, _)), 255) = (arrow, density) {
        painter.picture(Group::Pictures, Picture::Panel(ARROW), place, opaque(colour), Layer::Behind, mirror);
    }
}

fn heart_colour(pig: &Pig) -> [u8; 3] {
    /// The two kinds of illness that show, beside being stunned.
    const FIRST: u8 = 1;
    const FOURTH: u8 = 8;
    match pig.ailments.sorts {
        sorts if sorts & FIRST != 0 => [230, 100, 230],
        sorts if sorts & Ailments::STUNNED != 0 => [100, 100, 230],
        sorts if sorts & FOURTH != 0 => [100, 230, 100],
        _ => [255, 8, 100],
    }
}

/// A pig's name and its rank take turns. One that sits in something has that thing's name and health.
fn name_and_health(world: &World, texts: &Texts, label: &Label) -> (Vec<u8>, i32) {
    const VEHICLES: [i32; 7] = [90, 91, 92, 94, 95, 89, 93];
    const BUILDINGS: [i32; 6] = [82, 83, 84, 85, 87, 88];
    let pig = label.pig;
    let kind = |row: &[i32], sort: i32| usize::try_from(sort).ok().and_then(|sort| row.get(sort)).copied().unwrap_or(0);
    if Pig::ABOARD.contains(&pig.state) {
        if let Some(thing) = shell(world, pig) {
            let name = match &thing.kind {
                Kind::Vehicle(vehicle) => kind(&VEHICLES, vehicle.sort),
                Kind::Building(building) => kind(&BUILDINGS, building.sort),
                _ => 0,
            };
            return (texts.get(name).to_vec(), thing.health >> 7);
        }
    }
    let health = world.thing(label.id).health >> 7;
    let name = if world.battle.clock & 0x80 != 0 { texts.of_menus(pig.name) } else { texts.get(rank_text(world, pig.rank)) };
    (name.to_vec(), health)
}

/// Number of the text with a rank's name. In battles of several sides two callings are called otherwise.
fn rank_text(world: &World, rank: i32) -> i32 {
    match rank {
        0 if world.battle.sides != 1 => 80,
        4 if world.battle.sides != 1 => 81,
        _ => 63 + rank,
    }
}

// ---------------------------------------------------------------- crosses, seconds

/// In the view from above a cross stands for each pig. That of the pig at play blinks.
pub fn draw_crosses(painter: &mut Painter, world: &World, view: &View) {
    const SIDES: [[u8; 3]; 7] = [[0, 128, 0], [96, 255, 255], [0, 0, 255], [128, 128, 128], [255, 0, 0], [255, 255, 0], [0, 39, 211]];
    if world.camera.mode != way::ABOVE {
        return;
    }
    painter.whole_window();
    for &id in &world.pigs {
        let thing = world.thing(id);
        let Kind::Pig(pig) = &thing.kind else { continue };
        let is_at_play = world.stage.players.get(world.stage.at_play).is_some_and(|seat| seat.pig == Some(id));
        let is_seen = if is_at_play { world.battle.clock & 0x40 == 0 } else { !is_hidden(world, pig) };
        if pig.state == Pig::GONE || !(thing.active || pig.inside.is_some()) || !is_seen {
            continue;
        }
        let mut place = (view.places)(id);
        if let Shape::Box { half, .. } = &thing.body.shape {
            place[1] -= half.y;
        }
        let Some([x, y, _]) = view.lens.see(place) else { continue };
        let colour = usize::try_from(pig.side).ok().and_then(|side| SIDES.get(side)).copied().unwrap_or([255; 3]);
        painter.picture(Group::Marks, Picture::Cross, [x - 11.0, y - 11.0, 22.0, 22.0], opaque(colour), Layer::Behind, Mirror::NONE);
    }
}

/// Seconds until something bursts, over all that has a fuse.
pub fn draw_seconds(painter: &mut Painter, world: &World, view: &View) {
    const ABOVE: f32 = 100.0;
    const STEPS: i32 = 25;
    painter.whole_window();
    for &id in &world.order {
        let thing = world.thing(id);
        let Kind::Ammunition(shot) = &thing.kind else { continue };
        if !thing.active {
            continue;
        }
        let words = match shot.state {
            Fuse::Waits(Trigger::Fuse) => ((shot.life - shot.driven_for) / STEPS + 1).to_string(),
            Fuse::Waits(Trigger::Time) => "!".to_string(),
            _ => continue,
        }
        .into_bytes();
        let art = painter.art();
        let mut place = (view.places)(id);
        // Meant to centre the words, but it moves them in the world and not on the screen.
        place[0] -= (width(art, Face::Small, &words) / 2.0).floor();
        place[1] += ABOVE;
        if let Some([x, y, _]) = view.lens.see(place) {
            write(painter, Face::Small, &vec![(WHITE, words)], [x, y - 8.0], Layer::Behind);
        }
    }
}

// ---------------------------------------------------------------- frames around the view

/// The black around the view through a telescope, as the triangles of a model of the game.
#[derive(Debug, Clone)]
pub struct Hole {
    triangles: Vec<[[f32; 2]; 3]>,
}

impl Hole {
    pub fn load(files: &dyn Files) -> Result<Hole, String> {
        const NAME: &str = "chars/sight.mad";
        /// How large it is drawn, and how far above the middle.
        const SIZE: f32 = 0.8;
        const LIFT: f32 = 9.0;
        let bytes = files.read(NAME)?;
        let models = Archive::read(&bytes).and_then(|archive| read_models(&archive)).map_err(|e| format!("{NAME}: {e}"))?;
        let model = models.first().ok_or_else(|| format!("{NAME}: no model"))?;
        let place = |corner: usize| {
            let [_, down, right] = model.corners[corner].place.map(f32::from);
            [right * SIZE + SCREEN[0] / 2.0, down * SIZE + SCREEN[1] / 2.0 - LIFT]
        };
        Ok(Hole { triangles: model.triangles.iter().map(|face| face.corners.map(&place)).collect() })
    }

    /// The view through a sight. In a vehicle or building one looks through a slit.
    pub fn draw(&self, painter: &mut Painter, world: &World) {
        const BLACK: Colour = [0, 0, 0, 255];
        const WALL: f32 = 240.0;
        const CROSS_HAIRS: u8 = 24;
        if !matches!(world.camera.mode, way::SIGHT | way::GUN_SIGHT) {
            return;
        }
        let size = painter.layout.size;
        painter.side(Side::MIDDLE);
        painter.piece(Picture::Dash(CROSS_HAIRS), [296.0, 216.0], WHITE, Layer::Front);
        if pig_at_play(world).is_some_and(|pig| Pig::ABOARD.contains(&pig.state)) {
            // The slit stays as wide as it is, the walls reach to the edges.
            let [left, top] = painter.layout.shift(Side::MIDDLE);
            painter.plain([-left, -top, WALL + left, size[1]], BLACK, BLACK, Layer::Behind);
            painter.plain([SCREEN[0] - WALL, -top, WALL + left, size[1]], BLACK, BLACK, Layer::Behind);
            return;
        }
        let Some(plain) = painter.art().quad(Picture::Plain, [0.0; 4], BLACK, Layer::Between, Mirror::NONE) else { return };
        for triangle in &self.triangles {
            let [a, b, c] = triangle.map(|at| Corner { at: widened(at, size), ..plain.corners[0] });
            painter.quad(Group::Pictures, Quad { corners: [c, b, a, a], ..plain });
        }
    }
}

/// The model reaches a little over the edges of the usual screen. In a wider one its outer corners move on.
fn widened([x, y]: [f32; 2], size: [f32; 2]) -> [f32; 2] {
    let on = |at: f32, side: f32, now: f32| {
        let more = (now - side) / 2.0;
        if at < 0.0 { at - more } else if at > side { at + more } else { at }
    };
    [on(x, SCREEN[0], size[0]), on(y, SCREEN[1], size[1])]
}

/// The view from above in which a place on the ground is chosen: a ring in the middle, and an arrow that shows from where
/// something will come.
pub fn draw_target(painter: &mut Painter, world: &World, heading: f32) {
    /// Comes to the place by itself, without a direction.
    const HOMING: i32 = 0x22;
    const RING: u8 = 1;
    const MIDDLE: [f32; 2] = [320.0, 240.0];
    if world.camera.mode != way::ABOVE || world.stage.state != State::Normal {
        return;
    }
    painter.side(Side::MIDDLE);
    if pig_at_play(world).is_some_and(|pig| pig.weapon != HOMING) {
        let angle = i32::from(world.stage.climb as u16) - 0x400 + heading as i32;
        for (picture, along, half) in [(2, [-85.0, -29.0], 13.0), (3, [30.0, 94.0], 17.0)] {
            let corners = strip(MIDDLE, angle, along, half);
            if let Some(quad) = turned(painter.art(), Picture::Panel(picture), corners, WHITE, Layer::Between) {
                painter.quad(Group::Pictures, quad);
            }
        }
    }
    painter.picture(Group::Pictures, Picture::Panel(RING), [280.0, 201.0, 80.0, 79.0], WHITE, Layer::Between, Mirror::NONE);
}

/// "DEMO", blinking.
pub fn draw_demo(painter: &mut Painter, world: &World, texts: &Texts) {
    const DEMO: i32 = 256;
    if world.stage.demo.is_some() && world.battle.clock & 0x40 != 0 {
        painter.side(Side::TOP);
        write_centred(painter, Face::Big, &vec![(WHITE, texts.get(DEMO).to_vec())], [320.0, 45.0], Layer::Front);
    }
}

#[cfg(test)]
mod tests {
    use hogs_sim::pig::Pig;

    use super::*;

    const SIZE: [f32; 2] = [640.0, 480.0];

    fn label(pig: &Pig, x: f32, y: f32) -> Label<'_> {
        let body = [x - 10.0, y - 10.0, 20.0, 20.0];
        Label { pig, id: ThingId(0), body, text: Spot::Above.text(body), spot: Spot::Above }
    }

    #[test]
    fn names_make_room_for_each_other() {
        let pig = Pig::default();
        let mut alone = [label(&pig, 300.0, 300.0)];
        arrange(&mut alone, SIZE);
        assert_eq!((alone[0].spot, alone[0].text), (Spot::Above, [265.0, 242.0, 70.0, 48.0]));
        // The second stands where the name of the first would be.
        let mut two = [label(&pig, 300.0, 300.0), label(&pig, 300.0, 270.0)];
        arrange(&mut two, SIZE);
        assert_eq!((two[0].spot, two[1].spot), (Spot::LowerLeft, Spot::Above), "above and beside it the second name is in the way");
        assert_eq!(overlap(two[0].text, two[1].text), 0.0);
        let mut at_edge = [label(&pig, 300.0, 20.0), label(&pig, 600.0, 300.0)];
        arrange(&mut at_edge, SIZE);
        assert_eq!((at_edge[0].spot, at_edge[1].spot), (Spot::LowerLeft, Spot::Above));
    }

    #[test]
    fn places_overlap_only_inside() {
        assert_eq!(overlap([0.0, 0.0, 10.0, 10.0], [8.0, 5.0, 10.0, 10.0]), 10.0);
        assert_eq!(overlap([0.0, 0.0, 10.0, 10.0], [10.0, 0.0, 10.0, 10.0]), 0.0);
    }

    #[test]
    fn the_hole_reaches_to_the_edges() {
        assert_eq!(widened([-329.0, 100.0], [1240.0, 480.0]), [-629.0, 100.0]);
        assert_eq!(widened([966.0, 639.0], [640.0, 960.0]), [966.0, 879.0]);
        assert_eq!(widened([129.0, 231.0], [1240.0, 960.0]), [129.0, 231.0]);
    }
}
