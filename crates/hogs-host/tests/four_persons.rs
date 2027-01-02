//! Four persons at one PC: every level that is offered to four, played to its end by keys. What each of the four would press comes from the game's own
//! computer player, which thinks on a copy; nobody in these battles is a computer. `HOGS_DATA` names the folder of an installed game.

#[allow(dead_code, reason = "shared with those that play the campaign")]
mod by_keys;

use std::path::PathBuf;
use std::time::Instant;

use by_keys::{advice, strength, Held};
use hogs_formats::Files;
use hogs_host::hands::{Hands, Plugged};
use hogs_host::pad::{read, Bindings, Devices, PadState};
use hogs_host::play::{play_back, step, Play};
use hogs_host::recording::{note, Beginning, Heard, Recorder, Replay, Stop};
use hogs_render::pages::menu::players::Holder;
use hogs_render::hud::text::Texts;
use hogs_render::pages::score::ScorePage;
use hogs_sim::computer::Computer;
use hogs_sim::game::Shell;
use hogs_sim::random::Random;
use hogs_sim::several::{Group, PartyRules, Place, Rule, Several};
use hogs_sim::stage::{keys, Outcome, State};
use hogs_sim::thing::Kind;
use hogs_sim::world::World;

struct Installed(PathBuf);

impl Files for Installed {
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let mut path = self.0.clone();
        for part in name.split('/') {
            let entries = std::fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            path = entries.flatten().map(|entry| entry.path()).find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(part))).ok_or_else(|| format!("{name} is missing"))?;
        }
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// What came out of a battle.
struct Fought {
    end: Option<State>,
    steps: u32,
    /// Who was at play, one for each turn.
    order: Vec<usize>,
    /// Turns in which somebody was passed over who still had a living pig.
    passed_over: usize,
}

/// `most`: steps after which it is given up.
fn fight(files: &Installed, several: &Several, texts: &Texts, most: u32) -> Fought {
    let beginning = Beginning { choice: several.choice(5), computers_walk: true, repairs: Default::default(), has_speech: false, volumes: [0, 0], names: several.names(|number| texts.of_menus(number)) };
    let mut recording = Vec::new();
    let mut play = Play::begin(files, &beginning, &mut recording).unwrap();
    let players = several.squads.len();
    assert_eq!(play.world.stage.players.len(), players);
    assert!(play.world.stage.players.iter().all(|seat| !seat.by_computer), "all four are persons");
    let mut squads = vec![0; players];
    for &pig in &play.world.pigs {
        if let Kind::Pig(pig) = &play.world.thing(pig).kind { squads[pig.owner.unwrap()] += 1 }
    }
    assert_eq!(squads, vec![several.rules.pigs(players); players]);
    let go = |world: &mut _, mut held: Held, _: &mut u32| step(world, &mut held);
    let mut fought = Fought { end: None, steps: 0, order: Vec::new(), passed_over: 0 };
    let (mut turn, mut minds, mut in_turn) = (-1, Computer::default(), 0);
    while fought.end.is_none() && fought.steps < most {
        let world = &play.world;
        let side = world.stage.at_play;
        if world.stage.state == State::Normal && world.battle.turn != turn {
            fought.order.push(side);
            (turn, minds, in_turn) = (world.battle.turn, Computer { is_perfect: true, ..Computer::default() }, 0);
        }
        in_turn += 1;
        let mut held = advice(&go, world, side, 0, &mut minds, in_turn < 1300);
        let asks = matches!(world.stage.state, State::Opening | State::GetReady | State::NextPlayer | State::Left | State::Decided);
        if asks && fought.steps % 12 < 6 { held.0 |= keys::ACTION }
        fought.steps += 1;
        // Who still has a living pig when the turn is handed on. In a slaughter the dead come back later than that.
        let alive: Vec<bool> = (0..players).map(|player| strength(world, player).1 > 0.0).collect();
        if let Outcome::Ends(state) = play.step(&Heard::default(), &mut held).unwrap() { fought.end = Some(state) }
        let next = play.world.stage.at_play;
        if next != side && fought.steps > 1 && !fought.order.is_empty() {
            fought.passed_over += (1..players).map(|by| (side + by) % players).take_while(|&other| other != next).filter(|&other| alive[other]).count();
        }
    }
    if fought.end.is_some() {
        let winners: Vec<usize> = (0..players).filter(|&player| play.world.stage.winners[player]).collect();
        let winner = Some(&winners[..]).filter(|all| all.len() == 1).map(|all| all[0]);
        let score = several.score(&play.world, winner, fought.end != Some(State::Decided));
        assert_eq!((score.players.len(), score.winner), (players, winner));
        println!("    winners {winners:?}, points {:?}", score.players.iter().map(|its| (its.killed, its.killed_own, its.total, its.score)).collect::<Vec<_>>());
        ScorePage::load(files, &score, false).unwrap();
    }
    let played = play.end().unwrap();
    let (again, repeated, stop) = play_back(files, &recording, |_, _| {}).unwrap();
    assert_eq!((again.random.0, repeated, stop), (played.random.0, fought.steps, Stop::End), "it plays back");
    fought
}

/// `LEVELS=n` the first so many (4), `FROM=n` from which on, `MOST=steps`, `ROUNDS=1|2|3` with an end after 10, 20 or 30 rounds.
#[test]
fn four_persons_play_to_the_end() {
    let files = Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into());
    let number = |name: &str, usual: usize| std::env::var(name).map_or(usual, |v| v.parse().unwrap());
    let texts = Texts::load(&files).unwrap();
    let levels = Group::ALL.into_iter().flat_map(|group| group.levels().iter().filter(|level| level.is_for(4)).map(move |&level| (group, level)));
    for (i, (group, level)) in levels.enumerate().skip(number("FROM", 0)).take(number("LEVELS", 2)) {
        let (began, mut random) = (Instant::now(), Random(i as u32 + 1));
        let mut rules = PartyRules::default();
        rules.change(Rule::SuddenDeath, number("ROUNDS", 0) as i32);
        let mut several = Several::seat(&[Place::Person; 4], rules, &mut random).unwrap();
        (0..4).for_each(|player| several.prepare(player, &mut random));
        several.choose_level(group, level);
        let names: Vec<_> = several.squads.iter().map(|squad| squad.nation).collect();
        assert!((0..4).all(|a| (0..a).all(|b| names[a] != names[b])), "four nations: {names:?}");
        let fought = fight(&files, &several, &texts, number("MOST", 90_000) as u32);
        let shares: Vec<usize> = (0..4).map(|player| fought.order.iter().filter(|&&at| at == player).count()).collect();
        println!("{i} {group:?} map {}: {:?} after {} steps, {} turns {shares:?}, passed over {}, first {:?}, {:.0} s", level.mission, fought.end, fought.steps, fought.order.len(), fought.passed_over, &fought.order[..fought.order.len().min(8)], began.elapsed().as_secs_f64());
        assert_eq!(fought.passed_over, 0, "nobody is passed over");
        assert!(fought.end.is_some(), "map {} has no end", level.mission);
    }
}

/// How the pads come to the battle.
enum Way {
    /// One that goes round: everybody is given what it holds.
    Round(Devices),
    Own(Hands),
}

/// The keys of a pad, and what no pad has: the computer's choice of a weapon by its number, for whoever is at play.
struct Pads<'a> {
    way: &'a mut Way,
    at_play: usize,
    beyond: u32,
}

impl Shell for Pads<'_> {
    fn keys(&mut self, player: usize, moves: bool) -> (u32, u32) {
        let (held, stick) = match self.way {
            Way::Round(devices) => read(devices, &Bindings::CONSOLE, moves),
            Way::Own(hands) => hands.keys(player, &Bindings::CONSOLE, moves),
        };
        (held | if player == self.at_play { self.beyond } else { 0 }, stick)
    }
    fn alarm(&mut self, _: i32, _: i32) -> i32 {
        -1
    }
}

/// How somebody would have to hold a pad for these keys. The stick of a pad knows only every other place.
fn on_pad(held: Held) -> PadState {
    let buttons = (0..16).filter(|bit| held.0 >> bit & 1 != 0).fold(0, |all, bit| all | Bindings::CONSOLE.buttons[bit]);
    let sticks = held.1.to_le_bytes().map(|way| match i16::from(way as i8) {
        0 => 0,
        way => ((way / 2 + way.signum() * 64).clamp(-128, 127)) << 8,
    });
    PadState { buttons, sticks }
}

/// The number of the pad each of them has. Not in their order.
const NUMBERS: [u8; 4] = [3, 1, 4, 2];

/// A whole battle. With pads of their own the three who are not at play press whatever they like. `pulls_out`: every fifth turn begins without the pad of its owner,
/// or loses it on the way. Gives back a note of the battle after every step, how it ended and how often the game had to ask.
fn fight_with_pads(files: &Installed, several: &Several, texts: &Texts, is_round: bool, pulls_out: bool) -> (Vec<u32>, Option<State>, usize) {
    const MOST: usize = 90_000;
    let beginning = Beginning { choice: several.choice(5), computers_walk: true, repairs: Default::default(), has_speech: false, volumes: [0, 0], names: several.names(|number| texts.of_menus(number)) };
    let mut world = hogs_host::play::open(files, &beginning).unwrap();
    let mut recording = Vec::new();
    let mut recorder = Recorder::begin(&mut recording, &beginning).unwrap();
    let mut way = match is_round {
        true => Way::Round(Devices::default()),
        false => Way::Own(Hands::new(NUMBERS.map(|number| (true, Some(Holder::Pad(number)))), false)),
    };
    if let Way::Own(hands) = &way { recorder.hold(hands.holders()) }
    let go = |world: &mut World, mut held: Held, _: &mut u32| step(world, &mut held);
    let (mut notes, mut end, mut dice) = (Vec::new(), None, Random(77));
    let (mut turn, mut minds, mut in_turn) = (-1, Computer::default(), 0);
    let (mut gone, mut asked, mut stood) = (None, 0, 0);
    while end.is_none() && notes.len() < MOST {
        let (side, state) = (world.stage.at_play, world.stage.state);
        if state == State::Normal && world.battle.turn != turn {
            (turn, minds, in_turn) = (world.battle.turn, Computer { is_perfect: true, ..Computer::default() }, 0);
        }
        in_turn += 1;
        let (mut held, mut is_new) = (Held::default(), false);
        if state == State::Paused {
            // Somebody plugs it in again, presses once, lets go and goes on.
            assert!(pulls_out, "nobody but the one at play can pause");
            stood += 1;
            match stood {
                1..=20 => assert!(matches!(&way, Way::Own(hands) if hands.waits_for() == Some(side))),
                21 => (gone, is_new) = (None, true),
                25 => held.0 = keys::START,
                _ => {}
            }
        } else {
            held = advice(&go, &world, side, 0, &mut minds, in_turn < 1300);
            held.0 &= !(keys::START | keys::SELECT);
            let asks = matches!(state, State::Opening | State::GetReady | State::NextPlayer | State::Left | State::Decided);
            if asks && notes.len() % 12 < 6 { held.0 |= keys::ACTION }
            let is_time = in_turn == 40 && turn % 10 == 0 || state == State::NextPlayer && turn % 10 == 5;
            if pulls_out && gone.is_none() && is_time && world.battle.turn % 5 == 0 && stood != -1 { (gone, stood) = (Some(NUMBERS[side]), 0) }
        }
        if state != State::Paused && stood > 20 { (asked, stood) = (asked + 1, -1) }
        if in_turn == 1 { stood = 0 }
        let pad = on_pad(held);
        match &mut way {
            Way::Round(devices) => devices.pad = Some(pad),
            Way::Own(hands) => {
                let pads = (0..4).filter(|&player| gone != Some(NUMBERS[player])).map(|player| {
                    // The others press anything, but not before the battle, where everybody counts, and not while a new owner is asked for.
                    let is_free = player != side && !matches!(state, State::Opening | State::Over | State::Paused);
                    let state = match () {
                        _ if player == side && is_new => PadState { buttons: 1, sticks: [0; 4] },
                        _ if player == side => pad,
                        _ if is_free => PadState { buttons: dice.draw() as u32 & 0x1ffff, sticks: [(); 4].map(|()| dice.draw() as i16) },
                        _ => PadState::default(),
                    };
                    (NUMBERS[player], state)
                });
                if hands.look(&Plugged { pads: pads.collect(), ..Plugged::default() }, &Bindings::CONSOLE, &world) { recorder.hold(hands.holders()) }
            }
        }
        let mut shell = Pads { way: &mut way, at_play: side, beyond: held.0 & !0xffff };
        if let Outcome::Ends(state) = recorder.step(&mut world, &Heard::default(), &mut shell, step).unwrap() { end = Some(state) }
        notes.push(note(&world));
    }
    recorder.end().unwrap();
    let (again, steps, stop) = play_back(files, &recording, |_, _| {}).unwrap();
    assert_eq!((again.random.0, steps as usize, stop), (world.random.0, notes.len(), Stop::End), "it plays back");
    if !is_round {
        let (_, mut replay) = Replay::read(&recording).unwrap();
        let mut world = hogs_host::play::open(files, &beginning).unwrap();
        replay.step(&mut world, step).unwrap();
        assert_eq!(replay.holders, NUMBERS.map(|number| Some(Holder::Pad(number))), "and says who held what");
    }
    (notes, end, asked)
}

/// Four pads, a whole battle: whatever the other three press, it is the battle of one pad that goes round. Then one with pads that are pulled out.
#[test]
fn each_with_a_pad_of_his_own() {
    let files = Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into());
    let texts = Texts::load(&files).unwrap();
    let mut random = Random(9);
    let mut several = Several::seat(&[Place::Person; 4], PartyRules::default(), &mut random).unwrap();
    (0..4).for_each(|player| several.prepare(player, &mut random));
    several.choose_level(Group::Rookies, Group::Rookies.levels()[0]);
    let began = Instant::now();
    let (round, end, _) = fight_with_pads(&files, &several, &texts, true, false);
    let (own, its_end, _) = fight_with_pads(&files, &several, &texts, false, false);
    let first = round.iter().zip(&own).position(|(a, b)| a != b);
    println!("{} and {} steps, {end:?} and {its_end:?}, first difference {first:?}, {:.0} s", round.len(), own.len(), began.elapsed().as_secs_f64());
    assert!(first.is_none() && round.len() == own.len() && end.is_some() && end == its_end);
    let (steps, end, asked) = fight_with_pads(&files, &several, &texts, false, true);
    println!("with pads pulled out: {} steps, {end:?}, asked {asked} times, {:.0} s", steps.len(), began.elapsed().as_secs_f64());
    assert!(end.is_some() && asked >= 2);
}
