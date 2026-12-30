//! From one turn to the next: who plays with which pig, when the battle is over, and how it begins.

use crate::aftermath::comment_on_battle;
use crate::makers;
use crate::mines;
use crate::motion::gesture;
use crate::pig::{pig_mut, Ailments, Pig};
use crate::stage::{Keys, Pace, State};
use crate::thing::{set_resting, Kind};
use crate::turn_events::begin_events;
use crate::use_weapon::{begin_turn_of, show_turret};
use crate::world::{Text, ThingId, View, Wish, World};

/// The pigs of a side, in the order in which they take their turns.
pub fn squad(world: &World, seat: usize) -> Vec<ThingId> {
    let is_its = |id: &ThingId| matches!(&world.thing(*id).kind, Kind::Pig(pig) if pig.owner == Some(seat));
    world.pigs.iter().copied().filter(is_its).collect()
}

pub(crate) fn state_of(world: &World, id: ThingId) -> i32 {
    match &world.thing(id).kind {
        Kind::Pig(pig) => pig.state,
        other => panic!("not a pig: {other:?}"),
    }
}

/// How many of a side are not out for good, and how many are.
pub(crate) fn still_in(world: &World, seat: usize) -> usize {
    squad(world, seat).into_iter().filter(|&id| state_of(world, id) != Pig::GONE).count()
}

pub(crate) fn gone(world: &World, seat: usize) -> usize {
    squad(world, seat).len() - still_in(world, seat)
}

/// Those that are neither gone nor wait for their next life.
pub(crate) fn alive(world: &World, seat: usize) -> usize {
    squad(world, seat).into_iter().filter(|&id| !matches!(state_of(world, id), Pig::GONE | Pig::DEAD)).count()
}

/// The health of a side is added up anew.
pub(crate) fn add_up_health(world: &mut World, seat: usize) -> i32 {
    let living = squad(world, seat).into_iter().filter(|&id| state_of(world, id) != Pig::DEAD);
    let health = living.map(|id| world.thing(id).health).fold(0, i32::wrapping_add);
    world.stage.players[seat].health = health;
    health
}

fn add_up_all(world: &mut World) {
    for seat in 0..world.stage.players.len() {
        add_up_health(world, seat);
    }
}

/// Whether a pig takes part in the battle, dead ones only where the dead come back.
fn takes_part(world: &World, id: ThingId) -> bool {
    match state_of(world, id) {
        Pig::GONE => false,
        Pig::DEAD => world.battle.crates_return,
        _ => true,
    }
}

fn can_act(world: &World, id: ThingId) -> bool {
    matches!(&world.thing(id).kind, Kind::Pig(pig) if pig.can_act(world.battle.crates_return))
}

fn is_out(world: &World, seat: usize) -> bool {
    !squad(world, seat).into_iter().any(|id| takes_part(world, id))
}

fn nobody_can_act(world: &World, seat: usize) -> bool {
    !squad(world, seat).into_iter().any(|id| can_act(world, id) && state_of(world, id) != Pig::GONE)
}

/// The next pig of a side, behind the one it played last, that is fit for something.
fn next_of(world: &World, seat: usize, is_fit: impl Fn(ThingId) -> bool) -> Option<ThingId> {
    let squad = squad(world, seat);
    let last = world.stage.players[seat].pig.and_then(|pig| squad.iter().position(|&id| id == pig));
    let start = last.map_or(0, |last| last + 1);
    let (before, behind) = squad.split_at(start);
    behind.iter().chain(before).copied().find(|&id| is_fit(id))
}

/// The next one that takes part.
pub fn next_pig(world: &World, seat: usize) -> Option<ThingId> {
    next_of(world, seat, |id| takes_part(world, id))
}

/// The next one that can do something, for a player who chooses among them.
pub fn next_fit_pig(world: &World, seat: usize) -> Option<ThingId> {
    next_of(world, seat, |id| state_of(world, id) != Pig::GONE && can_act(world, id))
}

/// Gives the turn to one of the pigs of the side at play.
pub(crate) fn put_pig(world: &mut World, pig: Option<ThingId>) {
    let seat = &mut world.stage.players[world.stage.at_play];
    seat.last_pig = std::mem::replace(&mut seat.pig, pig);
    world.battle.player.pig = pig;
    world.battle.player.by_computer = seat.by_computer;
}

/// The next side that still has pigs is at play.
pub(crate) fn next_side(world: &mut World) {
    let count = world.stage.players.len();
    // The original asks on and on. Here it is only called while somebody is left.
    for _ in 0..count {
        world.stage.at_play = (world.stage.at_play + 1) % count;
        world.battle.turn += 1;
        if world.battle.turn % count as i32 == 0 {
            world.stage.scores_shown = false;
        }
        if !is_out(world, world.stage.at_play) {
            break;
        }
    }
    let seat = &world.stage.players[world.stage.at_play];
    let has_pig = seat.pig.is_some();
    (world.battle.player.pig, world.battle.player.by_computer) = (seat.pig, seat.by_computer);
    if world.stage.chooses_pig && !has_pig {
        let first = squad(world, world.stage.at_play).first().copied();
        put_pig(world, first);
    }
}

/// Whether the battle goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    GoesOn,
    /// Nobody is left, or one side has the points it needs.
    Ends,
    Lost,
    Won,
    /// The shipped game does not notice when the only pig dies in the camp: it looks for the next one for ever.
    Never,
}

fn ending(world: &mut World) -> Ending {
    if !world.battle.shows_mines && !world.battle.crates_return {
        // Without points to win there is nothing to reach.
        world.battle.score_to_win = Some(0);
    }
    let world = &*world;
    let battle = &world.battle;
    if battle.shows_mines {
        /// Targets and dummies of the camp.
        const TARGETS: std::ops::RangeInclusive<i32> = 0x43..=0x47;
        const DUMMY: i32 = 0x4b;
        let is_target = |id: &ThingId| {
            let thing = world.thing(*id);
            let sort = thing.number - crate::scenery::sort::FIRST;
            matches!(thing.kind, Kind::Scenery(_)) && (TARGETS.contains(&sort) || sort == DUMMY)
        };
        let is_nobody_left = (0..world.stage.players.len()).all(|seat| is_out(world, seat));
        return match world.order.iter().any(is_target) {
            true if is_nobody_left && world.faults.repairs.camp_ends => Ending::Lost,
            true if is_nobody_left => Ending::Never,
            true => Ending::GoesOn,
            false => Ending::Won,
        };
    }
    if battle.crates_return {
        let best = world.stage.players.iter().map(|seat| seat.score).fold(-16000, i32::max);
        let is_reached = battle.score_to_win.is_some_and(|wanted| i32::from(wanted) <= best);
        return if is_reached { Ending::Ends } else { Ending::GoesOn };
    }
    let left = |by_computer: bool| {
        (0..world.stage.players.len()).filter(|&seat| world.stage.players[seat].by_computer == by_computer && !is_out(world, seat)).count()
    };
    match (left(false), left(true)) {
        (0, 0) if battle.sides == 1 => Ending::Lost,
        (0, 0) => Ending::Ends,
        (0, 1) => Ending::Lost,
        (1, 0) => Ending::Won,
        _ => Ending::GoesOn,
    }
}

/// Who has won is glad: the best where points count, all that are left otherwise.
fn cheer_winners(world: &mut World) {
    const JOY: i32 = 5;
    let best = world.stage.players.iter().map(|seat| seat.score).fold(-16000, i32::max);
    world.stage.winners = [false; 8];
    for seat in 0..world.stage.players.len() {
        let has_won = if world.battle.crates_return { world.stage.players[seat].score == best } else { !is_out(world, seat) };
        if let Some(place) = world.stage.winners.get_mut(seat) {
            *place = has_won;
        }
        if !has_won {
            continue;
        }
        for id in squad(world, seat) {
            if !matches!(state_of(world, id), Pig::GONE | Pig::DEAD) {
                gesture(world, id, JOY);
            }
        }
    }
}

fn count_round(world: &mut World) {
    world.battle.round = world.battle.turn / world.stage.players.len() as i32;
}

pub(crate) fn end_battle(world: &mut World) {
    count_round(world);
    cheer_winners(world);
    (world.stage.before, world.stage.state) = (State::Normal, State::Over);
}

/// The turn is over. Its traces go, and the next one begins, or the battle ends.
pub fn next_turn(world: &mut World) {
    world.wish(Wish::NextMessage);
    if world.battle.shows_mines && world.stage.late_lesson < 2 {
        world.stage.late_lesson = 0;
    }
    clean_up(world);
    retire(world);
    if world.stage.chooses_pig {
        bring_round(world);
    }
    (world.stage.comments.at_start, world.stage.comments.at_end) = (false, false);
    world.stage.was_hurried = false;
    // A demo only lasts for some rounds.
    let is_demo_over = world.stage.demo.is_some() && world.stage.demo_rounds.is_some_and(|rounds| world.battle.round >= rounds);
    if is_demo_over {
        end_battle(world);
    } else {
        match ending(world) {
            Ending::GoesOn => go_on(world),
            Ending::Never => {
                // Neither may keep the menu of the pause away.
                (world.stage.charge, world.stage.aims) = (0, false);
                world.faults.stands_still = true;
                return;
            }
            Ending::Ends => {
                end_battle(world);
                play_out(world);
            }
            end => {
                let somebody_is_left = (0..world.stage.players.len()).any(|seat| !is_out(world, seat));
                if somebody_is_left {
                    next_side(world);
                    if world.stage.players[world.stage.at_play].pig.is_none() {
                        let pig = next_pig(world, world.stage.at_play);
                        put_pig(world, pig);
                    }
                }
                end_battle(world);
                if end == Ending::Won { praise(world) } else { play_out(world) }
            }
        }
    }
    show_side(world);
}

/// The music of the end.
fn play_out(world: &mut World) {
    world.wish(Wish::Music { first: 2, then: 2, at_once: false });
}

fn praise(world: &mut World) {
    const WELL_DONE: i32 = 0x1c;
    /// In the camp it is a matter of how long it took.
    const FAST: i32 = 13;
    if !world.battle.training {
        return world.wish(Wish::Brag(WELL_DONE));
    }
    let (text, speech) = if world.battle.turn < FAST { (0xed, 0x1c) } else { (0xec, 0x1b) };
    world.wish(Wish::Message { text: Text::Plain(text), time: 1000, priority: 5 });
    world.wish(Wish::Speech { number: speech });
}

/// Nothing of the old turn goes on: no waiting, no alarm, no sight, no weapon.
fn clean_up(world: &mut World) {
    let stage = &mut world.stage;
    stage.is_held = false;
    stage.mines_laid = 0;
    if let Some(alarm) = stage.alarm.take() {
        stage.alarm_volume = 0;
        world.wish(Wish::EndSound(alarm));
    }
    world.battle.shows_event = false;
    world.wish(Wish::Telescope(false));
    world.battle.waits_for_fall = false;
    show_turret(world, true);
    let at_play = world.stage.at_play;
    if world.stage.players[at_play].by_computer {
        crate::computer::forget(world, at_play, true);
        world.battle.shows_event = false;
    }
    world.drop_weapon();
    let clock = world.battle.clock;
    let stage = &mut world.stage;
    (stage.flight_length, stage.flight_since) = (0, clock);
    (stage.waits_for_movement, stage.waits_to_run, stage.waits_to_settle, stage.shows_shot) = (false, false, false, false);
    if std::mem::take(&mut stage.menu_is_open) {
        world.wish(Wish::Sound { number: 0x60, volume: 100, pan: 100, pitch: 100, place: None, sort: 0 });
        if world.battle.shows_mines && world.battle.lesson.part == 1 {
            world.battle.lesson.part = 0;
            world.wish(Wish::EndMessage);
        }
    }
    let stage = &mut world.stage;
    (stage.flies_for_weapon, stage.flies_over_map) = (false, false);
    (stage.turn_time, stage.time_is_up, stage.turn_time_used) = (0, false, 0);
    (stage.turn_since, stage.state_since, stage.menu_since, stage.portrait_since) = (clock, clock, clock, clock);
    stage.pace = Pace::Usual;
    for seat in 0..world.stage.players.len() {
        let player = &world.stage.players[seat];
        if !player.by_computer {
            world.wish(Wish::EndShake { player: seat });
        }
    }
}

/// The pig that was at play stands still, and what it did in this turn is counted.
fn retire(world: &mut World) {
    let id = world.stage.pig();
    world.thing_mut(id).body.stop();
    set_resting(world, id);
    let pig = pig_mut(world, id);
    let killed = std::mem::take(&mut pig.record.killed_in_life);
    if (pig.record.most_killed as i8) < killed as i8 {
        pig.record.most_killed = killed;
    }
    pig.turns += 1;
    mines::search(world, id, false);
}

/// Pigs that were stunned a whole round ago come to themselves.
fn bring_round(world: &mut World) {
    let earliest = world.battle.turn - world.stage.players.len() as i32;
    for id in world.pigs.clone() {
        let ailments = &mut pig_mut(world, id).ailments;
        if ailments.sorts & Ailments::STUNNED != 0 && ailments.stunned_since <= earliest {
            ailments.stunned_since = 0;
            ailments.sorts ^= Ailments::STUNNED;
        }
    }
}

/// The next side is at play, with its next pig. Or it cannot do anything: then that is shown for a while.
fn go_on(world: &mut World) {
    /// A poisoned pig with less than this is as good as unfit, in 128ths.
    const WEAK: i32 = 0x500;
    next_side(world);
    count_round(world);
    let at_play = world.stage.at_play;
    if nobody_can_act(world, at_play) {
        let pig = next_pig(world, at_play);
        put_pig(world, pig);
        let pig = world.stage.pig();
        begin_turn_of(world, pig);
        return show_unfit(world);
    }
    world.stage.begins_turn = true;
    (world.stage.before, world.stage.state) = (State::Normal, State::NextPlayer);
    if world.stage.chooses_pig {
        let pig = world.stage.pig();
        if state_of(world, pig) == Pig::GONE || !can_act(world, pig) {
            let pig = next_fit_pig(world, at_play);
            put_pig(world, pig);
        }
        return;
    }
    let pig = next_pig(world, at_play);
    put_pig(world, pig);
    let id = world.stage.pig();
    let is_poisoned = pig_mut(world, id).ailments.sorts & Ailments::POISONED != 0;
    if !can_act(world, id) || is_poisoned && world.thing(id).health <= WEAK {
        show_unfit(world);
        begin_turn_of(world, id);
    }
}

fn show_unfit(world: &mut World) {
    world.stage.begins_turn = false;
    (world.stage.before, world.stage.state) = (State::Normal, State::NobodyFit);
}

/// The camera goes to the pig at play, what happens at the beginning of a turn happens, and the pig salutes.
fn show_side(world: &mut World) {
    /// How the camera looks from behind the pig.
    const READY: i32 = 4;
    world.stage.view_before = READY;
    world.narrow(false);
    let pig = world.stage.players[world.stage.at_play].pig;
    world.look_at(pig);
    world.view(View::Ready, true);
    if world.stage.person == Some(world.stage.at_play) {
        world.stage.others = Keys::default();
    }
    (world.stage.keys, world.stage.stick) = (Keys::default(), 0);
    begin_events(world);
    let has_spoken = comment_on_battle(world);
    if world.stage.state == State::NextPlayer {
        let pig = world.stage.pig();
        if !has_spoken && !world.stage.pigs_float && can_act(world, pig) {
            world.greet();
        }
        mines::search(world, pig, true);
    }
    add_up_all(world);
}

/// The first step of a battle, and once more when the opening is over.
pub fn begin_battle(world: &mut World) {
    world.battle.is_cold = matches!(world.battle.landscape, 0 | 2..=5 | 7);
    (world.stage.state_since, world.stage.battle_since) = (world.battle.clock, world.battle.clock);
    if world.stage.players[world.stage.at_play].pig.is_none() {
        world.stage.at_play = first_side(world);
    }
    world.stage.person = world.stage.players.iter().position(|seat| !seat.by_computer);
    let first = squad(world, world.stage.at_play).first().copied();
    put_pig(world, first);
    add_up_all(world);
    let pig = world.stage.pig();
    mines::search(world, pig, true);
    if world.stage.state == State::Opening {
        world.view(View::Overview, false);
        world.wish(Wish::Music { first: 2, then: 2, at_once: true });
        return;
    }
    let floats = |world: &World, id: ThingId| matches!(&world.thing(id).kind, Kind::Pig(pig) if pig.floats);
    let floating = if floats(world, pig) { Some(pig) } else { world.pigs.iter().copied().find(|&id| floats(world, id)) };
    if let Some(floating) = floating {
        world.stage.pigs_float = true;
        world.look_at(Some(floating));
    }
    if world.stage.pigs_float {
        world.view(View::Portrait, false);
        world.narrow(false);
        world.battle.shows_event = true;
    } else {
        world.look_at(Some(pig));
        world.view(View::Ready, true);
        world.narrow(false);
    }
    fill_sky(world);
    if world.battle.training {
        world.wish(Wish::Message { text: Text::Plain(210), time: 1000, priority: 5 });
        world.wish(Wish::Speech { number: 1 });
    } else {
        let word = (world.random.draw() & 3) + 0x18;
        world.wish(Wish::Brag(word));
    }
}

/// Alone against computers the first side begins, otherwise one by lot.
fn first_side(world: &mut World) -> usize {
    let count = world.stage.players.len();
    if world.battle.sides == 1 || count == 0 {
        return 0;
    }
    let seat = world.random.below(count as i32) as usize;
    if world.stage.players[seat].by_computer || !squad(world, seat).is_empty() { seat } else { 0 }
}

/// What flies around over the edges of the map. In the cold and in the camp there is less of it.
fn fill_sky(world: &mut World) {
    const COUNT: usize = 10;
    const EDGE: i16 = 0x3700;
    const WIDTH: i32 = 0x7bfe;
    const FIRST: i16 = -0x3dff;
    const COMMON: i32 = 0x17f;
    const RARER: [i32; 2] = [0x180, 0x181];
    let top = world.ground.heights.iter().copied().max().unwrap_or(0).wrapping_mul(2);
    for _ in 0..COUNT {
        let lot = &mut world.random;
        let edge = |drawn: i32| if drawn & 1 == 0 { EDGE } else { -EDGE };
        let [x, z] = if lot.draw() & 1 == 0 {
            let x = edge(lot.draw());
            [x, lot.below(WIDTH) as i16 + FIRST]
        } else {
            let x = lot.below(WIDTH) as i16 + FIRST;
            [x, edge(lot.draw())]
        };
        let y = top.wrapping_add((lot.draw() & 0x1ff) as i16 + 0x200);
        makers::fish(world, COMMON, [x, y, z], 0);
        if !world.battle.training && !world.battle.is_cold {
            for number in RARER {
                makers::fish(world, number, [x, y, z], 0);
            }
        }
    }
}
