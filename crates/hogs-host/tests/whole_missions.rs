//! Missions played to their real end without a person: see [`by_keys`]. `HOGS_DATA` names the folder of an installed game.

mod by_keys;

use std::path::PathBuf;
use std::time::Instant;

use by_keys::{ranks, strength, Player, PERSON};
use hogs_formats::Files;
use hogs_host::play::{play_back, step, Play};
use hogs_host::recording::{Beginning, Heard, Stop};
use hogs_sim::campaign::{Choice, CAMPAIGN};
use hogs_sim::random::Random;
use hogs_sim::setup::Squad;
use hogs_sim::stage::{keys, Outcome};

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

/// By hand: `MISSIONS=1,2 FROM=0 SEEDS=1 TURNS=60 WIDTH=4`, `TELL=1` for the way there, `KEEP=folder` for the recordings of what was won.
#[test]
#[ignore = "a tool: plays whole missions"]
fn missions_are_won_by_keys() {
    let files = Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into());
    let number = |name: &str, usual: u32| std::env::var(name).map_or(usual, |v| v.parse().unwrap());
    let places: Vec<usize> = std::env::var("MISSIONS").map_or((1..CAMPAIGN.len()).collect(), |v| v.split(',').map(|m| m.parse().unwrap()).collect());
    for place in places {
        for seed in number("FROM", 0)..number("FROM", 0) + number("SEEDS", 1) {
            let (began, mission) = (Instant::now(), CAMPAIGN[place]);
            let mut squads = [0, 1].map(|nation| Squad::recruit(nation, &mut Random(seed + 9))).to_vec();
            if number("RANKS", 1) != 0 { squads[PERSON].members.iter_mut().zip(ranks(place)).for_each(|(member, rank)| member.rank = rank) }
            let choice = Choice { mission, simple_weapons: false, recipe: None, enemy_is_perfect: false, squads, party: None, seed };
            let beginning = Beginning { choice, computers_walk: false, repairs: Default::default(), has_speech: false, volumes: [0, 0], names: Vec::new() };
            let mut recording = Vec::new();
            let mut play = Play::begin(&files, &beginning, &mut recording).unwrap();
            let (mut steps, mut turns, mut end) = (0, 0, None);
            let mut player = Player::default();
            while end.is_none() && turns < number("TURNS", 60) {
                let best = player.best_turn(&|world, mut held, _| step(world, &mut held), &play.world, 0, number("WIDTH", 4) as usize);
                for mut held in best.keys {
                    steps += 1;
                    let outcome = play.step(&Heard::default(), &mut held).unwrap();
                    end = if let Outcome::Ends(state) = outcome { Some(state) } else { None };
                }
                assert_eq!((end, play.world.random.0), (best.end, best.random), "the battle went as it was tried out");
                turns += 1;
                if number("TELL", 0) != 0 {
                    println!("  turn {}: {:?} score {:.0}, health and pigs {:?} against {:?}, {steps} steps, {:.0} s", play.world.battle.turn, best.way, best.score, strength(&play.world, 0), strength(&play.world, 1), began.elapsed().as_secs_f64());
                }
            }
            let is_won = end.is_some() && play.world.stage.winners[PERSON];
            println!("place {place} mission {mission} seed {seed}: {} {end:?}, {steps} steps, turn {}, lost {}, {:.0} s", if is_won { "WON" } else if end.is_some() { "lost" } else { "no end" }, play.world.battle.turn, play.world.stage.players[PERSON].lost, began.elapsed().as_secs_f64());
            play.end().unwrap();
            if let (true, Some(folder)) = (is_won, std::env::var_os("KEEP")) {
                std::fs::write(PathBuf::from(folder).join(format!("{place}-{seed}.hogsplay")), &recording).unwrap();
            }
        }
    }
}

/// Whoever waits for the enemy's turn to end may play with the stick: the enemy's pig is none of its business.
#[test]
fn a_stick_held_in_the_enemys_turn_moves_nobody() {
    let files = Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into());
    let play = |stick: u32, slips: bool, out: &mut Vec<u8>| {
        let squads = [0, 1].map(|nation| Squad::recruit(nation, &mut Random(9))).to_vec();
        let choice = Choice { mission: CAMPAIGN[1], simple_weapons: false, recipe: None, enemy_is_perfect: false, squads, party: None, seed: 0 };
        let mut play = Play::begin(&files, &Beginning { choice, computers_walk: false, repairs: Default::default(), has_speech: false, volumes: [0, 0], names: Vec::new() }, out).unwrap();
        play.world.faults.stick_slips = slips;
        let mut waited = 0;
        for step in 0..6000 {
            let is_mine = play.world.stage.at_play == PERSON;
            waited += u32::from(!is_mine);
            // Only to begin.
            let keys = if step < 60 && step % 12 < 6 { keys::ACTION } else { 0 };
            play.step(&Heard::default(), &mut by_keys::Held(keys, if is_mine { 0 } else { stick })).unwrap();
            if waited == 300 { break }
        }
        assert_eq!(waited, 300);
        let world = play.end().unwrap();
        (world.random.0, world.order.iter().map(|&id| world.thing(id).place()).collect::<Vec<_>>())
    };
    assert_eq!(play(0x8100, false, &mut Vec::new()), play(0, false, &mut Vec::new()));
    // In 0.1.0 it did move it, and what was recorded with that has to run as it did then.
    let mut recording = Vec::new();
    assert_ne!(play(0x8100, true, &mut recording), play(0, false, &mut Vec::new()));
    const VERSION: usize = b"HOGSPLAY".len();
    assert!(matches!(play_back(&files, &recording, |_, _| {}), Ok((_, _, Stop::OtherWay(_)))));
    recording[VERSION] = 8;
    assert!(matches!(play_back(&files, &recording, |_, _| {}), Ok((_, _, Stop::End))));
}
