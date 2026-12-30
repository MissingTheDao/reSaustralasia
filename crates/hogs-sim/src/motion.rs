//! What a pig's limbs do: which movement it makes, how it looks while it makes it, its gestures.

use crate::body::Pull;
use crate::pig::{pig_mut, Ailments, Pig};
use crate::thing::set_moving;
use crate::world::{ThingId, Wish, World};

/// A movement a pig was told to make. Legs and trunk have one each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Act {
    /// By its number in the files, `None` for the trunk that follows the legs.
    pub movement: Option<usize>,
    /// Where in the movement it is, in 4096ths.
    pub at: i32,
    /// How many times it is made; [`Act::ENDLESS`] for those that go on.
    pub times: i32,
    /// Forwards or backwards.
    pub step: i8,
}

impl Act {
    pub const ENDLESS: i32 = 0xffff;

    pub const fn once(movement: usize) -> Act {
        Act { movement: Some(movement), at: 0, times: 1, step: 1 }
    }

    pub const fn endless(movement: usize) -> Act {
        Act { times: Act::ENDLESS, ..Act::once(movement) }
    }

    /// The trunk goes with the legs again.
    pub const NONE: Act = Act { movement: None, at: 0, times: 1, step: 1 };
}

/// What has been heard of a movement: feet on the ground and the like come at given times of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Beats {
    pub heard: i32,
    /// One more that comes when the movement gets there.
    pub extra: Option<i32>,
}

/// Eyes and mouth, by the numbers of their pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Face {
    pub eyes: i32,
    pub mouth: i32,
}

/// Movements that others ask for by name.
pub mod movement {
    pub const SWIM: usize = 5;
    pub const SWIM_ALONE: usize = 6;
    pub const DROWN: usize = 0x4a;
    pub const FALL: usize = 0x26;
    pub const FLOAT: usize = 0x52;
    pub const STAND: usize = 0x1b;
}

/// The last movement there is. The game takes the first one for what lies behind it.
const LAST: usize = 0x52;

/// Time a picture of a movement lasts.
fn pace(world: &World, movement: Option<usize>) -> i32 {
    // Without a movement the original finds a number of another table there; the time never gets that far.
    movement.map_or(i32::MAX, |movement| 4096 / world.figures.movements[movement].len() as i32 + 1)
}

fn known(movement: Option<usize>) -> Option<usize> {
    movement.map(|movement| if movement > LAST { 0 } else { movement })
}

/// Lets the legs begin a movement, and the trunk if it has none of its own. The face changes with it.
pub fn start_legs(world: &mut World, id: ThingId, act: Act) {
    let movement = known(act.movement);
    let pace = pace(world, movement);
    let is_at_play = world.battle.player.pig == Some(id);
    let swims = matches!(movement, Some(movement::SWIM | movement::SWIM_ALONE | movement::DROWN));
    let pig = pig_mut(world, id);
    pig.act = act;
    pig.acted = 0;
    pig.stance.legs.begin(movement);
    pig.legs.pace = pace;
    if is_at_play {
        world.camera.dive(swims);
    }
    let pig = pig_mut(world, id);
    pig.legs.time = act.at & 0xfff;
    pig.beats = Beats::default();
    if !pig.speaks {
        change_face(world, id);
    }
}

pub fn start_trunk(world: &mut World, id: ThingId, act: Act) {
    let movement = known(act.movement);
    let pace = pace(world, movement);
    let pig = pig_mut(world, id);
    pig.trunk_act = act;
    pig.stance.trunk.begin(movement);
    pig.trunk.pace = pace;
    pig.trunk.time = act.at & 0xfff;
    pig.trunk_heard = 0;
}

pub(crate) fn set_eyes(pig: &mut Pig, look: i32) {
    pig.face.eyes = match look {
        _ if pig.rank == Pig::SPY => if matches!(look, 0 | 3 | 4) { 6 } else { 7 },
        0 if pig.side == Pig::MASKED => 5,
        _ => look + 1,
    };
}

pub(crate) fn set_mouth(pig: &mut Pig, look: i32) {
    pig.face.mouth = match look {
        _ if pig.rank == Pig::SPY => if look == 1 { 7 } else { 6 },
        0 if pig.side == Pig::MASKED => 5,
        1 if pig.side == Pig::MASKED => 3,
        _ => look + 1,
    };
}

/// A face for what the pig does and how it feels, partly by lot.
pub fn change_face(world: &mut World, id: ThingId) {
    let health = world.thing(id).health;
    let pig = pig_mut(world, id);
    let (movement, is_poisoned, voice) = (pig.act.movement, pig.ailments.sorts & Ailments::POISONED != 0, i32::from(pig.usual_eyes));
    let is_ill = pig.ailments.shows_for > 0;
    let draws = &mut world.random;
    let (mouth, eyes) = if is_ill {
        let eyes = (draws.draw() & 1) + 3;
        let mouth = (draws.draw() & 1) + 3;
        (mouth, eyes)
    } else {
        match movement.unwrap_or(usize::MAX) {
            5 | 6 | 0x52 => (1, 3),
            8 | 10 => (4, 4),
            9 => (4, 3),
            0xb => (4, 1),
            0x13..=0x16 => (draws.below(5), 4),
            0x21 => (draws.below(3) + 1, draws.below(3) + 2),
            0x22..=0x24 | 0x28 => (draws.below(3) + 2, 4),
            0x25 => (if draws.draw() & 1 == 0 { 3 } else { 2 }, 1),
            0x26 | 0x27 => (draws.below(3) + 2, draws.draw() & 3),
            0x29..=0x35 => (0, (draws.draw() & 1) << 1),
            0x39..=0x49 => (draws.below(3) + 2, (draws.draw() & 3) + 1),
            0x4a => (3, 1),
            0x4e => ((draws.draw() & 3) + 1, 1),
            0x4f => (0, 4),
            0x51 => (1, 1),
            // Fit, hurt, badly hurt.
            _ if health > 25 << 7 && !is_poisoned => if draws.draw() & 1 == 0 { (0, 0) } else { (3, voice) },
            _ => {
                let mouth = draws.below(5);
                let pain = if health > 10 << 7 && !is_poisoned { 3 } else { 2 };
                if draws.draw() & 1 == 0 { (pain, pain) } else { (mouth, voice) }
            }
        }
    };
    let pig = pig_mut(world, id);
    set_mouth(pig, mouth);
    set_eyes(pig, eyes);
}

/// Puts everything out of the hands, for a gesture that needs them.
pub(crate) fn empty_hands(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    (pig.has_drawn, pig.is_firing) = (false, false);
    (pig.holds, pig.chute) = (0, 0);
    start_trunk(world, id, Act::NONE);
    if world.battle.player.pig == Some(id) {
        world.drop_weapon();
    }
}

/// Gestures by their number: 0 to 3 pain, 4 to 6 joy, 7 begins its turn, 9 looks around, 10 and 14 finds something, 15 and 16 waits.
pub fn gesture(world: &mut World, id: ThingId, number: i32) {
    const TIPTOE: usize = 0x1b;
    let place = world.thing(id).place();
    let pig = pig_mut(world, id);
    (pig.acted, pig.act.at) = (0, 0);
    let holds = pig.holds != 0;
    let act = match number {
        0..=3 | 15 | 16 if holds => Act { times: 3, ..Act::once(TIPTOE) },
        0..=3 => Act::once(world.random.below(3) as usize + 0x22),
        4 | 5 => {
            empty_hands(world, id);
            let movement = world.random.below(0xd) as usize + 0x29;
            if number == 4 { Act::once(movement) } else { Act::endless(movement) }
        }
        6 => {
            empty_hands(world, id);
            Act::endless(0x1d)
        }
        7 => begin_turn(world, id),
        9 => {
            if world.random.draw() & 7 == 0 {
                let [mouth, _] = puff(world, id, Spot::Mouth, [true, false], Cloud::Breath);
                let pitch = (world.random.draw() & 0xf) as u8 + 100;
                let volume = (world.random.draw() & 0xf) as i16 + 40;
                world.wish(Wish::Sound { number: 0x4e, volume, pan: 0, pitch, place: Some(mouth), sort: 0 });
            }
            Act::once(0x36)
        }
        10 => {
            world.wish(Wish::SoundFrom { number: 0x5c, volume: 90, pitch: 100, thing: id });
            Act::once(0x1d)
        }
        11 => Act::once(0x25),
        // Leafs through all movements; a leftover of those who made the game.
        12 => match pig_mut(world, id).act.movement {
            Some(movement @ 1..) => Act::endless(movement - 1),
            _ => Act::endless(LAST),
        },
        13 => match pig_mut(world, id).act.movement {
            Some(movement) if movement < LAST => Act::endless(movement + 1),
            _ => Act::endless(0),
        },
        14 => {
            let pitch = (world.random.draw() & 0xf) as u8 + 100;
            world.sound_at(0x5c, 90, pitch, place);
            Act { times: 3, ..Act::once(0x50) }
        }
        15 if world.random.draw() & 1 == 0 => Act { times: 3, ..Act::once(0x1e) },
        16 => if world.random.draw() & 1 == 0 { Act::once(0x1f) } else { Act { times: 3, ..Act::once(0x21) } },
        8 | 15 => Act::once(0x36),
        // The original begins the movement it is in once more.
        _ => pig_mut(world, id).act,
    };
    start_legs(world, id, Act { at: 0, step: 1, ..act });
}

/// The salute, and a word with it.
fn begin_turn(world: &mut World, id: ThingId) -> Act {
    const GROAN: i32 = 0x52;
    let pig = pig_mut(world, id);
    let (by_computer, is_poisoned) = (pig.by_computer, pig.ailments.sorts & Ailments::POISONED != 0);
    let is_aboard = Pig::ABOARD.contains(&pig.state);
    let sound = |world: &mut World, number: i32, volume: i16| {
        let pitch = (world.random.draw() & 0xf) as u8 + 90;
        world.wish(Wish::SoundFrom { number, volume, pitch, thing: id });
    };
    if by_computer {
        let (number, volume) = if is_poisoned { (GROAN, 90) } else { (0x45, 60) };
        sound(world, number, volume);
        return Act::once(0x1c);
    }
    if is_poisoned {
        sound(world, GROAN, if is_aboard { 60 } else { 90 });
    } else {
        let pig = pig_mut(world, id);
        let word = i32::from(pig.next_word) + 1;
        pig.next_word = if pig.next_word >= 1 { 0 } else { pig.next_word + 1 };
        world.wish(Wish::Word { pig: id, number: word, volume: if is_aboard { 50 } else { 100 } });
    }
    Act::once(0x37)
}

/// Where on a pig a cloud comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Mouth,
    Eyes,
    Ears,
    Hands,
    Behind,
}

/// What comes out of a pig.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cloud {
    Blood,
    Sweat,
    Smoke,
    /// It throws up: the colour shows what from.
    Vomit,
    /// Only where it is cold.
    Breath,
    Gas,
    Dust,
}

/// One bone, a point seen from it, and where to the cloud goes, seen from the pig.
type Source = (usize, [i16; 3], i32);

/// Lets clouds come out of a pig, of the first and the second of two spots. Gives back where those are, or the pig's place
/// where nothing comes out.
pub fn puff(world: &mut World, id: ThingId, spot: Spot, both: [bool; 2], cloud: Cloud) -> [[i16; 3]; 2] {
    let thing = world.thing(id);
    let mut places = [thing.place(); 2];
    let heading = 0x1000 - thing.angles()[1];
    let is_seen = world.camera.looks_at() == Some(id);
    let is_cold = world.battle.is_cold;
    let pig = pig_mut(world, id);
    if cloud == Cloud::Breath && (!is_cold || pig.is_disguised) || cloud == Cloud::Gas && pig.is_disguised {
        return places;
    }
    let sources: [Option<Source>; 2] = match spot {
        Spot::Mouth => [Some((2, [150, 0, 0], 0)), None],
        Spot::Eyes => [Some((2, [210, -40, 10], 0)), Some((2, [210, -40, -10], 0))],
        Spot::Ears => [Some((2, [60, -90, 70], 0xc00)), Some((2, [60, -90, -70], 0x400))],
        Spot::Hands => [Some((5, [0, 0, 100], 0)), Some((8, [0, 0, -100], 0))],
        Spot::Behind => [Some((0, [-60, 60, 0], 0x800)), None],
    };
    let number = match cloud {
        Cloud::Blood => 0x11,
        Cloud::Sweat | Cloud::Breath => 0x10,
        Cloud::Smoke => 0x26,
        Cloud::Vomit if pig.ailments.sorts & Ailments::POISONED != 0 => 0x24,
        Cloud::Vomit if pig.ailments.sorts & Ailments::STUNNED != 0 => 0x25,
        Cloud::Vomit => 0x10,
        Cloud::Gas => 0x24,
        Cloud::Dust => 0x1f,
    };
    if cloud == Cloud::Vomit {
        set_mouth(pig, 1);
        set_eyes(pig, 1);
        if is_seen {
            crate::blows::shake(world, id, 0xe);
        }
    }
    for i in 0..2 {
        let (Some((bone, point, turn)), true) = (sources[i], both[i]) else { continue };
        places[i] = pig_mut(world, id).stance.bones[bone].point(point);
        let heading = (turn + heading) & 0xfff;
        world.wish(Wish::Puff { number, on: None, offset: places[i], rise: 0, heading: heading as i16, mark: true });
    }
    places
}

/// Falls from where it stands, tumbling.
pub fn fall(world: &mut World, id: ThingId) {
    if pig_mut(world, id).is_disguised {
        crate::scenery::undisguise(world, id);
    }
    let pig = pig_mut(world, id);
    pig.state = Pig::FALLS;
    (pig.leap.takes_off, pig.leap.rises, pig.leap.lands, pig.leap.steps) = (false, false, false, 0);
    (pig.floats, pig.comes_down, pig.folds_chute) = (false, false, false);
    pig.has_finished = true;
    pig.tumbles = true;
    if pig.chute == Pig::OPEN_CHUTE {
        pig.chute = 0;
    }
    let thing = world.thing_mut(id);
    thing.fall();
    thing.body.release(Pull::Parachute);
    thing.body.settles = false;
    start_legs(world, id, Act::endless(movement::FALL));
    set_moving(world, id);
    world.thing_mut(id).body.hollow = false;
}

/// Hangs on an open parachute.
pub fn float(world: &mut World, id: ThingId, is_heard: bool) {
    let place = world.thing(id).place();
    let pig = pig_mut(world, id);
    pig.state = Pig::FALLS;
    (pig.opens_chute, pig.floats) = (false, true);
    if is_heard {
        world.sound_at(0x35, 80, 100, place);
    }
    start_legs(world, id, Act::endless(movement::FLOAT));
    pig_mut(world, id).chute = Pig::OPEN_CHUTE;
    world.thing_mut(id).body.stop();
    set_moving(world, id);
    let thing = world.thing_mut(id);
    thing.body.hollow = false;
    thing.stop_falling();
    thing.body.pull(Pull::Parachute);
    thing.body.settles = false;
}

/// Falls into the water and begins to swim. What it has in hand stays there, without the movement that takes it out.
pub fn swim(world: &mut World, id: ThingId) {
    const ROCKET: i32 = 0x32;
    let place = world.thing(id).place();
    world.burst(0xe, place, 1000, 1, 2);
    world.sound_at(0x19, 100, 100, place);
    let pig = pig_mut(world, id);
    if !matches!(pig.act.movement, Some(movement::SWIM | movement::SWIM_ALONE | movement::DROWN)) {
        let movement = if pig.holds != 0 { movement::SWIM } else { movement::SWIM_ALONE };
        start_legs(world, id, Act::once(movement));
    }
    let pig = pig_mut(world, id);
    if matches!(pig.trunk_act.movement, Some(0xc..=0x12)) {
        if pig.has_drawn {
            let hold = crate::weapons::hold(pig.weapon);
            (pig.holds, pig.can_aim) = (hold.model, hold.lets_aim);
            if pig.weapon == ROCKET {
                pig.chute = Pig::ROCKET_PACK;
            }
        } else {
            (pig.is_firing, pig.can_aim) = (false, false);
            (pig.holds, pig.chute) = (0, 0);
        }
    }
    start_trunk(world, id, Act::NONE);
    pig_mut(world, id).swims_for = 1;
}

/// The parts of a jump.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Leap {
    pub takes_off: bool,
    pub rises: bool,
    pub lands: bool,
    pub steps: i32,
    /// The speed it is pushed off with, 0 for none.
    pub push: i32,
    /// Which way it goes, in the game's steps.
    pub rise: i32,
    pub heading: i32,
}
