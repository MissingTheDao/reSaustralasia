//! From the keys to the weapon: taking aim with the action key held down, letting go, what the stage waits for afterwards.
//! And the beginning of a pig's turn, and the list of weapons to choose from.

use crate::angles::{along, cos_sin, heading_and_rise};
use crate::math::whole;
use crate::pig::{self, pig_mut, Ailments, Pig};
use crate::scenery;
use crate::stage::{keys, Parts, State};
use crate::thing::Kind;
use crate::throws::needs;
use crate::weapons;
use crate::world::{ThingId, View, Wish, World};

/// The full strength of a throw, and the least it gets.
const FULL: u32 = 0xfff;
const LEAST: u32 = 0x400;

/// Weapons that need a place on the ground, chosen from above.
const SEEKER: i32 = 0x22;
const CALLS: std::ops::RangeInclusive<i32> = 0x39..=0x3b;
const MINES: std::ops::RangeInclusive<i32> = 0x23..=0x24;

/// What happens after the use of a weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aftermath {
    /// Time the pig still has to get away, in hundredths of a second.
    pub flight: i32,
    /// The stage waits until nothing moves any more.
    pub settles: bool,
    /// The turn is over with it, and the camera shows what happens.
    pub shows_shot: bool,
    /// And the telescope and the alarm end at once.
    pub ends_at_once: bool,
}

pub fn aftermath(weapon: i32) -> Aftermath {
    let ends = matches!(weapon, 1..=0x22 | 0x27..=0x31 | 0x33 | 0x35 | 0x37..=0x3b | 0x41);
    Aftermath {
        flight: match weapon {
            0x25 | 0x26 => 400,
            weapons::RUN_OVER => 4,
            _ => 0,
        },
        settles: ends || weapon == 0x32,
        shows_shot: ends || matches!(weapon, 0x42 | weapons::RUN_OVER),
        ends_at_once: ends || weapon == 0x42,
    }
}

/// What the keys do with the weapon in hand, once in every step of a turn.
pub fn use_weapon(world: &mut World, parts: &mut dyn Parts) -> State {
    if world.stage.keys.pressed(keys::START) {
        let state = parts.pause(world, false);
        if world.stage.charge == 0 {
            return state;
        }
    }
    if asks_to_put_away(world) {
        world.draw_weapon(false);
        if world.battle.shows_mines && world.stage.weapon == crate::blows::weapon::BAYONET {
            world.battle.lesson.part = 0;
            world.wish(Wish::EndMessage);
        }
        world.drop_weapon();
    }
    let pig = world.stage.pig();
    if !pig::can_move_aim(world, pig) {
        if world.stage.charge != 0 {
            world.battle.waits_for_fall = false;
            calm_pad(world);
        }
        world.stage.charge = 0;
        return world.stage.state;
    }
    if charge(world, pig) == Charge::TargetChosen {
        return world.stage.state;
    }
    if world.stage.charge != 0 {
        world.battle.waits_for_fall = true;
    }
    if world.stage.is_firing {
        calm_pad(world);
        if world.camera.mode == TELESCOPE_OF_A_GUN {
            show_turret(world, true);
        }
        let_go(world, parts);
    }
    world.stage.state
}

/// How the camera looks through the sight of a vehicle or building.
const TELESCOPE_OF_A_GUN: i32 = 0x11;

/// Beside something it can get into the same key means something else, except for weapons that call for help from the air.
fn asks_to_put_away(world: &mut World) -> bool {
    let id = world.stage.pig();
    let pig = pig_mut(world, id);
    let is_free = pig.near_vehicle.is_none() && pig.near_building.is_none() && !Pig::ABOARD.contains(&pig.state);
    let stage = &world.stage;
    (is_free || CALLS.contains(&stage.weapon)) && stage.keys.pressed(keys::PUT_AWAY) && stage.charge == 0 && stage.is_drawn
}

/// Of who is at play.
fn shake_pad(world: &mut World, pattern: i32) {
    let player = world.stage.at_play;
    if !world.stage.players[player].by_computer {
        world.wish(Wish::Shake { player, pattern });
    }
}

fn calm_pad(world: &mut World) {
    let player = world.stage.at_play;
    if !world.stage.players[player].by_computer {
        world.wish(Wish::EndShake { player });
    }
}

#[derive(PartialEq, Eq)]
enum Charge {
    GoesOn,
    /// The key was pressed to choose the place a rocket is to go to. The next time it fires.
    TargetChosen,
}

/// The longer the key is held, the harder the throw. Weapons without a sight go off at once.
fn charge(world: &mut World, id: ThingId) -> Charge {
    let hold = weapons::hold(world.stage.weapon);
    let stage = &mut world.stage;
    if hold.is_drawn && !stage.is_drawn {
        return Charge::GoesOn;
    }
    if !stage.keys.holds(keys::ACTION) {
        // Let go.
        if stage.keys.before & keys::ACTION != 0 && stage.charge != 0 {
            stage.is_firing = true;
        }
        return Charge::GoesOn;
    }
    if stage.keys.pressed(keys::ACTION) {
        if !hold.is_drawn {
            stage.is_drawn = true;
        } else if stage.weapon == SEEKER && stage.flies_for_weapon {
            choose_target(world, id);
            return Charge::TargetChosen;
        }
        if !hold.has_scope {
            (stage.charge, stage.is_firing) = (1, true);
            return Charge::GoesOn;
        }
        if stage.charge == 0 {
            shake_pad(world, 0x11);
        }
    } else if stage.charge == 0 {
        return Charge::GoesOn;
    }
    gather(world);
    Charge::GoesOn
}

fn gather(world: &mut World) {
    const STEP: u32 = 0x50;
    let stage = &mut world.stage;
    stage.charge = stage.charge.wrapping_add(STEP);
    if stage.charge >= FULL {
        (stage.charge, stage.is_firing) = (FULL, true);
    }
}

/// The rocket goes to the nearest pig, or else thing, around the place the camera looks down at.
fn choose_target(world: &mut World, id: ThingId) {
    let below = place_below_camera(world);
    let target = nearest_target(world, below);
    let pig = pig_mut(world, id);
    (pig.target, pig.target_heading) = (target, 0);
    let view = View::of_number(world.stage.view_before);
    world.view(view, true);
    world.stage.flies_for_weapon = false;
    look_at_place(world, id, target);
    world.burst(5, target, 1000, 1, 2);
}

fn look_at_place(world: &mut World, id: ThingId, target: [i16; 3]) {
    let [heading, _] = heading_and_rise(world.thing(id).place(), target);
    world.thing_mut(id).set_angles([0, heading, 0]);
}

/// Where the camera's line of sight meets the ground, found by halving a step.
pub fn place_below_camera(world: &World) -> [i16; 3] {
    /// All in hundredths of the way to a ground at height 0.
    const FIRST_STEP: f32 = 75.0;
    const LAST_STEP: f32 = 5.0;
    let camera = &world.camera;
    let height = i32::from(camera.place[1]);
    let (_, sin) = cos_sin(camera.rise.wrapping_add(0x400));
    let way = whole((f64::from(height) * sin) as f32) as i32 as f32;
    let height = height as f32;
    let (mut part, mut step) = (100.0f32, FIRST_STEP);
    loop {
        let on_sight = whole(height - part * height * 0.01) as i32;
        let [x, z] = along(whole(part * way * 0.01) as i32, camera.heading);
        let x = (x as i16).wrapping_add(camera.centre[0]);
        let z = (z as i16).wrapping_add(camera.centre[2]);
        let ground = world.ground.height(x, z) as i16;
        if step < LAST_STEP {
            return [x, ground, z];
        }
        part = if on_sight > i32::from(ground) { step + part } else { part - step };
        step *= 0.5;
    }
}

/// A pig near a place, or else a thing, or the place itself. The heights do not count.
pub fn nearest_target(world: &mut World, place: [i16; 3]) -> [i16; 3] {
    let living = |world: &World, id: ThingId| match &world.thing(id).kind {
        Kind::Pig(pig) => !matches!(pig.state, Pig::GONE | Pig::DEAD),
        _ => false,
    };
    if let Some(target) = nearest_of(world, &world.pigs, place, living) {
        world.sound_at(0x59, 90, 120, target);
        return target;
    }
    let solid = |world: &World, id: ThingId| {
        matches!(world.thing(id).kind, Kind::Vehicle(_) | Kind::Building(_) | Kind::Scenery(_) | Kind::Pickup(_))
    };
    nearest_of(world, &world.order, place, solid).unwrap_or(place)
}

/// Where the nearest of some things is; of equal ones the first.
fn nearest_of(world: &World, things: &[ThingId], place: [i16; 3], counts: impl Fn(&World, ThingId) -> bool) -> Option<[i16; 3]> {
    const NEAR: i32 = 0x400;
    let mut nearest = NEAR;
    let mut found = None;
    for &id in things.iter().filter(|&&id| counts(world, id)) {
        let its = world.thing(id).place();
        let away = crate::angles::distance(place, [its[0], place[1], its[2]]);
        if away < nearest {
            (nearest, found) = (away, Some(its));
        }
    }
    found
}

/// The turning part of the vehicle or building at play is seen again when the camera leaves its sight.
pub(crate) fn show_turret(world: &mut World, on: bool) {
    let id = world.stage.pig();
    let Some(shell) = pig::seat(world, id) else { return };
    let turret = match &world.thing(shell).kind {
        Kind::Vehicle(vehicle) => vehicle.turret,
        Kind::Building(building) => building.turret,
        _ => None,
    };
    if let Some(turret) = turret {
        world.thing_mut(turret).active = on;
    }
}

/// How strong a weapon is used, or that it is not used like others.
enum Strength {
    Gathered,
    Full,
    /// It needs none.
    Nothing,
}

/// The weapon goes off, and the stage is told what to wait for.
pub fn let_go(world: &mut World, parts: &mut dyn Parts) {
    /// A pig that has laid its mines, or has hardly any time left, runs.
    const FLIGHT: i32 = 400;
    let stage = &mut world.stage;
    stage.charge = stage.charge.max(LEAST);
    if world.battle.shows_mines {
        world.stage.late_lesson += 1;
    }
    let weapon = world.stage.weapon;
    let pig = world.stage.pig();
    use Strength::*;
    match weapon {
        SEEKER if world.stage.flies_for_weapon => {}
        1..=5 | 0x13..=0x16 | 0x18..=0x1b | 0x1d..=0x22 | 0x25..=0x2c | 0x2f | 0x30 | 0x33..=0x37 => start(world, pig, Gathered),
        6..=0x12 | 0x1c | 0x2d | 0x2e | 0x31 | 0x32 => start(world, pig, Full),
        0x3c..=0x3e | 0x41 => start(world, pig, Nothing),
        0x38 => {
            world.narrow(true);
            start(world, pig, Gathered);
        }
        _ if MINES.contains(&weapon) => {
            start(world, pig, Gathered);
            world.stage.mines_laid += 1;
        }
        _ if CALLS.contains(&weapon) => call_to_place(world, pig, weapon),
        0x3f => {
            let view = View::of_number(world.stage.view_before);
            world.view(view, false);
            world.stage.flies_over_map = false;
            world.drop_weapon();
        }
        _ => {}
    }
    let after = aftermath(weapon);
    if weapons::hold(weapon).has_scope && after.ends_at_once {
        world.wish(Wish::Telescope(false));
    }
    world.end_zoom();
    world.stage.charge = 0;
    if after.ends_at_once {
        if let Some(alarm) = world.stage.alarm.take() {
            world.wish(Wish::EndSound(alarm));
            world.stage.alarm_volume = 0;
        }
    }
    let has_finished = pig_mut(world, pig).has_finished;
    let stage = &mut world.stage;
    stage.waits_for_movement = !has_finished;
    if MINES.contains(&weapon) && (stage.mines_laid > 1 || stage.turn_length - FLIGHT <= stage.turn_time) {
        (stage.flight_length, stage.waits_to_run, stage.mines_laid) = (FLIGHT, true, 2);
    } else {
        (stage.flight_length, stage.waits_to_run) = (after.flight, after.flight > 0);
        (stage.waits_to_settle, stage.shows_shot) = (after.settles, after.shows_shot);
    }
    if stage.waits_to_settle {
        world.is_calm(0);
    }
    parts.after_waiting(world);
}

fn start(world: &mut World, id: ThingId, strength: Strength) {
    let strength = match strength {
        Strength::Gathered => world.stage.charge,
        Strength::Full => FULL,
        Strength::Nothing => 0,
    };
    begin_use(world, id, strength as i32);
}

/// Help from the air is called to the place below the camera, and the camera goes back to the pig.
fn call_to_place(world: &mut World, id: ThingId, weapon: i32) {
    const FROM_ABOVE: [i32; 2] = [0x3a, 0x3b];
    let target = place_below_camera(world);
    let heading = world.stage.climb;
    let pig = pig_mut(world, id);
    (pig.target, pig.target_heading) = (target, heading);
    world.burst(5, target, 1000, 1, 2);
    look_at_place(world, id, target);
    let view = View::of_number(world.stage.view_before);
    world.view(view, false);
    let [x, y, z] = world.thing(id).place();
    world.camera.place = [x, y.wrapping_add(0x800), z];
    start(world, id, Strength::Gathered);
    world.stage.flies_for_weapon = false;
    if FROM_ABOVE.contains(&weapon) {
        world.stage.planes_called = true;
    }
}

/// The pig is about to use what it has in hand: a word, a sound, a view. Some steps later it does it.
pub fn begin_use(world: &mut World, id: ThingId, strength: i32) {
    const DELAY: u8 = 10;
    let place = world.thing(id).place();
    let pig = pig_mut(world, id);
    pig.strength = strength;
    (pig.charges, pig.fires_in, pig.has_finished) = (true, DELAY, false);
    match pig.weapon {
        1..=5 => {
            world.view(View::Blow, false);
            shout(world, id);
        }
        6..=0x10 | 0x12..=0x16 | 0x18..=0x20 | 0x22 | 0x27..=0x31 => {
            world.view(View::Ready, false);
            shout(world, id);
        }
        0x11 | 0x21 | 0x32 => {
            world.view(View::Ready, false);
            world.sound_at(0x56, 100, 100, place);
        }
        0x23..=0x26 | 0x36..=0x38 => world.view(View::Shot, false),
        0x33..=0x35 => {
            world.view(View::Shot, false);
            world.sound_at(0x4e, 100, 100, place);
        }
        0x39 => {
            world.wish(Wish::Sound { number: 0x5c, volume: 100, pan: 0, pitch: 100, place: Some(place), sort: 2 });
            crate::handling::carry_out(world, id);
        }
        // Without a delay.
        0x3a..=0x3e => crate::handling::carry_out(world, id),
        _ => {}
    }
}

/// One of its cries before it attacks, each in its turn.
fn shout(world: &mut World, id: ThingId) {
    const SHOUTS: u8 = 12;
    let pig = pig_mut(world, id);
    let number = i32::from(pig.next_shout) + 1;
    pig.next_shout = pig.next_shout.wrapping_add(1);
    if pig.next_shout >= SHOUTS {
        pig.next_shout = 0;
    }
    world.wish(Wish::Shout { pig: id, number });
}

/// After a movement or a wait: what is the next thing the turn waits for. `false`: nothing of the pig's is left, the turn is
/// over, and the caller has to find out what follows.
pub fn go_on(world: &mut World) -> bool {
    const FAREWELL: i32 = 0x39;
    let stage = &mut world.stage;
    if stage.waits_for_movement {
        stage.go(State::Waits);
        return true;
    }
    if stage.waits_to_run {
        // Only so much time is left.
        let left = stage.flight_length;
        (stage.before, stage.waits_to_run) = (stage.state, false);
        stage.turn_since = world.battle.clock - stage.turn_length + left;
        (stage.turn_time, stage.state) = (left, State::Normal);
        world.battle.waits_for_fall = false;
        world.narrow(false);
        world.view(View::Ready, false);
        world.stage.is_held = true;
        return true;
    }
    if stage.waits_to_settle {
        stage.go(State::Settles);
        return true;
    }
    if stage.shows_shot {
        return false;
    }
    stage.go(State::Normal);
    let pig = world.stage.pig();
    world.look_at(Some(pig));
    world.view(View::Ready, true);
    if world.stage.is_firing {
        world.narrow(false);
        if pig_mut(world, pig).shots == 0 || world.stage.weapon == FAREWELL {
            world.drop_weapon();
            let has_finished = pig_mut(world, pig).has_finished;
            let stage = &mut world.stage;
            (stage.waits_to_run, stage.waits_for_movement) = (false, !has_finished);
            (stage.waits_to_settle, stage.shows_shot) = (false, false);
            stage.go(State::Waits);
        }
    }
    world.stage.is_firing = false;
    true
}

/// The turn waits until a pig has finished its movement, whatever it waited for before.
pub fn wait_for_movement(world: &mut World) {
    let stage = &mut world.stage;
    if stage.state < State::Waits {
        stage.waits_for_movement = true;
        stage.before = stage.state;
    }
    stage.state = State::Waits;
}

/// What the rest since the last turn has done to a pig: healed it in some buildings, brought it round, or poisoned it further.
pub fn begin_turn_of(world: &mut World, id: ThingId) {
    const POISON: i32 = 10 << 7;
    if world.battle.turn == 0 {
        return;
    }
    if pig_mut(world, id).state == Pig::ABOARD[1] {
        rest_in_building(world, id);
    }
    let chooses = world.stage.chooses_pig;
    let ailments = &mut pig_mut(world, id).ailments;
    if !chooses && ailments.sorts & Ailments::STUNNED != 0 {
        ailments.stunned_turns = ailments.stunned_turns.wrapping_add(1);
        if ailments.stunned_turns == 1 {
            ailments.sorts ^= Ailments::STUNNED;
            (ailments.stunned_since, ailments.stunned_turns) = (0, 0);
        }
    }
    if ailments.sorts & Ailments::POISONED != 0 {
        crate::hurt::pig(world, id, POISON, crate::hurt::By::Poison);
    }
    scenery::undisguise(world, id);
}

fn rest_in_building(world: &mut World, id: ThingId) {
    const SHELTER: i32 = 1;
    const HOSPITAL: i32 = 2;
    const REST: i32 = 50 << 7;
    let Some(building) = pig::shell(world, id) else { return };
    let Kind::Building(building) = &world.thing(building).kind else { return };
    let sort = building.sort;
    let (missing, _) = needs(world, id);
    let most = match sort {
        SHELTER => REST,
        HOSPITAL => i32::MAX,
        _ => return,
    };
    if missing >= 0 {
        pig::heal(world, id, missing.min(most));
    }
}

/// Turns a pig that stands, or what it sits in, by hand.
pub fn turn(world: &mut World, id: ThingId, by: i32) {
    let pig = pig_mut(world, id);
    if pig.state == Pig::FALLS || pig.is_firing {
        return;
    }
    if Pig::ABOARD.contains(&pig.state) {
        if let Some(shell) = pig::shell(world, id) {
            crate::vehicle::turn(world, shell, by);
        }
    } else if by != 0 {
        pig.told |= Pig::TURNS;
        (pig.turned_by, pig.looks) = (by, (pig.looks - by) & 0xfff);
    }
}

/// One line of the list of weapons to choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Entry {
    pub weapon: i32,
    pub count: i32,
    pub sort: Line,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Line {
    #[default]
    Empty,
    /// There is none left.
    UsedUp,
    There,
}

/// Room for lines in the list, and the one that always says "pass the turn".
pub const LINES: usize = 64;
const PASS_LINE: usize = 15;
const PASS: i32 = 0x41;

/// Puts together what a pig can choose from: the weapons it holds or those of what it sits in, then its skills, then what it
/// has found.
pub fn update_menu(world: &mut World, id: ThingId) {
    if !can_choose(world, id) {
        stop_menu(world);
    }
    let pig = pig_mut(world, id);
    let is_aboard = Pig::ABOARD.contains(&pig.state);
    // From inside, only help from the air can be called.
    let can_use = |item: &&pig::Item| !is_aboard || CALLS.contains(&item.weapon);
    let own = pig.load.0.clone();
    let first = match pig::seat(world, id).map(|shell| &world.thing(shell).kind) {
        Some(Kind::Vehicle(vehicle)) => vehicle.load.0.clone(),
        Some(Kind::Building(building)) => building.load.0.clone(),
        _ => own.iter().filter(|item| !item.usable && !is_skill(item)).copied().collect(),
    };
    let skills = own.iter().filter(|item| !item.usable && is_skill(item)).filter(can_use);
    let found = own.iter().filter(|item| item.usable).filter(can_use);
    let mut lines = [Entry::default(); LINES];
    for (line, item) in lines.iter_mut().zip(first.iter().chain(skills).chain(found)) {
        let sort = if item.count == 0 { Line::UsedUp } else { Line::There };
        *line = Entry { weapon: item.weapon, count: item.count, sort };
    }
    lines[PASS_LINE] = Entry { weapon: PASS, count: pig::Item::ENDLESS, sort: Line::There };
    world.stage.menu = lines;
}

fn is_skill(item: &pig::Item) -> bool {
    item.weapon > 0x31
}

/// Not while it falls, slides, swims or uses something.
pub(crate) fn can_choose(world: &mut World, id: ThingId) -> bool {
    let pig = pig_mut(world, id);
    (0..Pig::FALLS).contains(&pig.state) && pig.slides_for <= 0 && pig.swims_for <= 0 && !pig.charges && !pig.is_firing
}

/// Closes the list, and the weapon in hand comes out again.
fn stop_menu(world: &mut World) {
    if !std::mem::take(&mut world.stage.menu_is_open) {
        return;
    }
    world.wish(Wish::Sound { number: 0x60, volume: 100, pan: 100, pitch: 100, place: None, sort: 0 });
    world.stage.state = world.stage.before;
    world.draw_weapon(true);
}
