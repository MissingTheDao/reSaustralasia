//! How things come into the battle: pigs and the way back to life for the dead ones, buildings, vehicles, their guns, fish.

use crate::angles::{along, heading_and_rise};
use crate::body::{Body, Pull, Shape};
use crate::bones::Course;
use crate::contact::{Found, Search};
use crate::math::{radians, short, whole, Matrix, Vector};
use crate::motion::{self, movement, Act, Beats, Leap};
use crate::pig::{pig_mut, Ailments, Item, Load, Pig};
use crate::stage::State;
use crate::thing::{enter_cell, leave_cell, loosen_above, set_moving, set_resting, Kind, Marker, Thing};
use crate::vehicle::{self, building_mut, vehicle_mut, Building, Vehicle};
use crate::world::{ThingId, Wish, World};
use crate::{mines, mission, ranks};

/// Who a pig is: what the list of its squad says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Person {
    /// Number of its name, as a text.
    pub name: i32,
    /// Whose way of speaking it has, and which of the voices in that.
    pub voice: u8,
    pub speaker: u8,
    /// The next of the words it says when its turn begins, when it asks for help and when it leaves. The squad remembers them.
    pub next_word: u8,
    pub next_shout: u8,
    pub next_farewell: u8,
}

/// A pig that is to join the battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Newcomer {
    /// `None` for one that no squad knows.
    pub person: Option<Person>,
    pub rank: i32,
    /// The nation it fights for, which is what [`Pig::side`] holds.
    pub nation: i32,
    pub place: [i16; 3],
    /// Where it looks, in the game's steps.
    pub angle: i32,
    /// What the player sees; `None` for what its rank has.
    pub energy: Option<i16>,
    /// Begins the battle inside the nearest building.
    pub sheltered: bool,
    /// Stays out of the battle until its turn to come down.
    pub waits_in_air: bool,
    pub from_the_air: bool,
}

/// Everything has the same mass, a pig, a tank and a fish.
const MASS: f32 = 30.0;
/// Until the thing has got its box.
const NO_SHAPE: Shape = Shape::Ball { radius: 1.0 };

const SIDES: [i32; 3] = [0xa0, 0x140, 0xa0];

/// Grip and bounce of a pig that stands, in 4096ths.
const FIRM: [u16; 2] = [0x400, 0xa66];

/// The pictures of a change between movements are all over.
const NO_CHANGE: i32 = 4;

/// Its number is only for those that the map or the rules of coming back give one.
const NO_NUMBER: u16 = 0xffff;

/// What the eyes do when nothing moves them, by the way of speaking and the voice: every speaker has a character.
const USUAL_EYES: [[u8; 9]; 6] = [
    [3, 3, 2, 4, 0, 4, 0, 2, 1],
    [4, 3, 2, 0, 4, 0, 0, 4, 3],
    [0, 4, 3, 4, 2, 0, 0, 2, 3],
    [4, 2, 0, 3, 0, 4, 0, 2, 4],
    [4, 3, 1, 0, 4, 3, 0, 2, 3],
    [0, 1, 0, 3, 2, 2, 4, 3, 4],
];

pub fn usual_eyes(voice: u8, speaker: u8) -> u8 {
    USUAL_EYES.get(usize::from(voice)).and_then(|eyes| eyes.get(usize::from(speaker))).copied().unwrap_or(0)
}

/// Sets grip and bounce of its body, both in 4096ths.
pub fn set_firmness(world: &mut World, id: ThingId, [grip, bounce]: [u16; 2]) {
    pig_mut(world, id).firmness = [grip, bounce];
    let body = &mut world.thing_mut(id).body;
    (body.grip, body.bounce) = (f32::from(grip) * (1.0 / 4096.0), f32::from(bounce) * (1.0 / 4096.0));
}

/// Makes a pig that belongs to nobody yet.
pub fn pig(world: &mut World, newcomer: Newcomer) -> ThingId {
    let Newcomer { person, rank, nation, place, angle, energy, sheltered, waits_in_air, from_the_air } = newcomer;
    let person = person.unwrap_or_default();
    let worth = ranks::of(world, rank);
    let most_health = ranks::health(world, rank);
    let mut pig = Pig {
        name: person.name,
        side: nation,
        rank,
        most_health,
        speed: worth.speed,
        load: ranks::load(world, rank),
        voice: person.voice,
        speaker: person.speaker,
        usual_eyes: usual_eyes(person.voice, person.speaker),
        next_word: person.next_word,
        next_shout: person.next_shout,
        next_farewell: person.next_farewell,
        sheltered,
        left_as: 0xff,
        has_finished: true,
        on_ground: true,
        number: NO_NUMBER,
        goes_home_from: -1,
        blinks_for: NOT_YET as u8,
        mouth_for: NOT_YET,
        ..Pig::default()
    };
    // A pig comes with its feet on the ground already: no change from another movement is under way.
    pig.stance.legs = Course { movement: Some(movement::STAND), step: NO_CHANGE, ..Course::default() };
    pig.stance.trunk.step = NO_CHANGE;
    let mut body = Body::stiff(MASS, NO_SHAPE);
    body.resize(SIDES);
    body.pull(Pull::PigGravity);
    body.place = Vector::of(place);
    /// Pigs have no number in the list of all things.
    const NAMELESS: i32 = -1;
    let mut thing = Thing::new(NAMELESS, Kind::Pig(pig), body);
    thing.active = true;
    thing.health = energy.map_or(most_health, |energy| ranks::given_health(world, energy));
    thing.set_angles([0, angle & 0xfff, 0]);
    let id = world.add(thing);
    stand(world, id);
    set_firmness(world, id, FIRM);
    enter_cell(world, id);
    if waits_in_air {
        pig_mut(world, id).state_after = Pig::DEAD;
        put_aside(world, id);
    } else if from_the_air {
        let up = (world.random.draw() & 0x1ff) as i16 + 0xa00;
        world.thing_mut(id).raise(up);
        motion::float(world, id, false);
    }
    look_at_tiles(world, id);
    id
}

/// A pig joins the squad of a player, `owner` by its place in the row of players.
pub fn enlist(world: &mut World, owner: usize, by_computer: bool, newcomer: Newcomer) -> ThingId {
    if let Some(seat) = world.stage.players.get_mut(owner) {
        // The first pig says which nation the player leads.
        seat.nation.get_or_insert(newcomer.nation);
    }
    let id = pig(world, newcomer);
    let pig = pig_mut(world, id);
    (pig.owner, pig.by_computer) = (Some(owner), by_computer);
    id
}

/// Legs that stand, and a trunk that goes with them.
fn stand(world: &mut World, id: ThingId) {
    motion::start_legs(world, id, Act::once(movement::STAND));
    motion::start_trunk(world, id, Act { times: 0, ..Act::NONE });
}

/// Out of the battle until it comes down.
fn put_aside(world: &mut World, id: ThingId) {
    pig_mut(world, id).state = Pig::DEAD;
    let thing = world.thing_mut(id);
    thing.active = false;
    thing.body.hollow = true;
    thing.body.stop();
    set_resting(world, id);
}

/// Notes what the tiles around it look like, for the day its nose puts signs there.
pub(crate) fn look_at_tiles(world: &mut World, id: ThingId) {
    let [x, _, z] = world.thing(id).place();
    let mut pictures = [0; 9];
    for (i, tile) in mines::around([x, z].map(mines::tile)) {
        if let Some(at) = mines::index(tile) {
            pictures[i] = world.ground.tiles[at].picture;
        }
    }
    pig_mut(world, id).tiles_around = pictures;
}

/// A dead pig gets its life back, and what its rank carries, and waits high above one of its side's places until its turn
/// to come down.
pub fn come_back(world: &mut World, id: ThingId) {
    if world.camera.looks_at() == Some(id) {
        world.look_at(None);
    }
    let rank = pig_mut(world, id).rank;
    let (most_health, load) = (ranks::health(world, rank), ranks::load(world, rank));
    /// In 128ths. After the last regular round everybody comes back with next to nothing.
    const LITTLE: i32 = 0x80;
    let is_late = world.battle.last_round.is_some_and(|last| last <= world.battle.round);
    world.thing_mut(id).health = if is_late { LITTLE } else { most_health };
    let pig = pig_mut(world, id);
    pig.most_health = most_health;
    pig.load = load;
    forget(pig);
    stand(world, id);
    set_firmness(world, id, FIRM);

    let (mut place, mut angle) = ([0; 3], 0);
    if let Some(owner) = pig_mut(world, id).owner {
        world.thing_mut(id).body.hollow = false;
        (place, angle) = find_start(world, id, owner);
        world.thing_mut(id).body.hollow = true;
    }
    let [x, _, z] = place;
    /// It hangs a little above the ground until it comes down.
    const ABOVE: i16 = 0x40;
    let y = (world.ground.height(x, z) as i16).wrapping_add(ABOVE);
    let thing = world.thing_mut(id);
    thing.body.place = Vector::of([x, y, z]);
    thing.set_angles([0, angle & 0xfff, 0]);
    thing.last_seen = [x, z];
    enter_cell(world, id);
    // The pig that comes down next is found by this number.
    pig_mut(world, id).number = (world.battle.turn as u16).wrapping_add(1);
    put_aside(world, id);
    look_at_tiles(world, id);
    if !world.battle.training {
        world.wish(Wish::Scores { time: 400, priority: 5 });
    }
}

/// What the eyes and mouth of a pig wait for before it has spoken or blinked.
const NOT_YET: i8 = -1;

/// Everything that belongs to its last life. What it has done and which points it has stay, and also its fear.
fn forget(pig: &mut Pig) {
    pig.ailments = Ailments::default();
    pig.record.killed_in_life = 0;
    (pig.pain, pig.dies_in, pig.open_for) = (0, 0, 0);
    (pig.state, pig.state_after) = (0, 0);
    (pig.inside, pig.shot, pig.disguise) = (None, None, None);
    pig.is_disguised = false;
    (pig.waits_for, pig.told) = (0, 0);
    pig.leap = Leap::default();
    (pig.is_carried, pig.tumbles) = (false, false);
    (pig.opens_chute, pig.floats, pig.comes_down, pig.folds_chute) = (false, false, false, false);
    (pig.weapon, pig.shots, pig.holds, pig.chute) = (0, 0, 0, 0);
    (pig.has_drawn, pig.can_aim, pig.is_firing) = (false, false, false);
    (pig.charges, pig.keeps_firing, pig.strength) = (false, false, 0);
    (pig.rise, pig.target) = (0, [0; 3]);
    (pig.has_finished, pig.on_ground) = (true, false);
    (pig.swims_for, pig.slides_for) = (0, 0);
    pig.beats = Beats::default();
    (pig.passage, pig.blinks, pig.blinks_for, pig.mouth_for) = ([0; 2], false, NOT_YET as u8, NOT_YET);
    (pig.way_is_free, pig.jumped_ago, pig.climbed_ago) = (false, 0, 0);
    (pig.dodges, pig.dodged_in_vain) = (None, 0);
    (pig.near_vehicle, pig.near_building) = (None, None);
    (pig.was_struck, pig.pellets, pig.gases, pig.quiet_for) = (false, 0, 0, 0);
    (pig.strain, pig.spins, pig.fired_for, pig.fires_in) = (0, 0, 0, 0);
    (pig.touches_ground, pig.mines_laid, pig.target_heading) = (false, 0, 0);
    (pig.greets, pig.has_greeted, pig.greeting) = (false, false, 0);
    (pig.has_turned, pig.death_is_shown, pig.climbs_by, pig.passes) = (false, false, [0; 3], 0);
    pig.told_before = 0;
    (pig.turned_by, pig.jumps) = (0, 0);
    (pig.walked_by, pig.backed_by, pig.crept_by, pig.waded_by) = (0, 0, 0, 0);
}

/// Chooses one of the player's places by lot, and takes it. Where somebody is already, the pig gets another place of its
/// side and lands a little beside it.
pub fn find_start(world: &mut World, id: ThingId, owner: usize) -> ([i16; 3], i32) {
    const TRIES: i32 = 10;
    const BESIDE: i32 = 0x180;
    let mine: Vec<usize> = (0..world.starts.len()).filter(|&i| world.starts[i].side == owner).collect();
    // Without a place the original divides by zero. No map for several sides is without them.
    assert!(!mine.is_empty(), "a side without a place to start from");
    let mut choice = 0;
    for _ in 0..TRIES {
        choice = world.random.below(mine.len() as i32) as usize;
        if !world.starts[mine[choice]].is_taken {
            break;
        }
    }
    let is_occupied = stands_somebody(world, id, world.starts[mine[choice]].place);
    let is_free = !world.starts[mine[choice]].is_taken && !is_occupied;
    if !is_free {
        // The first of the others that is free, or simply the first of all, taken or not.
        choice = (0..mine.len()).find(|&other| other != choice && !world.starts[mine[other]].is_taken).unwrap_or(0);
    }
    let start = &mut world.starts[mine[choice]];
    start.is_taken = true;
    let (mut place, angle) = (start.place, start.angle);
    if !is_free {
        let [x, z] = along(BESIDE, world.random.draw() & 0xfff).map(|v| v as i16);
        let up = (world.random.draw() & 0x7f) as i16;
        place = [place[0].wrapping_add(x), place[1].wrapping_add(up), place[2].wrapping_add(z)];
    }
    pig_mut(world, id).start = Some(choice);
    leave_cell(world, id);
    (place, angle)
}

/// Whether another pig would touch this one if it stood at a place. Leaves it in the net there.
fn stands_somebody(world: &mut World, id: ThingId, place: [i16; 3]) -> bool {
    let before = std::mem::replace(&mut world.thing_mut(id).body.place, Vector::of(place));
    enter_cell(world, id);
    let body = world.thing(id).body.clone();
    let found = touched(world, id, body);
    world.thing_mut(id).body.place = before;
    found.meetings.iter().filter_map(|meeting| meeting.with).any(|other| other != id && matches!(world.thing(other).kind, Kind::Pig(_)))
}

/// What a body would touch as the one of this thing.
fn touched(world: &mut World, id: ThingId, mut body: Body) -> Found {
    let found = Search { world, me: id, is_burst: false, before: None, lifts: false }.all(&mut body);
    world.thing_mut(id).body.place = body.place;
    if let Some(surface) = found.surface {
        world.underfoot = surface;
    }
    found
}

/// A body that nothing moves: it only has a place and a shape.
fn standing(sides: [i32; 3]) -> Body {
    let mut body = Body { settles: false, ..Body::stiff(0.0, NO_SHAPE) };
    body.resize(sides);
    body
}

/// Weapons that belong to the thing itself and cannot be used until somebody sits in it.
fn own_load(items: &[(i32, i32)]) -> Load {
    Load(items.iter().map(|&(weapon, count)| Item { weapon, count, usable: false }).collect())
}

/// Buildings by their sort: health in what the player sees, how many pigs fit in, the sides.
const BUILDINGS: [(i32, i32, [i32; 3]); 6] = [
    (200, 1, [0x440, 0x400, 0x3c0]),
    (30, 2, [0x340, 0x180, 0x240]),
    (40, 4, [0x500, 0x180, 0x300]),
    (100, 2, [0x380, 0x1c0, 0x380]),
    (100, 3, [0x340, 0x180, 0x280]),
    (25, 1, [0x1c0, 0x140, 0x140]),
];

/// One by its number among all things.
pub fn building(world: &mut World, number: i32, place: [i16; 3], angle: i32) -> ThingId {
    const FIRST: i32 = 1;
    let sort = number - FIRST;
    let (health, seats, sides) = BUILDINGS[sort as usize];
    // The two with a gun on the roof, and the number of the gun.
    let (load, gun) = match sort {
        0 => (own_load(&[(0x27, 3), (0x28, 1), (0x29, 1), (0x2a, 1), (0x2b, 1), (0x2c, 1)]), Some(0xc)),
        3 => (own_load(&[(0x2d, 3), (0x2e, 3)]), Some(0xe)),
        _ => (Load::default(), None),
    };
    let mut body = standing(sides);
    (body.grip, body.bounce) = (0.6, 0.4);
    body.place = Vector::of(place);
    let mut thing = Thing::new(number, Kind::Building(Building { sort, seats, load, ..Building::default() }), body);
    thing.active = true;
    thing.health = health << 7;
    thing.set_angles([0, angle.wrapping_sub(0x400) & 0xfff, 0]);
    let id = world.add(thing);
    enter_cell(world, id);
    building_mut(world, id).tile = [place[0], place[2]].map(mines::tile);
    if let Some(gun) = gun {
        let gun = add_gun(world, id, gun, place, angle);
        building_mut(world, id).turret = Some(gun);
        carry_gun(world, id);
    }
    id
}

/// What is left of a building goes. Who was in it is thrown out.
pub fn building_goes(world: &mut World, id: ThingId) {
    for pig in world.pigs.clone() {
        let near = &mut pig_mut(world, pig).near_building;
        *near = near.filter(|&other| other != id);
    }
    mission::gone(world, id);
    for pig in building_mut(world, id).crew.clone() {
        throw_out(world, pig);
    }
    loosen_above(world, id, true);
}

/// Its gun goes with it. To be asked just before the building is taken out of the world.
pub fn building_ends(world: &mut World, id: ThingId) {
    if let Some(gun) = building_mut(world, id).turret.take() {
        world.thing_mut(gun).gone = true;
    }
}

/// A pig flies out of a vehicle or building that breaks, more or less towards the middle of the map.
pub fn throw_out(world: &mut World, id: ThingId) {
    if let Some(shell) = crate::pig::shell(world, id) {
        if matches!(world.thing(shell).kind, Kind::Vehicle(_) | Kind::Building(_)) {
            vehicle::part(world, shell, id);
        }
    }
    pig_mut(world, id).state = 0;
    let [to_middle, _] = heading_and_rise(world.thing(id).place(), [0; 3]);
    let heading = ((world.random.draw() & 0x3ff) - 0x200 + to_middle) & 0xfff;
    let far = (world.random.draw() & 0x3f) + 0x40;
    let [x, z] = along(far, heading).map(|v| v as i16);
    let up = (world.random.draw() & 0x3f) as i16 + 0x40;
    let thing = world.thing_mut(id);
    thing.set_angles([0, heading, 0]);
    let place = thing.place();
    thing.body.place = Vector::of([place[0].wrapping_add(x), place[1].wrapping_add(up), place[2].wrapping_add(z)]);
    thing.active = true;
    let pig = pig_mut(world, id);
    (pig.inside, pig.is_firing, pig.charges, pig.has_finished) = (None, false, false, true);
    set_moving(world, id);
    world.thing_mut(id).body.hollow = false;
}

/// The numbers of the guns among all things begin here.
pub(crate) const FIRST_GUN: i32 = 0xc;

/// The gun of a vehicle or building: a thing of its own, which others neither see nor touch. It is first where its owner
/// is at that moment, and gets its right place from [`carry_gun`].
fn add_gun(world: &mut World, owner: ThingId, number: i32, [x, _, z]: [i16; 3], angle: i32) -> ThingId {
    let mut body = standing([0x40; 3]);
    body.hollow = true;
    body.place = Vector::of(world.thing(owner).place());
    let mut thing = Thing::new(number, Kind::Passive, body);
    thing.active = true;
    thing.steps = false;
    thing.health = 10;
    thing.last_seen = [x, z];
    let rise = gun_of(world, owner).1;
    thing.set_angles([i32::from(rise), angle.wrapping_sub(0x400) & 0xfff, 0]);
    let id = world.add(thing);
    enter_cell(world, id);
    id
}

/// The gun of a vehicle or building, and how high it points.
fn gun_of(world: &World, owner: ThingId) -> (Option<ThingId>, i16) {
    match &world.thing(owner).kind {
        Kind::Vehicle(vehicle) => (vehicle.turret, vehicle.gun.rise),
        Kind::Building(building) => (building.turret, building.gun.rise),
        other => panic!("no gun on {other:?}"),
    }
}

/// Puts the gun to where it belongs on its owner, pointing as high as the owner was told.
pub fn carry_gun(world: &mut World, owner: ThingId) {
    let (Some(id), rise) = gun_of(world, owner) else { return };
    let from_middle = match world.thing(id).number - FIRST_GUN {
        0 => Vector::new(-256.0, -96.0, 0.0),
        1 => Vector::new(256.0, 32.0, 0.0),
        2 => Vector::new(320.0, 96.0, 0.0),
        3 => Vector::new(96.0, 128.0, 0.0),
        4 => Vector::new(288.0, 96.0, 0.0),
        5 => Vector::new(216.0, 128.0, 0.0),
        other => panic!("no gun: {other}"),
    };
    let body = &world.thing(owner).body;
    let Vector { x, y, z } = Vector::of(body.place.whole()) + body.rotation * from_middle;
    let rotation = body.rotation * Matrix::about_z(radians(i32::from(rise)));
    let gun = world.thing_mut(id);
    let [last_x, _, last_z] = gun.place();
    gun.last_seen = [last_x, last_z];
    gun.body.place = Vector::of([x, y, z].map(short));
    gun.body.set_rotation(rotation);
    mission::moved(world, id);
}

/// Vehicles by their sort: how many pigs fit in, how its wheels stand (width, height and length in 32nds) and the sides of
/// its box. The last two sorts are planes; no map has them, weapons call them.
const VEHICLES: [(i32, [i32; 3], [i32; 3]); 7] = [
    (10, [6, 6, 0xc], [0x300, 0x180, 0x180]),
    (1, [6, 6, 10], [0x280, 0x180, 0x180]),
    (1, [8, 6, 0x10], [0x400, 0x180, 0x200]),
    (1, [6, 6, 0xb], [0x2c0, 0x180, 0x180]),
    (10, [8, 6, 0xc], [0x300, 0x180, 0x200]),
    (1, [0x20, 0x20, 0x20], [0x800, 0x800, 0x800]),
    (1, [0x10, 8, 0xc], [0x300, 0x200, 0x400]),
];

/// A plane that somebody has called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flight {
    /// The speed it goes on with after it has dropped something.
    pub speed: i32,
    /// What it comes for: 1 and 2 drop shells, 4 a pig. 0 for one that only flies about.
    pub errand: i32,
    /// How far it leans in a turn, and for how long it has been turning.
    pub lean: i32,
    pub turns_for: i32,
    /// How loud it is now. The first steps are not heard.
    pub volume: i16,
    /// It has been over its target, and has been away from the field for so long.
    pub has_passed: bool,
    pub away_for: i32,
    /// It is dropping something, for so many steps, and has dropped so many.
    pub drops: bool,
    pub drops_for: i32,
    pub dropped: i32,
    /// The direction in which it drops them.
    pub throws_to: i32,
}

/// One by its number among all things. One without a flight stands on whatever is below it.
pub fn vehicle(world: &mut World, number: i32, place: [i16; 3], angle: i32, flight: Option<Flight>) -> ThingId {
    const FIRST: i32 = 0x1bd;
    const WHOLE: i32 = 150 << 7;
    let sort = number - FIRST;
    let flies = matches!(sort, 5 | 6);
    let (seats, frame, sides) = VEHICLES[sort as usize];
    let (load, gun) = match sort {
        0 | 4 => (own_load(&[(0x3e, 0)]), None),
        1 => (own_load(&[(0x30, Item::ENDLESS), (0x31, 1)]), Some(0xf)),
        3 => (own_load(&[(0x2f, 1), (0x30, Item::ENDLESS)]), Some(0x11)),
        _ => (Load::default(), None),
    };
    let mut body = Body::stiff(MASS, NO_SHAPE);
    if !flies {
        body.pull(Pull::Gravity);
    }
    (body.grip, body.bounce) = (1.0, 0.4);
    let errand = flight.map_or(0, |flight| flight.errand);
    let vehicle = Vehicle {
        sort,
        seats,
        load,
        frame: frame.map(|length| length << 5),
        shields: !flies,
        flight: flight.map(|flight| Flight { throws_to: (0x400 - angle) & 0xfff, ..flight }),
        speed: flight.map_or(0, |flight| flight.speed),
        heading: angle,
        // How loud its engine gets as it comes nearer.
        loudness: if errand == 0 { 0x1e } else { 0x50 },
        ..Vehicle::default()
    };
    let mut thing = Thing::new(number, Kind::Vehicle(vehicle), body);
    thing.active = true;
    thing.health = if flies { 1 << 7 } else { WHOLE };
    let [x, _, z] = place;
    thing.last_seen = [x, z];
    let id = world.add(thing);
    if let Some(gun) = gun {
        // The vehicle itself has no place yet, so that its gun begins in the middle of the map.
        let gun = add_gun(world, id, gun, place, angle);
        vehicle_mut(world, id).turret = Some(gun);
    }
    let thing = world.thing_mut(id);
    thing.body.place = Vector::of(place);
    thing.set_angles([0, angle.wrapping_neg().wrapping_sub(0x400) & 0xfff, 0]);
    enter_cell(world, id);
    world.thing_mut(id).body.resize(sides);
    if flies {
        let [x, z] = [0; 2].map(|_| ((world.random.below(0x30) - 0x18) * 0x200) as i16);
        vehicle_mut(world, id).goal = [x, place[1], z];
    } else {
        settle(world, id);
        carry_gun(world, id);
    }
    if errand != 0 {
        world.thing_mut(id).body.hollow = true;
    }
    world.battle.has_plane |= flies;
    id
}

/// What is left of a vehicle goes. Who was in it is thrown out.
pub fn vehicle_goes(world: &mut World, id: ThingId) {
    for pig in world.pigs.clone() {
        let near = &mut pig_mut(world, pig).near_vehicle;
        *near = near.filter(|&other| other != id);
    }
    mission::gone(world, id);
    for pig in vehicle_mut(world, id).crew.clone() {
        throw_out(world, pig);
    }
    loosen_above(world, id, true);
}

/// Middle and wheels, across and along.
const WHEELS: [[i32; 2]; 5] = [[0, 0], [-1, -1], [-1, 1], [1, -1], [1, 1]];

/// Turns a new vehicle until it lies like the ground below its wheels, and puts it down there.
fn settle(world: &mut World, id: ThingId) {
    const ROUNDS: usize = 4;
    for _ in 0..ROUNDS {
        let above = above_ground(world, id, false);
        tilt(world, id, above);
    }
    let above = above_ground(world, id, false);
    put_down(world, id, above);
}

/// How far the middle of its bottom and the wheels are above what is below them. `meets`: it also runs into what it touches.
/// One that is being made does not yet.
pub(crate) fn above_ground(world: &mut World, id: ThingId, meets: bool) -> [i32; 5] {
    let body = world.thing(id).body.clone();
    let found = touched(world, id, body.clone());
    if meets {
        crate::physics::note(world, id, &found);
        crate::round::tell(world);
    }
    let on_things = found.meetings.iter().any(|meeting| meeting.with.is_some());
    let vehicle = vehicle_mut(world, id);
    vehicle.on_things = on_things;
    // The ground is met last, so that it only counts where nothing else is touched.
    vehicle.on_ground = !on_things && !found.meetings.is_empty();
    let [width, height, length] = vehicle.frame.map(|side| side / 2);
    let place = Vector::of(world.thing(id).body.place.whole());
    let above = WHEELS.map(|[across, along]| {
        let from_middle = Vector::new((width * across) as f32, (-height) as f32, (along * length) as f32);
        let point = place + body.rotation * from_middle;
        let (x, z) = (short(point.x), short(point.z));
        let below = if on_things { free_height(world, id, x, z) as f32 } else { f32::from(world.ground.height(x, z) as i16) };
        whole(point.y - below) as i32
    });
    if on_things {
        // Feeling for the things has cost the place its fractions.
        world.thing_mut(id).body.place = place;
    }
    above
}

/// The lowest height at which a small ball finds room above a place of the ground.
fn free_height(world: &mut World, id: ThingId, x: i16, z: i16) -> i32 {
    const BALL: Shape = Shape::Ball { radius: 32.0 };
    const TRIES: usize = 9;
    const STEP: i32 = 0x20;
    let mut height = i32::from(world.ground.height(x, z) as i16) + 0x21;
    for _ in 0..TRIES {
        let mut body = world.thing(id).body.clone();
        body.place = Vector::of([x, height as i16, z]);
        body.shape = BALL;
        if touched(world, id, body).meetings.is_empty() {
            break;
        }
        height += STEP;
    }
    height
}

/// Turns it a little towards the way the wheels stand. The result says how much there was to turn.
pub(crate) fn tilt(world: &mut World, id: ThingId, [_, a, b, c, d]: [i32; 5]) -> i32 {
    const STEEPEST: f32 = 120.0;
    let [width, _, length] = vehicle_mut(world, id).frame;
    let steps = |height: i32, over: i32| (height as f32 / (over << 1) as f32 * 64.0).clamp(-STEEPEST, STEEPEST);
    let (across, along) = (steps(d - b - a + c, width), steps(d - c - a + b, length));
    turn_by(world, id, Matrix::about_z(radians(whole(-across) as i32)));
    turn_by(world, id, Matrix::about_x(radians(whole(along) as i32)));
    whole(along * along + across * across) as i32
}

pub(crate) fn turn_by(world: &mut World, id: ThingId, turn: Matrix) {
    let body = &mut world.thing_mut(id).body;
    body.set_rotation(body.rotation * turn);
    body.turn = body.turn.renewed();
}

/// Lowers it, or raises it, until the lowest wheel stands.
pub(crate) fn put_down(world: &mut World, id: ThingId, above: [i32; 5]) {
    let lowest = above.into_iter().fold(i32::MAX, i32::min);
    world.thing_mut(id).raise((lowest as i16).wrapping_neg());
}

/// A fish, or one of the other animals that are made like it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Fish {
    /// 0 for the common one, which jumps out of the water; the others wander over the map.
    pub sort: i32,
    pub heading: i32,
    /// How far it has turned over in its jump, and by how much it goes on in a step.
    pub roll: i32,
    pub by: i32,
    /// Steps it has been on the way to its goal.
    pub under_way: i32,
    /// Counts the steps for the pictures of its wings.
    pub beat: i16,
    pub home: [i16; 3],
    pub goal: [i16; 3],
    /// Somebody it follows.
    pub follows: Option<ThingId>,
    /// In the middle of a jump, or an animal that always moves.
    pub is_up: bool,
    /// The spot of [`World::spots`] it jumped from.
    pub spot: u8,
}

/// One by its number among all things.
pub fn fish(world: &mut World, number: i32, place: [i16; 3], angle: i32) -> ThingId {
    const FIRST: i32 = 0x17e;
    let sort = number - FIRST;
    if !world.order.iter().any(|&other| matches!(world.thing(other).kind, Kind::Fish(_))) {
        world.spots.clear();
    }
    let is_common = sort == 0;
    let mut goal = [0; 3];
    if matches!(sort, 1..=3) {
        let mut far = || ((world.random.below(0x30) - 0x18) * 0x200) as i16;
        goal = [far(), place[1], far()];
    }
    let mut body = Body::tumbling(MASS, NO_SHAPE);
    body.resize([0x40; 3]);
    body.pull(Pull::Gravity);
    body.hollow = true;
    (body.grip, body.bounce) = (0.6, 0.05);
    body.place = Vector::of(place);
    let fish = Fish { sort, heading: angle, home: place, goal, is_up: !is_common, ..Fish::default() };
    let mut thing = Thing::new(number, Kind::Fish(fish), body);
    thing.active = !is_common;
    thing.health = 1 << 7;
    if is_common {
        // Where fish jump later, any of them.
        world.spots.push(Spot { place, is_used: false });
    }
    thing.set_angles([0, angle.wrapping_sub(0x400) & 0xfff, 0]);
    let id = world.add(thing);
    enter_cell(world, id);
    id
}

/// A place in the water from which a fish can jump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub place: [i16; 3],
    pub is_used: bool,
}

/// A fish that is no thing of its own, only a place where one may jump.
pub fn more_fish(world: &mut World, place: [i16; 3]) {
    /// So many places are known.
    const ROOM: usize = 0x20;
    if world.spots.len() != ROOM {
        world.spots.push(Spot { place, is_used: false });
    }
}

/// Something to look at where a shot has ended.
pub fn marker(world: &mut World, place: [i16; 3], lasts: i32) -> ThingId {
    let now = world.battle.clock;
    let mut body = Body { settles: false, ..Body::stiff(0.0, Shape::Ball { radius: 0.0 }) };
    body.place = Vector::of(place);
    let marker = Marker { lasts, since: now, now, is_seen: false, seen_since: now };
    world.add(Thing::new(0, Kind::Marker(marker), body))
}

/// A marker goes when its time is over. Pauses do not count.
pub fn step_marker(world: &mut World, id: ThingId) {
    let clock = world.battle.clock;
    let stands_still = matches!(world.stage.state, State::Paused | State::Resumes | State::FreeCamera);
    let thing = world.thing_mut(id);
    let Kind::Marker(marker) = &mut thing.kind else { return };
    if stands_still {
        let by = clock - marker.now;
        (marker.since, marker.seen_since) = (marker.since + by, marker.seen_since + by);
    }
    marker.now = clock;
    if !stands_still && (marker.lasts as u32) < clock.wrapping_sub(marker.since) as u32 {
        thing.gone = true;
    }
}

/// When the camera still looks at it, it goes on to the next one there is.
pub fn marker_ends(world: &mut World, id: ThingId) {
    if world.camera.looks_at() != Some(id) {
        return;
    }
    let is_marker = |other: &ThingId| *other != id && matches!(world.thing(*other).kind, Kind::Marker(_));
    if let Some(next) = world.order.iter().copied().find(is_marker) {
        world.look_at(Some(next));
    }
}
