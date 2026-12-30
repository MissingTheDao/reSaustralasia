//! The pictures of a pig's movements go on, and what goes with them is heard and seen at its time: trotters on the ground,
//! breath, claps, blows, the weapon that comes into the hands. And what a pig does when it has nothing to do.

use crate::beat_times::{Beat, TIMES};
use crate::blows::{strike, Hand};
use crate::firing::fire;
use crate::mines;
use crate::motion::{self, puff, Act, Cloud, Spot};
use crate::pig::{pig_mut, Pig};
use crate::pig_meets::{tread, Foot};
use crate::stage::State;
use crate::weapons;
use crate::world::{ThingId, Wish, World};

/// Lets the legs' movement go on by so much, and what has its time in that happens.
pub fn advance_legs(world: &mut World, id: ThingId, by: i32) {
    let pig = pig_mut(world, id);
    pig.act.at += by;
    let backwards = pig.act.step < 0 || by < 0;
    let at = pig.act.at;
    if let Some(extra) = pig.beats.extra {
        let is_there = if backwards { at <= extra } else { at >= extra };
        if is_there {
            let weapon = pig.weapon;
            fire(world, id, weapon);
            pig_mut(world, id).beats.extra = None;
        }
    }
    let pig = pig_mut(world, id);
    let due = next_due(pig.stance.legs.movement, pig.beats.heard, pig.act.at, backwards);
    if let Some((_, first, second)) = due {
        happen(world, id, first);
        happen(world, id, second);
        // Counted afterwards: if one of them began another movement, its first beat is left out.
        pig_mut(world, id).beats.heard += 1;
    }
}

/// The same for the trunk.
pub fn advance_trunk(world: &mut World, id: ThingId, by: i32) {
    let pig = pig_mut(world, id);
    pig.trunk_act.at += by;
    let backwards = pig.trunk_act.step < 0 || by < 0;
    let due = next_due(pig.stance.trunk.movement, pig.trunk_heard, pig.trunk_act.at, backwards);
    if let Some((_, first, second)) = due {
        happen(world, id, first);
        happen(world, id, second);
        pig_mut(world, id).trunk_heard += 1;
    }
}

fn times(movement: Option<usize>) -> &'static [Beat] {
    movement.map_or(&[], |movement| TIMES[movement])
}

/// The beat whose turn it is, if the movement has got there. No more than one in a step.
fn next_due(movement: Option<usize>, heard: i32, at: i32, backwards: bool) -> Option<Beat> {
    let times = times(movement);
    let next = usize::try_from(heard).ok()?;
    let beat = if backwards { *times.iter().rev().nth(next)? } else { *times.get(next)? };
    let is_there = if backwards { beat.0 >= at } else { at >= beat.0 };
    is_there.then_some(beat)
}

/// A movement starts over: all its beats are still to come, and the face changes.
pub fn begin_anew(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    pig.beats = motion::Beats::default();
    if !pig.speaks {
        motion::change_face(world, id);
    }
}

/// Marks in the movements of getting in and out: between them the pig is moved.
const LEAVES_GROUND: u8 = 0x44;
const IS_THERE: u8 = 0x45;

/// Notes when the pig leaves the ground and arrives in the movement its legs make. Without marks the old times stay.
pub fn find_passage(world: &mut World, id: ThingId) {
    let pig = pig_mut(world, id);
    for &(time, first, second) in times(pig.stance.legs.movement) {
        for (mark, slot) in [LEAVES_GROUND, IS_THERE].into_iter().zip(&mut pig.passage) {
            if first == mark || second == mark {
                *slot = time as i16;
            }
        }
    }
}

/// Weapons that work when their movement is over, and not at a beat of it.
pub fn finish_weapon(world: &mut World, id: ThingId) {
    let weapon = pig_mut(world, id).weapon;
    if matches!(weapon, 0x33 | 0x35..=0x38 | 0x3a..=0x3d) {
        fire(world, id, weapon);
    }
}

/// A sound with something left to chance: the least of its number, volume and pitch, and the bits that are drawn and added.
/// Nothing is drawn where there are none.
#[derive(Debug, Clone, Copy)]
struct Noise {
    number: (i32, i32),
    volume: (i32, i32),
    pitch: (i32, i32),
}

const fn noise(number: i32, volume: (i32, i32), pitch: (i32, i32)) -> Noise {
    Noise { number: (number, 0), volume, pitch }
}

/// One of two sounds.
const fn either(number: i32, volume: (i32, i32), pitch: (i32, i32)) -> Noise {
    Noise { number: (number, 1), volume, pitch }
}

fn make(world: &mut World, noise: Noise, place: [i16; 3]) {
    let mut lot = |(least, bits): (i32, i32)| if bits == 0 { least } else { least + (world.random.draw() & bits) };
    // The pitch is drawn first.
    let (pitch, volume, number) = (lot(noise.pitch), lot(noise.volume), lot(noise.number));
    world.sound_at(number, volume as i16, pitch as u8, place);
}

/// On which side a pair of clouds shows; the sound comes from the second one's place where only that is asked for.
const FIRST: [bool; 2] = [true, false];
const SECOND: [bool; 2] = [false, true];
const BOTH: [bool; 2] = [true, true];

fn cloud_and_noise(world: &mut World, id: ThingId, spot: Spot, both: [bool; 2], cloud: Cloud, noise: Noise) {
    let places = puff(world, id, spot, both, cloud);
    make(world, noise, places[usize::from(both == SECOND)]);
}

/// Breath before the mouth, and a sound from there.
fn voice(world: &mut World, id: ThingId, noise: Noise) {
    cloud_and_noise(world, id, Spot::Mouth, FIRST, Cloud::Breath, noise);
}

fn tire(world: &mut World, id: ThingId, by: i32) {
    pig_mut(world, id).strain += by;
}

/// What happens at a beat of a movement, by its number.
pub fn happen(world: &mut World, id: ThingId, what: u8) {
    use Spot::{Ears, Hands, Mouth};
    /// Usual volumes of voices.
    const LOW: (i32, i32) = (20, 0xf);
    const USUAL: (i32, i32) = (40, 0xf);
    let place = world.thing(id).place();
    match what {
        1..=6 | 9..=0xc => step(world, id, what),
        7 => cloud_and_noise(world, id, Hands, FIRST, Cloud::Dust, noise(0x18, (40, 0), (95, 0xf))),
        8 => cloud_and_noise(world, id, Hands, SECOND, Cloud::Dust, noise(0x18, (40, 0), (105, 0xf))),
        0xd => make(world, noise(0x55, (100, 0), (100, 0xf)), place),
        0xe => {
            voice(world, id, noise(0x53, (70, 0xf), (100, 0xf)));
            tire(world, id, 10);
        }
        0xf => cloud_and_noise(world, id, Mouth, FIRST, Cloud::Gas, noise(0x33, LOW, (130, 0xf))),
        0x10 => voice(world, id, noise(0x58, USUAL, (90, 0x1f))),
        0x11 => {
            puff(world, id, Mouth, FIRST, Cloud::Breath);
        }
        0x12 => voice(world, id, noise(0x38, USUAL, (90, 0x1f))),
        0x13 => {
            voice(world, id, noise(0x52, USUAL, (90, 0x1f)));
            tire(world, id, 100);
        }
        0x14 => yawn(world, id),
        0x15 => voice(world, id, noise(0x4d, (30, 0), (100, 0))),
        0x16 => {
            voice(world, id, noise(0x3d, USUAL, (90, 0x1f)));
            tire(world, id, 50);
        }
        0x17 => make(world, noise(0x56, LOW, (90, 0x1f)), place),
        0x18 => voice(world, id, either(0x57, USUAL, (90, 0x1f))),
        0x19 => if let Some(volume) = panting(world, id) { make(world, noise(0x30, (volume, 0), (97, 7)), place) },
        0x1a => {
            let [mouth, _] = puff(world, id, Mouth, FIRST, Cloud::Breath);
            if let Some(volume) = panting(world, id) {
                make(world, noise(0x2f, (volume, 0), (95, 0xf)), mouth);
            }
        }
        0x1b => cloud_and_noise(world, id, Mouth, FIRST, Cloud::Sweat, noise(0x58, USUAL, (90, 0x1f))),
        0x1c => cloud_and_noise(world, id, Mouth, FIRST, Cloud::Sweat, noise(0x58, USUAL, (95, 0x1f))),
        0x1d => voice(world, id, noise(0x50, (30, 0), (100, 0))),
        0x1e => voice(world, id, noise(0x31, (30, 0), (98, 7))),
        0x1f => mutter(world, id),
        0x20 => if world.random.draw() & 1 == 0 { voice(world, id, noise(0x4e, USUAL, (95, 0x1f))) },
        0x21 => voice(world, id, either(0x59, USUAL, (95, 0x1f))),
        0x22 => voice(world, id, noise(0x5c, USUAL, (95, 0x1f))),
        0x23 => voice(world, id, noise(0x5b, USUAL, (105, 0))),
        0x24 => cheer(world, id),
        0x25 => cloud_and_noise(world, id, Ears, FIRST, Cloud::Sweat, noise(0x25, LOW, (115, 0x1f))),
        0x26 => cloud_and_noise(world, id, Ears, SECOND, Cloud::Sweat, noise(0x25, LOW, (115, 0x1f))),
        0x27 => cloud_and_noise(world, id, Ears, BOTH, Cloud::Sweat, noise(0x25, (30, 0xf), (115, 0x1f))),
        0x28..=0x2a => {
            puff(world, id, Ears, [FIRST, SECOND, BOTH][usize::from(what - 0x28)], Cloud::Smoke);
        }
        0x2b => break_wind(world, id),
        0x2c => stir_dust(world, id),
        0x2d => change_hands(world, id),
        0x2f => clap(world, id, FIRST, noise(0x32, (100, 0), (95, 0xf))),
        0x30 => clap(world, id, SECOND, noise(0x32, (100, 0), (95, 0xf))),
        0x31 => {
            // The only one with both hands whose sound comes from the second.
            let [_, second] = puff(world, id, Hands, BOTH, Cloud::Smoke);
            make(world, noise(0x32, (100, 0), (95, 0xf)), second);
        }
        0x32 => clap(world, id, FIRST, noise(0x46, (100, 0), (95, 0xf))),
        0x33 => clap(world, id, SECOND, noise(0x46, (100, 0), (95, 0xf))),
        0x34 => clap(world, id, FIRST, noise(0x15, (60, 0), (120, 0xf))),
        0x35 => clap(world, id, SECOND, noise(0x15, (60, 0), (120, 0xf))),
        0x36 => make(world, noise(0x36, (50, 0), (95, 0x1f)), [place[0], place[1].wrapping_add(0x80), place[2]]),
        0x37 => clap(world, id, FIRST, noise(0x41, (20, 0), (99, 3))),
        0x38 => clap(world, id, SECOND, noise(0x41, (20, 0), (99, 3))),
        0x39 => scratch(world, id, FIRST),
        0x3a => scratch(world, id, SECOND),
        0x3b => {
            /// The movement in which this is loud. What it shows is not settled.
            const LOUD: usize = 0x4e;
            let volume = if pig_mut(world, id).act.movement == Some(LOUD) { 100 } else { 50 };
            clap(world, id, FIRST, noise(0x37, (volume, 0), (95, 0xf)));
        }
        0x3c => clap(world, id, FIRST, noise(0x42, (100, 0), (95, 0xf))),
        0x3d..=0x40 | 0x46 | 0x47 => swing(world, id, what),
        0x41 => {
            let weapon = pig_mut(world, id).weapon;
            fire(world, id, weapon);
        }
        0x42 => {
            stir_dust(world, id);
            voice(world, id, noise(0x2f, USUAL, (90, 0x1f)));
        }
        0x43 => {
            puff(world, id, Mouth, FIRST, Cloud::Dust);
        }
        0x48 => {
            puff(world, id, Mouth, FIRST, Cloud::Vomit);
            tire(world, id, 20);
        }
        0x49 => {
            let [mouth, _] = puff(world, id, Mouth, FIRST, Cloud::Breath);
            if world.random.draw() & 1 == 0 {
                make(world, noise(0x45, USUAL, (95, 0xf)), mouth);
            }
        }
        // The two marks of getting in are only looked for. The others do nothing.
        _ => {}
    }
}

fn break_wind(world: &mut World, id: ThingId) {
    if world.random.draw() & 1 != 0 {
        return;
    }
    let [place, _] = puff(world, id, Spot::Behind, FIRST, Cloud::Gas);
    let pitch = (world.random.draw() & 0xf) as u8 + 100;
    let volume = (world.random.draw() & 0xf) as i16 + 50;
    let number = world.random.below(3) + 0x3e;
    world.sound_at(number, volume, pitch, place);
}

fn clap(world: &mut World, id: ThingId, both: [bool; 2], noise: Noise) {
    cloud_and_noise(world, id, Spot::Hands, both, Cloud::Smoke, noise);
}

fn scratch(world: &mut World, id: ThingId, both: [bool; 2]) {
    let places = puff(world, id, Spot::Hands, both, Cloud::Smoke);
    let is_rare = world.random.draw() & 7 == 0;
    let noise = if is_rare { noise(0x40, (60, 0), (95, 0x1f)) } else { noise(0x3e, (60, 0), (90, 0x3f)) };
    make(world, noise, places[usize::from(both == SECOND)]);
}

/// A foot on the ground, or the whole pig.
fn step(world: &mut World, id: ThingId, what: u8) {
    const FIRM: i16 = 45;
    const LIGHT: i16 = 30;
    let (foot, volume) = match what {
        1 | 0xb => (Foot::Left, FIRM),
        2 | 0xc => (Foot::Right, FIRM),
        3 => (Foot::Body, FIRM),
        4 | 9 => (Foot::Left, LIGHT),
        5 | 0xa => (Foot::Right, LIGHT),
        _ => (Foot::Body, LIGHT),
    };
    tread(world, id, foot, volume, false, matches!(what, 0xb | 0xc));
}

/// How loud it pants, if it is worn out at all.
fn panting(world: &mut World, id: ThingId) -> Option<i32> {
    const TIRED: i32 = 200;
    const LOUDEST: i32 = 40;
    let strain = pig_mut(world, id).strain;
    (strain > TIRED + 1).then(|| ((strain - TIRED) / 2).min(LOUDEST))
}

/// Always heard in some movements, seldom in the others.
fn yawn(world: &mut World, id: ThingId) {
    let [mouth, _] = puff(world, id, Spot::Mouth, FIRST, Cloud::Breath);
    let is_heard = matches!(pig_mut(world, id).act.movement, Some(0x22..=0x24 | 0x39..=0x49));
    if is_heard || world.random.draw() & 7 == 0 {
        make(world, noise(0x4d, (25, 7), (100, 3)), mouth);
    }
}

fn mutter(world: &mut World, id: ThingId) {
    let [mouth, _] = puff(world, id, Spot::Mouth, FIRST, Cloud::Breath);
    if world.random.draw() & 1 != 0 {
        return;
    }
    let number = match world.random.draw() & 7 {
        0 => 0x3a,
        1 => 0x3b,
        _ => 0x39,
    };
    make(world, noise(number, (20, 0xf), (95, 0x1f)), mouth);
}

/// Not while a pig dies, and when the battle is over only some of them at a time.
fn cheer(world: &mut World, id: ThingId) {
    let state = world.stage.state;
    if state == State::PigDies || state == State::Over && world.random.draw() & 3 != 0 {
        return;
    }
    voice(world, id, either(0x5d, (20, 0xf), (95, 0xf)));
    tire(world, id, 8);
}

/// Dust from the ground below the pig.
fn stir_dust(world: &mut World, id: ThingId) {
    let [x, _, z] = world.thing(id).place();
    let place = [x, world.ground.height(x, z) as i16, z];
    make(world, noise(0x1e, (50, 0), (95, 0x1f)), place);
    world.wish(Wish::Puff { number: 0x1e, on: None, offset: place, rise: 0, heading: 0, mark: true });
}

/// The weapon comes into the hands, or goes out of them.
fn change_hands(world: &mut World, id: ThingId) {
    const ROCKET: i32 = 0x32;
    let place = world.thing(id).place();
    let pig = pig_mut(world, id);
    let pitch = if pig.has_drawn {
        pig.holds = weapons::hold(pig.weapon).model;
        if pig.weapon == ROCKET {
            pig.chute = Pig::ROCKET_PACK;
        }
        130
    } else {
        (pig.holds, pig.chute) = (0, 0);
        100
    };
    world.sound_at(0x62, 60, pitch, place);
}

/// A blow with one of the hands. It begins with a whistle and goes on for some beats, in which every pig is hit only once.
fn swing(world: &mut World, id: ThingId, what: u8) {
    let hand = if matches!(what, 0x3f | 0x40 | 0x47) { Hand::Free } else { Hand::Armed };
    let (begins, ends) = (matches!(what, 0x3d | 0x3f), matches!(what, 0x46 | 0x47));
    if begins {
        let place = world.thing(id).place();
        world.sound_at(0x21, 100, 100, place);
    }
    strike(world, id, hand);
    if begins {
        world.battle.shows_event = true;
    }
    if ends {
        world.battle.shows_event = false;
        for pig in world.pigs.clone() {
            pig_mut(world, pig).was_struck = false;
        }
    }
}

/// What the pig does while nobody tells it anything: it stands, looks around, yawns or groans, as it feels. If that is what
/// it does already, it does it once more.
pub fn idle(world: &mut World, id: ThingId) {
    use motion::movement::STAND;
    /// Waits with empty hands.
    const WAIT: usize = 0x38;
    let is_at_play = world.battle.player.pig == Some(id);
    let pig = pig_mut(world, id);
    let before = pig.act.movement;
    let hands_are_empty = pig.holds == 0;
    let aims = pig.has_drawn && weapons::hold(pig.weapon).can_aim;
    let movement = if pig.is_disguised {
        if world.random.draw() & 0x1f == 0 {
            // The original does not say where: it hands over what happens to lie in its memory.
            let place = world.thing(id).place();
            make(world, noise(0x55, (70, 0xf), (100, 0xf)), place);
        }
        STAND
    } else if is_at_play && computer_thinks(world, id) {
        if hands_are_empty { WAIT } else { STAND }
    } else if aims {
        STAND
    } else {
        let pig = pig_mut(world, id);
        (pig.acted, pig.act.at) = (0, 0);
        mood(world, id)
    };
    if before != Some(movement) {
        return motion::start_legs(world, id, Act::once(movement));
    }
    pig_mut(world, id).act.times += 1;
    begin_anew(world, id);
}

/// Whether a computer plays the pig and has not made up its mind yet.
fn computer_thinks(world: &mut World, id: ThingId) -> bool {
    let owner = pig_mut(world, id).owner;
    let seat = owner.and_then(|owner| world.stage.players.get(owner));
    seat.and_then(|seat| seat.computer.as_ref()).is_some_and(|computer| !computer.has_plan)
}

/// A movement for how the pig feels, mostly by lot.
fn mood(world: &mut World, id: ThingId) -> usize {
    use motion::movement::STAND;
    const WAVE: usize = 0x21;
    const PANT: usize = 0x1d;
    const SICK: usize = 0x20;
    const VERY_SICK: usize = 0x25;
    const WEAK: i32 = 0x500;
    const WORN_OUT: i32 = 250;
    let health = world.thing(id).health;
    let is_cold = world.battle.is_cold;
    let pig = pig_mut(world, id);
    let rank = pig.rank;
    if pig.greets && !pig.has_greeted || pig.afraid {
        return WAVE;
    }
    if pig.holds != 0 {
        return STAND;
    }
    if pig.ailments.sorts != 0 {
        return if world.random.draw() & 0xf < 3 { VERY_SICK } else { SICK };
    }
    if health <= WEAK || pig.strain >= WORN_OUT {
        return PANT;
    }
    match world.random.below(45) {
        // The upper ranks do not salute for nothing.
        0..=2 if matches!(rank, 14..=16) => 0x1e,
        0..=2 => if world.random.draw() & 1 == 0 { 0x1c } else { 0x1f },
        10 => if is_cold { 0x4b } else { 0x4c },
        15 => 0x38,
        _ => STAND,
    }
}

/// While somebody speaks the mouth opens and closes by lot. It keeps each look for some steps.
pub fn move_mouth(world: &mut World, id: ThingId) {
    let is_open = matches!(pig_mut(world, id).face.mouth, 1 | 4);
    let by_lot = world.random.draw() & 1 != 0;
    // Two of the looks stay for a time drawn by lot.
    let (look, varies) = match (is_open, by_lot) {
        (true, false) => (2, false),
        (true, true) => (3, true),
        (false, true) => (4, false),
        (false, false) => (1, true),
    };
    let steps = if varies { (world.random.draw() & 3) as i8 + 2 } else { 2 };
    let pig = pig_mut(world, id);
    pig.mouth_for = steps;
    motion::set_mouth(pig, look);
    pig.blinks = false;
}

/// Closes the eyes for some steps.
pub fn blink(world: &mut World, id: ThingId) {
    let steps = (world.random.draw() & 3) as u8 + 3;
    let pig = pig_mut(world, id);
    motion::set_eyes(pig, 1);
    (pig.blinks, pig.blinks_for) = (true, steps);
}

/// Notes where the pig is, and what the tiles around it look like without the signs for mines.
pub fn note_tiles(world: &mut World, id: ThingId) {
    let [x, _, z] = world.thing(id).place();
    let mut pictures = pig_mut(world, id).tiles_around;
    for (i, tile) in mines::around([x, z].map(mines::tile)) {
        if let Some(at) = mines::index(tile) {
            pictures[i] = world.ground.tiles[at].picture;
        }
    }
    pig_mut(world, id).tiles_around = pictures;
    world.thing_mut(id).last_seen = [x, z];
}
