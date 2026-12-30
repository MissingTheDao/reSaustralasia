//! After a shot: who was hurt and who dies is shown one after the other, somebody has something to say about it, and then
//! the turn is over.

use crate::hurt::{self, By};
use crate::jumping::be_firm;
use crate::motion::gesture;
use crate::pig::{pig_mut, Pig};
use crate::stage::State;
use crate::turns::{gone, next_turn, squad, still_in};
use crate::use_weapon::go_on;
use crate::world::{ThingId, View, Wish, World};

/// In 128ths of what the player sees: a pig with less than this shows that it was hurt.
const BADLY_HURT: i32 = 0xa00;

/// How the battle goes for the side at play, or how it has just gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fortune {
    Good,
    Bad,
}

/// What the commentator has said and what he says next. He goes through his words in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Comments {
    /// Has spoken at the beginning of this turn, and at its end.
    pub at_start: bool,
    pub at_end: bool,
    /// Has said once that a medal is still to be had for something, and that one lies about.
    pub told_of_order: bool,
    pub told_of_medal: bool,
    /// Numbers of the next words when the battle goes badly, very badly, well, and is nearly won.
    pub bad: i8,
    pub desperate: i8,
    pub good: i8,
    pub nearly_won: i8,
}

impl Default for Comments {
    fn default() -> Self {
        let (at_start, at_end, told_of_order, told_of_medal) = (false, false, false, false);
        Comments { at_start, at_end, told_of_order, told_of_medal, bad: 1, desperate: 1, good: 1, nearly_won: 1 }
    }
}

/// Of eight words the next one, beginning again with the first.
fn next_of_eight(number: i8) -> i8 {
    if number >= 8 { 1 } else { number + 1 }
}

/// After a movement or a wait: goes on with the turn, or finds out what follows it.
pub fn after_waiting(world: &mut World) {
    if go_on(world) {
        return;
    }
    world.stage.is_held = false;
    if world.stage.state == State::Settles {
        return after_death(world);
    }
    match comment_on_shot(world) {
        None => next_turn(world),
        Some(fortune) => {
            let before = world.stage.state;
            (world.stage.before, world.stage.state) = (before, State::Settles);
            let pig = world.stage.pig();
            let is_there = !matches!(pig_mut(world, pig).state, Pig::GONE | Pig::DEAD);
            let shown = if is_there { Some(pig) } else { first_alive(world, world.stage.at_play) };
            let Some(shown) = shown else { return world.view(View::Pig, false) };
            react(world, shown, fortune);
            show(world, Some(shown));
        }
    }
}

/// Shows the next pig that was hurt or dies. When there is none, somebody may have something to say, and then the next turn begins.
pub fn after_death(world: &mut World) {
    let victim = find_victim(world);
    world.stage.victim = victim;
    if let Some(victim) = victim {
        return if pig_mut(world, victim).state == Pig::DIES { show_death(world, victim) } else { show_wound(world, victim) };
    }
    let fortune = comment_on_shot(world);
    (world.battle.deaths, world.battle.wounded) = ([0; 3], [0; 2]);
    let Some(fortune) = fortune else {
        world.stage.state = State::Normal;
        return next_turn(world);
    };
    world.stage.go(State::Settles);
    let pig = world.stage.pig();
    let shown = if pig_mut(world, pig).state == Pig::GONE { first_alive(world, world.stage.at_play) } else { Some(pig) };
    if let Some(shown) = shown {
        react(world, shown, fortune);
    }
    show(world, shown);
}

fn show(world: &mut World, pig: Option<ThingId>) {
    world.look_at(pig);
    world.view(View::Portrait, true);
}

/// Is pleased, or not.
fn react(world: &mut World, pig: ThingId, fortune: Fortune) {
    gesture(world, pig, match fortune {
        Fortune::Good => 15,
        Fortune::Bad => 16,
    });
}

fn is_of_side_at_play(world: &mut World, id: ThingId) -> bool {
    let pig = world.stage.pig();
    let owner = pig_mut(world, pig).owner;
    owner == pig_mut(world, id).owner
}

fn show_wound(world: &mut World, victim: ThingId) {
    show(world, Some(victim));
    world.battle.wounded[0] += 1;
    if !is_of_side_at_play(world, victim) {
        world.battle.wounded[1] += 1;
    }
    world.stage.hurt_since = world.battle.clock;
    world.stage.go(State::PigHurt);
}

fn show_death(world: &mut World, victim: ThingId) {
    const REGRETS: i32 = 8;
    pig_mut(world, victim).death_is_shown = true;
    show(world, Some(victim));
    world.battle.deaths[0] += 1;
    if is_of_side_at_play(world, victim) {
        let pig = world.stage.pig();
        gesture(world, pig, REGRETS);
        world.battle.deaths[2] += 1;
    } else {
        world.battle.deaths[1] += 1;
    }
    world.stage.death_since = world.battle.clock;
    world.stage.go(State::PigDies);
}

/// The first pig of a side that is neither gone nor waits for its next life.
pub(crate) fn first_alive(world: &World, seat: usize) -> Option<ThingId> {
    squad(world, seat).into_iter().find(|&id| !matches!(crate::turns::state_of(world, id), Pig::GONE | Pig::DEAD))
}

/// Goes through the pigs, side by side, and takes stock of each, until one has something to show.
fn find_victim(world: &mut World) -> Option<ThingId> {
    for seat in 0..world.stage.players.len() {
        for id in squad(world, seat) {
            if matches!(pig_mut(world, id).state, Pig::GONE | Pig::DEAD) {
                continue;
            }
            let pain = take_stock(world, id);
            let is_dying = matches!(pig_mut(world, id).state, Pig::DIES | Pig::LEAVES);
            if is_dying || pain > 0 && world.thing(id).health < BADLY_HURT {
                return Some(id);
            }
        }
    }
    None
}

/// What the last shot has done to a pig: it dies if nothing is left of it, or shows how it feels. Everything that only counts for
/// one shot begins anew. Gives back the health it lost.
pub fn take_stock(world: &mut World, id: ThingId) -> i32 {
    /// What the player sees, without the fraction.
    const WHOLE: i32 = !0x7f;
    const HARD: i32 = 30 << 7;
    const VERY_HARD: i32 = 60 << 7;
    const FEELS_SICK: i32 = 11;
    let pig = pig_mut(world, id);
    let pain = std::mem::take(&mut pig.pain);
    (pig.mines_laid, pig.gases) = (0, 0);
    (pig.ailments.shows_for, pig.ailments.ends) = (0, false);
    let thing = world.thing_mut(id);
    thing.health = thing.health.max(0);
    hurt::pig(world, id, 0, By::Weakness);
    let health = world.thing(id).health;
    let pig = pig_mut(world, id);
    let is_ill = pig.ailments.sorts != 0;
    if pig.state != Pig::DIES && pain > 0 {
        let number = match pain & WHOLE {
            _ if is_ill => FEELS_SICK,
            _ if health >= BADLY_HURT => 0,
            loss if loss > VERY_HARD => 3,
            loss if loss > HARD => 2,
            _ => 1,
        };
        gesture(world, id, number);
    }
    let pig = pig_mut(world, id);
    (pig.was_struck, pig.pellets) = (false, 0);
    be_firm(world, id);
    pain
}

/// How the side at play stands among the others: ahead, behind, level with all, or somewhere between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    First,
    Last,
    Level,
    Between,
}

impl Standing {
    /// Of a number among those of the others. Who shares the first place is not first.
    fn of(mine: i32, others: &[i32], none: [i32; 2]) -> [std::cmp::Ordering; 2] {
        // Without others the original compares with numbers nobody has.
        let best = others.iter().copied().fold(none[0], i32::max);
        let worst = others.iter().copied().fold(none[1], i32::min);
        [mine.cmp(&best), mine.cmp(&worst)]
    }
}

fn standing(world: &mut World) -> Standing {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let at_play = world.stage.at_play;
    let is_alone = world.battle.sides == 1;
    if is_alone && world.stage.players[at_play].by_computer {
        return Standing::Between;
    }
    let others: Vec<usize> = (0..world.stage.players.len()).filter(|&seat| seat != at_play).collect();
    if !is_alone && world.battle.crates_return {
        let scores: Vec<i32> = others.iter().map(|&seat| world.stage.players[seat].score).collect();
        let by_score = Standing::of(world.stage.players[at_play].score, &scores, [-16000, 16000]);
        if by_score[0] != Equal && by_score[1] != Equal {
            return match by_score {
                [Greater, _] => Standing::First,
                [_, Less] => Standing::Last,
                _ => Standing::Between,
            };
        }
        // Points decide nothing: then health does.
        let by_health = compare_health(world, at_play, &others);
        return match (by_score[0] == Equal, by_score[1] == Equal) {
            (true, false) => if by_health[0] == Greater { Standing::First } else { Standing::Between },
            (true, true) if by_health == [Equal, Equal] => Standing::Level,
            (true, true) if by_health[0] == Greater => Standing::First,
            _ => if by_health[1] == Less { Standing::Last } else { Standing::Between },
        };
    }
    match compare_health(world, at_play, &others) {
        [Equal, Equal] => Standing::Level,
        [Greater, _] => Standing::First,
        [_, Less] => Standing::Last,
        _ => Standing::Between,
    }
}

fn compare_health(world: &mut World, at_play: usize, others: &[usize]) -> [std::cmp::Ordering; 2] {
    let mine = crate::turns::add_up_health(world, at_play);
    let others: Vec<i32> = others.iter().map(|&seat| crate::turns::add_up_health(world, seat)).collect();
    Standing::of(mine, &others, [-1, 1_000_000])
}

fn comment(world: &mut World, about: i32, number: i8) {
    world.wish(Wish::Comment { about, number: number.into() });
}

/// What each nation's pigs say about how it goes for them.
const OF_NATION: i32 = 14;

/// Four cheers of the side at play, one after the other.
fn cheer(world: &mut World) {
    let pig = world.stage.pig();
    let nation = pig_mut(world, pig).side;
    let seat = &mut world.stage.players[world.stage.at_play];
    let number = seat.next_cheer;
    seat.next_cheer = if number >= 4 { 1 } else { number + 1 };
    comment(world, OF_NATION + nation, number);
}

/// The four behind them are complaints.
fn complain(world: &mut World) {
    let pig = world.stage.pig();
    let nation = pig_mut(world, pig).side;
    let seat = &mut world.stage.players[world.stage.at_play];
    let number = seat.next_complaint;
    seat.next_complaint = if number >= 8 { 5 } else { number + 1 };
    comment(world, OF_NATION + nation, number);
}

/// Whether anybody can be heard at all now.
fn can_comment(world: &World) -> bool {
    !world.battle.shows_mines && still_in(world, world.stage.at_play) != 0 && world.battle.has_speech
}

/// Says something about what the last shot has done, if it fits how the battle stands. Whether it was good news.
fn comment_on_shot(world: &mut World) -> Option<Fortune> {
    if world.stage.comments.at_end || !can_comment(world) {
        return None;
    }
    let at_play = world.stage.at_play;
    let has_others = (0..world.stage.players.len()).any(|seat| seat != at_play && still_in(world, seat) > 0);
    if world.battle.talks() {
        return None;
    }
    let standing = standing(world);
    let [_, others_lost, own_lost] = world.battle.blown_up;
    let [_, others_died, own_died] = world.battle.deaths;
    let others_wounded = world.battle.wounded[1];
    let fortune = if world.battle.sides == 1 {
        if !has_others || world.stage.players[at_play].by_computer {
            return None;
        }
        match standing {
            Standing::First if others_lost > 0 || others_died > 0 => {
                let number = world.stage.comments.good;
                world.stage.comments.good = next_of_eight(number);
                comment(world, 2, number);
                Fortune::Good
            }
            Standing::Last if own_lost > 0 || own_died > 0 => {
                let number = world.stage.comments.bad;
                world.stage.comments.bad = next_of_eight(number);
                comment(world, 0, number);
                Fortune::Bad
            }
            _ => return None,
        }
    } else {
        if !world.battle.crates_return && !has_others {
            return None;
        }
        let mut rarely = || world.random.draw() & 3 == 0;
        match standing {
            Standing::First if others_lost > 0 || others_died > 0 || others_wounded > 0 && rarely() => {
                cheer(world);
                Fortune::Good
            }
            Standing::Last if others_lost == 0 && others_died == 0 && own_lost > 0 && own_died > 0 || others_wounded == 0 && rarely() => {
                complain(world);
                Fortune::Bad
            }
            _ => return None,
        }
    };
    world.stage.comments.at_end = true;
    Some(fortune)
}

/// Says something at the beginning of a turn, when somebody is about to win. Whether it did.
pub(crate) fn comment_on_battle(world: &mut World) -> bool {
    if world.stage.comments.at_start || world.stage.state != State::NextPlayer || !can_comment(world) {
        return false;
    }
    if world.battle.talks() {
        return false;
    }
    let standing = standing(world);
    if world.battle.sides != 1 {
        if standing == Standing::First && world.random.draw() & 7 == 0 {
            cheer(world);
            // The original notes this as if it had been said at the end of the turn: there nothing more comes, and here the
            // pig salutes all the same.
            world.stage.comments.at_end = true;
        }
        return false;
    }
    let at_play = world.stage.at_play;
    if world.stage.players[at_play].by_computer {
        return false;
    }
    let computer = world.stage.players.iter().position(|seat| seat.by_computer);
    if computer.is_some_and(|seat| still_in(world, seat) == 1 && gone(world, seat) > 0) {
        remind(world);
    }
    if !world.stage.comments.at_start {
        let is_weak = |world: &World| computer.is_some_and(|seat| still_in(world, seat) < 3 && gone(world, seat) > 0);
        if standing == Standing::First && is_weak(world) && world.random.draw() & 3 == 0 {
            let number = world.stage.comments.nearly_won;
            world.stage.comments.nearly_won = next_of_eight(number);
            comment(world, 3, number);
            world.stage.comments.at_start = true;
        } else if standing == Standing::Last && gone(world, at_play) > 2 && world.random.draw() & 3 == 0 {
            let number = world.stage.comments.desperate;
            world.stage.comments.desperate = next_of_eight(number);
            comment(world, 1, number);
            world.stage.comments.at_start = true;
        }
    }
    world.stage.comments.at_start
}

/// Before the last enemy falls: there are still medals to be had. Said once for each reason, and later now and then.
fn remind(world: &mut World) {
    const ORDER: i32 = 10;
    const MEDAL: i32 = 11;
    /// Orders of the mission that give a medal.
    const GIVES_MEDAL: [u16; 2] = [2, 8];
    let lies_about = world.pickups.iter().any(|&id| {
        let thing = world.thing(id);
        thing.active && matches!(&thing.kind, crate::thing::Kind::Pickup(pickup) if pickup.sort == crate::pickup::Sort::Medal)
    });
    let can_be_earned = world.order.iter().any(|&id| {
        let thing = world.thing(id);
        thing.active && thing.order.is_some_and(|order| GIVES_MEDAL.contains(&order.code))
    });
    let about = if can_be_earned && !world.stage.comments.told_of_order {
        world.stage.comments.told_of_order = true;
        ORDER
    } else if lies_about && !world.stage.comments.told_of_medal {
        world.stage.comments.told_of_medal = true;
        MEDAL
    } else if world.random.draw() & 3 == 0 {
        match (can_be_earned, lies_about) {
            (true, _) => ORDER,
            (_, true) => MEDAL,
            _ => return,
        }
    } else {
        return;
    };
    world.comment_by_lot(about);
    world.stage.comments.at_start = true;
}
