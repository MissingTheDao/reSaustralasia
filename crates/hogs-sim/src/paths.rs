//! The search for a way over the ground, around walls, water, mines and whatever stands about.
//!
//! In the shipped game the computer never gets a way out of this, because [`Way::seek`] asks its last question the wrong way
//! round. [`crate::computer::Computers::walk`] puts that right.

use std::ops::Range;

use crate::body::Shape;
use crate::ground::Ground;
use crate::math::{short, whole};
use crate::pickup::Sort;
use crate::pig::Pig;
use crate::thing::{Kind, Thing};
use crate::vehicle::Vehicle;
use crate::world::{ThingId, World};

/// Tiles along a side of the part of the map one can walk on, and the number of the first one.
const SIDE: i32 = 50;
const FIRST: i32 = 7;
/// The outermost of them, which nobody enters.
const EDGES: [i32; 2] = [FIRST, FIRST + SIDE - 1];
/// Places are counted from the corner of the map here.
const CORNER: i32 = 0x4000;
/// Turns a way can have at most.
pub const TURNS: i32 = 10;
/// Tiles that are tried in a row at most.
const LONGEST: usize = 32;
/// Hundredths of a second a search may take. The battle's clock stands still meanwhile, so that every PC finds the same way.
const PATIENCE: i32 = 8;
/// What ends a search instead: so many tiles are tried at most. Ways that were found took up to 458, searches for nothing up to 3681.
const MOST_TRIED: u32 = 20_000;

/// What is known about a tile. As long as one of the lower eight bits is set nobody walks there, unless a ramp leads over it.
mod mark {
    /// How many things stand there.
    pub const THINGS: u16 = 0xf;
    /// A mine, or the edge.
    pub const DANGER: u16 = 0x10;
    /// Ground of kind 11.
    pub const MUD: u16 = 0x20;
    pub const WATER: u16 = 0x40;
    pub const WALL: u16 = 0x80;
    pub const CLOSED: u16 = 0xff;
    /// Lies on the way that is being tried.
    pub const TRIED: u16 = 0x100;
    /// Can be reached from the start.
    pub const REACHED: u16 = 0x800;
    /// Water for a pig that goes through it: it counts as four tiles.
    pub const WADED: u16 = 0x4000;
    pub const RAMP: u16 = 0x8000;
    /// What is left of a tile when it has been tried.
    pub const KEPT: u16 = 0xe00;
}

/// The map as the search sees it. All computers share it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ways {
    pub cells: Vec<u16>,
    /// Rows along `x` and columns along `z` with ramps that are longer than two tiles. Elsewhere the search takes two tiles
    /// at once.
    pub rows: [bool; 64],
    pub columns: [bool; 64],
    /// The best way so far, from its end to its start, and the one that was found last.
    pub way: [[i16; 2]; TURNS as usize],
    pub candidate: [[i16; 2]; TURNS as usize],
}

impl Default for Ways {
    fn default() -> Self {
        let none = [[0; 2]; TURNS as usize];
        Ways { cells: vec![0; (SIDE * SIDE) as usize], rows: [false; 64], columns: [false; 64], way: none, candidate: none }
    }
}

/// One computer's search. Places are along `x` and `z`, counted from the corner of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Way {
    pub is_found: bool,
    /// The number of the turn it begins with. The end has number 0.
    pub turns: i32,
    /// How long it is, -1 for no way.
    pub length: i32,
    /// The place from which the straight line to the end was shorter than from the start, and the length of the first one.
    pub nearest: [i32; 2],
    pub nearest_length: i32,
    pub has_nearest: bool,
    pub from: [i32; 2],
    pub to: [i32; 2],
    /// More turns are not tried.
    pub most_turns: i32,
    pub candidate_turns: i32,
    pub best_turns: i32,
    pub until: i32,
    /// Tiles that were tried in this search.
    pub tried: u32,
    /// Something stood on the tile of the start.
    pub stands_in_something: bool,
}

/// What way is looked for.
#[derive(Debug, Clone, Copy)]
pub struct Wanted {
    pub to: [i32; 2],
    /// This does not stand in the way: one wants to get there.
    pub except: Option<ThingId>,
    pub most_turns: i32,
    /// Only if the end was open to the pig when the map was made.
    pub is_reachable: bool,
}

/// A tile on the way that is being tried.
#[derive(Debug, Clone, Copy, Default)]
struct Step {
    tile: [i32; 2],
    /// How one got there.
    by: [i32; 2],
    /// Which of the four directions is tried next, from 1 on.
    tries: i32,
    turns: i32,
}

fn is_open(cell: u16) -> bool {
    cell & mark::CLOSED == 0 || cell & mark::RAMP != 0
}

fn tile_of(at: i32) -> i32 {
    at >> 9
}

fn middle(tile: i32) -> i32 {
    tile * 0x200 + 0x100
}

/// Tiles lie behind each other row by row, and one past the end of a row is the first of the next.
fn index([x, z]: [i32; 2]) -> Option<usize> {
    let index = x - FIRST + (z - FIRST) * SIDE;
    (0..SIDE * SIDE).contains(&index).then_some(index as usize)
}

/// The same for places outside, which count for the nearest tile at the edge.
fn index_inside(tile: [i32; 2]) -> usize {
    let [x, z] = tile.map(|v| (v - FIRST).clamp(0, SIDE - 1));
    (x + z * SIDE) as usize
}

/// A radius as the search takes it.
fn radius(thing: &Thing) -> i32 {
    i32::from(whole(thing.body.shape.radius()) as u16)
}

fn from_corner(thing: &Thing) -> [i32; 2] {
    let [x, _, z] = thing.place();
    [x, z].map(|v| i32::from(v) + CORNER)
}

impl Ways {
    /// Beyond the map nothing is open. The original reads other memory there; its edges keep it from getting that far.
    fn cell(&self, tile: [i32; 2]) -> u16 {
        index(tile).map_or(mark::DANGER, |i| self.cells[i])
    }

    fn change(&mut self, tile: [i32; 2], change: impl FnOnce(u16) -> u16) {
        if let Some(i) = index(tile) {
            self.cells[i] = change(self.cells[i]);
        }
    }

    fn set(&mut self, tile: [i32; 2], mark: u16) {
        self.change(tile, |cell| cell | mark);
    }

    /// One thing more or less on a tile. No more than fifteen are counted.
    fn count(&mut self, tile: [i32; 2], comes: bool) {
        let cell = &mut self.cells[index_inside(tile)];
        let things = *cell & mark::THINGS;
        let things = if comes { (things + 1).min(mark::THINGS) } else { things.saturating_sub(1) };
        *cell = *cell & !mark::THINGS | things;
    }

    /// Counts a round thing on the tiles its edge goes through, somewhat larger than it is. What lies inside of a large
    /// one stays open.
    pub fn count_around(&mut self, [x, z]: [i32; 2], radius: i32, comes: bool) {
        const DISTANCE: i32 = 0x80;
        let mut across = radius + DISTANCE;
        for place in [[x, z + across], [x, z - across], [x + across, z], [x - across, z]] {
            self.count(place.map(tile_of), comes);
        }
        let mut last = [0, tile_of(across)];
        let (mut error, mut inwards, mut straight) = (1 - across, across * -2 + 5, 3);
        let mut along = 0;
        while along < across {
            if error < 0 {
                error += straight;
                inwards += 2;
            } else {
                across -= 1;
                error += inwards;
                inwards += 4;
            }
            straight += 2;
            along += 1;
            let now = [along, across].map(tile_of);
            if now == last {
                continue;
            }
            last = now;
            for [a, b] in [[along, across], [across, along]] {
                for place in [[x + a, z + b], [x + a, z - b], [x - a, z - b], [x - a, z + b]] {
                    self.count(place.map(tile_of), comes);
                }
            }
        }
    }

    /// What a tile is by itself.
    fn mark_ground(&mut self, ground: &Ground, tile: [i32; 2], water: u16) {
        let [x, z] = tile;
        let [at_x, at_z] = tile.map(|v| ((v - 32) * 0x200) as i16);
        let known = ground.tile(at_x, at_z);
        let mut marks = 0;
        for (is_so, mark) in [
            (known.wall.is_some(), mark::WALL),
            (known.water, water),
            (known.mine.is_some(), mark::DANGER),
            (known.kind == 11, mark::MUD),
            (EDGES.contains(&x) || EDGES.contains(&z), mark::DANGER),
        ] {
            if is_so {
                marks |= mark;
            }
        }
        self.set(tile, marks);
    }

    /// Looks at the whole map with the eyes of the pig at play.
    pub fn survey(&mut self, world: &World, me: ThingId) {
        self.cells.fill(0);
        for &id in &world.order {
            self.count_scenery(world, me, id);
        }
        let pig = pig(world, me);
        let is_timid = pig.rank < 14 && pig.rank != Pig::SPY || world.battle.sides > 1;
        let water = if is_timid { mark::WATER } else { mark::WADED };
        for tile in tiles() {
            if self.cell(tile) & mark::RAMP == 0 {
                self.mark_ground(&world.ground, tile, water);
            } else {
                self.count(tile, false);
            }
        }
        if !matches!(pig.rank, 4..=7) && pig.rank < 15 {
            self.misjudge_mines();
        }
        self.find_bridges();
    }

    /// Things that stay where they are while a pig walks.
    fn count_scenery(&mut self, world: &World, me: ThingId, id: ThingId) {
        let (me, thing) = (world.thing(me), world.thing(id));
        if !thing.active {
            return;
        }
        let on_foot = !matches!(&me.kind, Kind::Pig(pig) if pig.state == Pig::ABOARD[0]);
        let ([_, height, _], [_, eyes, _]) = (thing.place(), me.place());
        let (above, reach) = (i32::from(height) - i32::from(eyes), radius(me));
        let place = from_corner(thing);
        let tile = place.map(tile_of);
        let counted = match &thing.kind {
            Kind::Pig(_) | Kind::Vehicle(_) | Kind::Building(_) | Kind::Effect(_) | Kind::Fish(_) | Kind::Marker(_) | Kind::Passive => None,
            Kind::Pickup(pickup) => (pickup.sort == Sort::Medal).then(|| radius(thing)),
            Kind::Ammunition(_) => Some(radius(thing)),
            Kind::Scenery(scenery) => match thing.number - crate::scenery::sort::FIRST {
                // Pieces of bridges: from below one stands before them, on them one walks.
                2 | 6 | 7 | 11 => {
                    if on_foot && above <= -reach {
                        self.set(tile, mark::RAMP);
                    }
                    (above <= reach).then(|| radius(thing) + 0x100)
                }
                4 | 9 if on_foot && above <= -reach => {
                    self.set(tile, mark::RAMP);
                    None
                }
                4 | 9 => Some(radius(thing)),
                0x6e..=0x7a | 0x91..=0x9d => (!scenery.rests).then(|| radius(thing)),
                _ => {
                    let half = match thing.body.shape {
                        Shape::Box { half, .. } => (whole(half.x) as i32).max(whole(half.z) as i32),
                        _ => 0,
                    };
                    Some(half * 14 / 10)
                }
            },
        };
        if let Some(radius) = counted {
            self.count_around(place, radius, true);
        }
    }

    /// Most ranks see a single mine not at all, and a field of them larger than it is.
    pub fn misjudge_mines(&mut self) {
        let is_danger = |cell: u16| cell & mark::DANGER != 0;
        for [x, z] in tiles().filter(|tile| !tile.iter().any(|v| EDGES.contains(v))) {
            if !is_danger(self.cell([x, z])) {
                continue;
            }
            let around = (-1..=1).flat_map(|down| (-1..=1).map(move |along| [x + along, z + down]));
            let count = around.filter(|&tile| is_danger(self.cell(tile))).count();
            if (x + z) & 1 != 0 && count > 4 {
                for [along, down] in [[1, 1], [1, -1], [-1, 1], [-1, -1]] {
                    self.set([x + along, z + down], mark::DANGER);
                }
            } else if count == 1 {
                self.change([x, z], |cell| cell & !mark::DANGER);
            }
        }
    }

    pub fn find_bridges(&mut self) {
        let is_long = |ways: &Ways, tile: &dyn Fn(i32) -> [i32; 2]| {
            let mut length = 0;
            walkable().any(|v| {
                length = if ways.cell(tile(v)) & mark::RAMP != 0 { length + 1 } else { 0 };
                length > 2
            })
        };
        for line in walkable() {
            self.rows[line as usize] = is_long(self, &|x| [x, line]);
            self.columns[line as usize] = is_long(self, &|z| [line, z]);
        }
    }

    /// Marks all that can be reached from a place, row by row. More than so many beginnings of rows are not remembered.
    pub fn flood(&mut self, from: [i32; 2]) {
        const ROOM: usize = 128;
        let mut beginnings = vec![from.map(tile_of)];
        while let Some([start, z]) = beginnings.pop() {
            for way in [1, -1] {
                let mut x = if way > 0 { start } else { start - 1 };
                let mut was_open = [false; 2];
                while is_open(self.cell([x, z])) && self.cell([x, z]) & mark::REACHED == 0 {
                    self.set([x, z], mark::REACHED);
                    for (was_open, beside) in was_open.iter_mut().zip([z + 1, z - 1]) {
                        if !is_open(self.cell([x, beside])) {
                            *was_open = false;
                        } else if !*was_open && beginnings.len() < ROOM {
                            beginnings.push([x, beside]);
                            *was_open = true;
                        }
                    }
                    x += way;
                }
            }
        }
    }

    /// The length of the straight line between two places in tiles, less than 0 if something stands in it.
    pub fn line(&self, [x, z]: [i32; 2], [to_x, to_z]: [i32; 2]) -> i32 {
        let (wide, deep) = ((to_x - x).abs(), (to_z - z).abs());
        let is_wide = deep < wide;
        // Always from the smaller number to the larger one, along the longer side.
        let (mut at, mut other, end, other_end) = match is_wide {
            true if to_x < x => (to_x, to_z, x, z),
            true => (x, z, to_x, to_z),
            false if to_z < z => (to_z, to_x, z, x),
            false => (z, x, to_z, to_x),
        };
        let (long, across) = if is_wide { (wide, deep) } else { (deep, wide) };
        let aside = if other_end <= other { -1 } else { 1 };
        // The original goes from point to point, one along the longer side and aside whenever the error says so. Here only the points are
        // looked at in which another tile begins. Where both ways are as good, a wide line goes aside and a deep one straight on.
        let turning = if is_wide { 0 } else { 1 };
        let [double, around] = [across, long].map(|v| i64::from(v) * 2);
        let first = double - i64::from(long) - turning;
        // How many points went aside after so many, and after how many points it was so often for the first time.
        let asides = |points: i32| if points == 0 { 0 } else { ((first + double * i64::from(points - 1)).div_euclid(around) + 1).max(0) as i32 };
        let points_for = |asides: i32| ((around * i64::from(asides - 1) - first + double - 1).div_euclid(double) + 1) as i32;
        let all = end - at;
        let (start, start_other) = (at, other);
        let (mut length, mut is_blocked, mut points) = (0, false, 0);
        loop {
            let went = asides(points);
            (at, other) = (start + points, start_other + aside * went);
            let cell = self.cell(if is_wide { [at, other] } else { [other, at] }.map(tile_of));
            is_blocked |= !is_open(cell);
            length += if cell & mark::WADED != 0 { 4 } else { 1 };
            let mut next = points + 0x200 - (at & 0x1ff);
            if across > 0 {
                let to_side = if aside > 0 { 0x200 - (other & 0x1ff) } else { (other & 0x1ff) + 1 };
                next = next.min(points_for(went + to_side));
            }
            if next > all {
                break;
            }
            points = next;
        }
        if is_blocked { -length } else { length }
    }

    /// Where a turn of the best way lies on the map.
    pub fn turn(&self, number: i32) -> [i16; 2] {
        let place = usize::try_from(number).ok().and_then(|i| self.way.get(i)).copied().unwrap_or_default();
        place.map(|v| v.wrapping_sub(CORNER as i16))
    }
}

fn walkable() -> Range<i32> {
    FIRST..FIRST + SIDE
}

fn tiles() -> impl Iterator<Item = [i32; 2]> {
    walkable().flat_map(|z| walkable().map(move |x| [x, z]))
}

fn pig(world: &World, id: ThingId) -> &Pig {
    match &world.thing(id).kind {
        Kind::Pig(pig) => pig,
        other => panic!("not a pig: {other:?}"),
    }
}

impl Way {
    /// Begins at a place and looks at the map as it is now.
    pub fn new(world: &mut World, me: ThingId, from: [i32; 2]) -> Way {
        let mut way = Way { from, ..Way::default() };
        let mut ways = std::mem::take(&mut world.computers.ways);
        ways.survey(world, me);
        way.leave_start(&mut ways);
        ways.flood(from);
        world.computers.ways = ways;
        way
    }

    /// Begins at another place, on the map as it was.
    pub fn start_from(&mut self, world: &mut World, from: [i32; 2]) {
        let World { ground, computers, .. } = world;
        self.return_start(&mut computers.ways, ground);
        self.from = from;
        self.leave_start(&mut computers.ways);
    }

    /// The pig itself does not stand in its way.
    pub fn leave_start(&mut self, ways: &mut Ways) {
        let tile = self.from.map(tile_of);
        if ways.cell(tile) & mark::RAMP == 0 {
            ways.change(tile, |cell| cell & !(mark::DANGER | mark::MUD | mark::WATER | mark::WALL));
        }
        self.stands_in_something = ways.cell(tile) & mark::THINGS != 0;
        if self.stands_in_something {
            ways.count(tile, false);
        }
    }

    /// Puts back what the tile of the start was. Water is closed afterwards even for those who wade, and something stands
    /// there even if nothing did before.
    pub fn return_start(&mut self, ways: &mut Ways, ground: &Ground) {
        let tile = self.from.map(tile_of);
        if ways.cell(tile) & mark::RAMP == 0 {
            ways.mark_ground(ground, tile, mark::WATER);
        }
        self.stands_in_something = true;
        ways.count(tile, true);
    }

    /// Looks for a way. `passes` is told before every tile that is tried that time goes by.
    ///
    /// The last question should be whether the end is on the map. The shipped game asks it the wrong way round: only for an end outside
    /// of it a way is looked for. Callers keep their ends inside, so they never get one there.
    pub fn seek(&mut self, world: &mut World, wanted: Wanted, passes: &mut dyn FnMut(&mut World)) -> bool {
        let Wanted { to, except, most_turns, is_reachable } = wanted;
        (self.is_found, self.has_nearest, self.turns) = (false, false, 0);
        self.most_turns = most_turns.min(TURNS);
        if is_reachable && world.computers.ways.cell(to.map(tile_of)) & mark::REACHED == 0 {
            return false;
        }
        self.to = to;
        let [x, z] = to.map(|v| v & !0x1ff);
        let is_inside = x > 0xc00 && x < 0x7000 && z > 0xe00 && z < 0x7000;
        if is_inside != world.computers.walk {
            return false;
        }
        count_movable(world, except, true);
        (self.until, self.tried) = (world.battle.clock.wrapping_add(PATIENCE), 0);
        self.find(world, passes);
        self.turns = self.best_turns;
        count_movable(world, except, false);
        self.is_found
    }

    pub fn find(&mut self, world: &mut World, passes: &mut dyn FnMut(&mut World)) {
        const NONE: i32 = 99_999;
        let straight = world.computers.ways.line(self.from, self.to);
        (self.nearest, self.nearest_length, self.best_turns) = (self.from, straight.abs(), 0);
        if straight > 0 {
            let place = |v: [i32; 2]| v.map(|v| v as i16);
            let way = &mut world.computers.ways.way;
            (way[0], way[1]) = (place(self.to), place(self.from));
            (self.length, self.best_turns, self.is_found) = (straight, 1, true);
        } else {
            (self.length, self.is_found) = (NONE, false);
            for most in 2..=self.most_turns {
                let length = self.try_all(world, most, passes);
                if length > 0 && length < self.length {
                    let ways = &mut world.computers.ways;
                    ways.way = ways.candidate;
                    (self.length, self.is_found, self.best_turns) = (length, true, self.candidate_turns);
                }
            }
            if self.length == NONE {
                self.length = -1;
            }
        }
        // Compares one number of the place with both of the start.
        if self.nearest[0] == self.from[0] && self.nearest[0] == self.from[1] {
            self.nearest_length = -1;
        } else {
            self.has_nearest = true;
        }
    }

    /// Tries tile after tile with fewer than so many turns, and goes back where it gets no further. The length of the way,
    /// or 0.
    pub fn try_all(&mut self, world: &mut World, most: i32, passes: &mut dyn FnMut(&mut World)) -> i32 {
        let start = self.from.map(|v| tile_of(v) & 0xff);
        let mut steps = vec![Step { tile: start, tries: 1, ..Step::default() }];
        self.candidate_turns = 0;
        loop {
            passes(world);
            self.tried += 1;
            let has_time = (world.battle.clock as u32) < self.until as u32 && self.tried <= MOST_TRIED;
            let ways = &mut world.computers.ways;
            let step = steps[steps.len() - 1];
            if steps.len() < LONGEST && step.turns < most - 1 && has_time && can_enter(ways, &steps) {
                ways.set(step.tile, mark::TRIED);
                let place = step.tile.map(middle);
                let left = ways.line(place, self.to);
                // The length to beat stays that of the start.
                if left.abs() < self.nearest_length {
                    self.nearest = place;
                }
                if left > 0 {
                    steps.push(Step { tile: step.tile, turns: step.turns + 1, ..Step::default() });
                    return self.write_down(ways, &steps, left);
                }
                if let Some(next) = next_step(ways, step, self.to) {
                    steps.push(next);
                    continue;
                }
                ways.change(step.tile, |cell| cell & mark::KEPT);
            }
            steps.pop();
            let Some(before) = steps.last_mut() else { return 0 };
            before.tries += 1;
            world.computers.ways.change(before.tile, |cell| cell & mark::KEPT);
        }
    }

    /// Keeps the places where a way turns.
    fn write_down(&mut self, ways: &mut Ways, steps: &[Step], left: i32) -> i32 {
        ways.candidate[0] = self.to.map(|v| v as i16);
        let mut turns = steps[steps.len() - 1].turns;
        self.candidate_turns = turns;
        let mut count = 1;
        for step in steps[..steps.len() - 1].iter().rev() {
            ways.change(step.tile, |cell| cell & mark::KEPT);
            if step.turns != turns {
                ways.candidate[count] = step.tile.map(|v| middle(v) as i16);
                count += 1;
            }
            turns = step.turns;
        }
        left - 2 + steps.len() as i32 * 2
    }
}

/// Whether the last step leads to a tile that is open and was not tried before, over one that is open, too.
fn can_enter(ways: &Ways, steps: &[Step]) -> bool {
    let step = steps[steps.len() - 1];
    let ([x, z], [by_x, by_z]) = (step.tile, step.by);
    let cell = ways.cell(step.tile);
    // Nobody turns in the water.
    let turned = steps.len() > 1 && step.turns != steps[steps.len() - 2].turns;
    is_open(cell) && is_open(ways.cell([x - by_x / 2, z - by_z / 2])) && cell & mark::TRIED == 0 && !(cell & mark::WADED != 0 && turned)
}

/// The next tile from here: straight on if that leads to the end, then to the sides. It takes two tiles at once, except on
/// bridges.
fn next_step(ways: &Ways, step: Step, to: [i32; 2]) -> Option<Step> {
    let [x, z] = step.tile;
    let [end_x, end_z] = to.map(tile_of);
    let towards = |end: i32, at: i32| if end <= at { -1 } else { 1 };
    let (mut to_x, mut to_z) = (towards(end_x, x), towards(end_z, z));
    let is_long = |lines: &[bool; 64], at: i32| usize::try_from(at).is_ok_and(|at| lines.get(at) == Some(&true));
    if !is_long(&ways.columns, x + to_x) {
        to_x *= 2;
    }
    if !is_long(&ways.rows, z + to_z) {
        to_z *= 2;
    }
    let along_x = [to_x, 0];
    let along_z = [0, to_z];
    let back = |[x, z]: [i32; 2]| [-x, -z];
    // The directions in their order, and which of them needs no turn.
    let (order, straight) = match step.by {
        [0, 0] => (vec![along_x, along_z, back(along_x), back(along_z)], None),
        [0, by] if by == to_z => (vec![along_z, along_x, back(along_x)], Some(0)),
        [0, _] => (vec![along_x, back(along_z), back(along_x)], Some(1)),
        [by, _] if by == to_x => (vec![along_x, along_z, back(along_z)], Some(0)),
        _ => (vec![along_z, back(along_x), back(along_z)], Some(1)),
    };
    let number = usize::try_from(step.tries - 1).ok()?;
    let by = *order.get(number)?;
    let turns = step.turns + i32::from(straight != Some(number));
    Some(Step { tile: [(x + by[0]) & 0xff, (z + by[1]) & 0xff], by, tries: 1, turns })
}

/// Pigs, vehicles, buildings, medals and drums come into the map for one search only.
pub fn count_movable(world: &mut World, except: Option<ThingId>, comes: bool) {
    let mut ways = std::mem::take(&mut world.computers.ways);
    let me = world.battle.player.pig;
    let inside = me.and_then(|me| pig(world, me).inside);
    for &id in &world.order {
        let thing = world.thing(id);
        let is_counted = match &thing.kind {
            Kind::Vehicle(Vehicle { sort: 5 | 6, .. }) => false,
            Kind::Pig(_) | Kind::Vehicle(_) | Kind::Building(_) => ![me, inside, except].contains(&Some(id)),
            Kind::Pickup(pickup) => matches!(pickup.sort, Sort::Medal | Sort::Drum | Sort::GasDrum),
            _ => false,
        };
        if thing.active && is_counted {
            ways.count_around(from_corner(thing), radius(thing), comes);
        }
    }
    world.computers.ways = ways;
}

/// The place of a thing as a search wants its start.
pub fn start(world: &World, id: ThingId) -> [i32; 2] {
    let place = world.thing(id).body.place;
    [place.x, place.z].map(|v| i32::from(short(v)) + CORNER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Ways {
        Ways::default()
    }

    fn place(tile: [i32; 2]) -> [i32; 2] {
        tile.map(middle)
    }

    #[test]
    fn a_line_counts_its_tiles_and_what_stands_in_it() {
        let mut ways = open();
        assert_eq!(ways.line(place([10, 10]), place([14, 10])), 5);
        ways.set([12, 10], mark::WADED);
        assert_eq!(ways.line(place([14, 10]), place([10, 10])), 8);
        ways.set([11, 10], mark::WALL);
        assert_eq!(ways.line(place([10, 10]), place([14, 10])), -8);
    }

    /// Every point of a line, one after the other, as the original does it.
    fn point_by_point(ways: &Ways, [x, z]: [i32; 2], [to_x, to_z]: [i32; 2]) -> i32 {
        let (wide, deep) = ((to_x - x).abs(), (to_z - z).abs());
        let is_wide = deep < wide;
        let (mut at, mut other, end, other_end) = match is_wide {
            true if to_x < x => (to_x, to_z, x, z),
            true => (x, z, to_x, to_z),
            false if to_z < z => (to_z, to_x, z, x),
            false => (z, x, to_z, to_x),
        };
        let (long, across) = if is_wide { (wide, deep) } else { (deep, wide) };
        let mut error = across * 2 - long;
        let (mut length, mut is_blocked, mut last) = (0, false, None);
        loop {
            let tile = if is_wide { [at, other] } else { [other, at] }.map(tile_of);
            if last != Some(tile) {
                is_blocked |= !is_open(ways.cell(tile));
                length += if ways.cell(tile) & mark::WADED != 0 { 4 } else { 1 };
                last = Some(tile);
            }
            if at >= end {
                return if is_blocked { -length } else { length };
            }
            if error < i32::from(!is_wide) {
                error += across * 2;
            } else {
                other += if other_end <= other { -1 } else { 1 };
                error += (across - long) * 2;
            }
            at += 1;
        }
    }

    #[test]
    fn a_line_leaves_out_only_points_of_the_same_tile() {
        let mut random = crate::random::Random(7);
        let mut ways = open();
        for tile in tiles() {
            ways.set(tile, [0, 0, 0, 0, 0, 0, 0, 0, 0, mark::WADED, mark::WALL][random.below(11) as usize]);
        }
        for i in 0..20_000 {
            let mut place = || std::array::from_fn(|_| if i % 3 == 0 { middle(random.below(50) + FIRST) } else { random.below(0x7fff) });
            let from: [i32; 2] = place();
            let to: [i32; 2] = if i % 7 == 0 { [from[0] + i % 40, from[1] + i % 23] } else { place() };
            assert_eq!(ways.line(from, to), point_by_point(&ways, from, to), "{from:?} {to:?}");
        }
    }

    #[test]
    fn things_come_and_go() {
        let mut ways = open();
        ways.count_around(place([20, 20]), 0x300, true);
        assert_ne!(ways, open());
        ways.count_around(place([20, 20]), 0x300, false);
        assert_eq!(ways, open());
    }

    #[test]
    fn what_is_walled_in_is_not_reached() {
        let mut ways = open();
        for v in 20..=24 {
            for tile in [[20, v], [24, v], [v, 20], [v, 24]] {
                ways.set(tile, mark::WALL);
            }
        }
        ways.flood(place([22, 22]));
        assert_eq!(tiles().filter(|&tile| ways.cell(tile) & mark::REACHED != 0).count(), 9);
    }
}
