//! A battle made from the files of the game, of the campaign or among several players: its map, the pigs of all sides, and all
//! that a step needs to know.

use std::sync::Arc;

use hogs_formats::ground::Ground;
use hogs_formats::model::read_skeleton;
use hogs_formats::movement::read_movements;
use hogs_formats::objects::read_objects;
use hogs_formats::program::{Program, ThingNames};
use hogs_formats::random_map::read_random_map;
use hogs_formats::texture::read_ground_textures;
use hogs_formats::Files;

use crate::body::{Body, Shape};
use crate::begin::{begin, Plan};
use crate::camera::{take_view, way};
use crate::chance::landing::Landing;
use crate::chance::{self, Recipe};
use crate::computer::Computer;
use crate::random::Random;
use crate::pause;
use crate::pig::pig_mut;
use crate::setup::{self, Member, Rules, Side, Squad};
use crate::stage::{Seat, State};
use crate::thing::{Kind, Thing};
use crate::war::draw_person;
use crate::water::Water;
use crate::turn_events::Supplies;
use crate::turns;
use crate::world::World;

/// The maps with the kind of land they lie in, by the number the game gives them: first those of the campaign, then those for
/// several players.
const MAPS: [(&str, i32); 53] = [
    ("road", 6), ("trench", 5), ("rumble", 6), ("devi", 1), ("twin", 7), ("zulus", 7), ("sniper", 8), ("guns", 1), ("oasis", 8),
    ("mashed", 6), ("camp", 0), ("liberate", 7), ("medix", 5), ("fjords", 0), ("eyrie", 8), ("bridge", 6), ("bay", 2), ("desval", 1),
    ("snake", 0), ("emplace", 5), ("keep", 0), ("supline", 6), ("tester", 1), ("foot", 0), ("final", 5), ("estu", 6),
    ("demo", 1), ("boom", 1), ("bhill", 7), ("lecprod", 0), ("dval", 6), ("ice", 0), ("bute", 10), ("maze", 6), ("sepia1", 6),
    ("dbowl", 1), ("mlake", 0), ("cmass", 10), ("artgun", 6), ("dval2", 5), ("hell3", 1), ("hell2", 1), ("lunar1", 10),
    ("creepy2", 2), ("play1", 9), ("play2", 9), ("iceflow", 0), ("ridge", 8), ("archi", 8), ("demo2", 0), ("island", 7),
    ("lake", 7), ("oneway", 1),
];

/// The training camp, and behind it the missions in the order they are played.
pub const CAMPAIGN: [i32; 26] = [10, 25, 0, 1, 3, 2, 5, 4, 6, 9, 7, 11, 8, 13, 14, 16, 12, 15, 17, 18, 19, 21, 20, 22, 23, 24];
pub const TRAINING_CAMP: i32 = CAMPAIGN[0];
/// How many seconds a turn has in each of them: the war gets faster.
const TURNS: [i32; 26] = [
    99, 99, 99, 60, 60, 60, 60, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 30, 30, 30, 30, 30, 30, 15, 30,
];

/// The nations as the menus and the files count them, and what the battle calls them.
const NATIONS: [i32; 7] = [0, 2, 1, 4, 5, 3, 6];
/// Number of the camera, which is a thing without a name.
const CAMERA: i32 = -1;
/// The pad of somebody who plays with the keyboard.
const KEYBOARD: i16 = -1;
/// Pigs of a squad.
const MEMBERS: usize = 8;

/// Maps for several players.
pub fn is_for_several(map: i32) -> bool {
    /// The game shows itself on these; they have no posts for four.
    const SHOWS: [i32; 3] = [26, 30, 49];
    (CAMPAIGN.len() as i32..MAPS.len() as i32).contains(&map) && !SHOWS.contains(&map)
}

/// The name of a map's files.
pub fn map_name(mission: i32) -> Option<&'static str> {
    MAPS.get(usize::try_from(mission).ok()?).map(|(name, _)| *name).or_else(|| chance::pattern_name(mission))
}

/// What the player and the campaign have settled before the battle.
#[derive(Debug, Clone)]
pub struct Choice {
    pub mission: i32,
    /// Beginners get simple weapons only.
    pub simple_weapons: bool,
    /// In the campaign the person's squad and the computer's, otherwise one for each player.
    pub squads: Vec<Squad>,
    /// Several play against each other. Nothing: a mission of the campaign.
    pub party: Option<Party>,
    /// The computer never misses by intention: so it is when the war is fought for the second time.
    pub enemy_is_perfect: bool,
    /// The map is made by lot, after this recipe.
    pub recipe: Option<Recipe>,
    /// Where the row of random numbers begins.
    pub seed: u32,
}

/// What was agreed on when several play. All persons sit at one PC and use the same controls, one after the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Party {
    /// Two to four players: who of them is a computer.
    pub by_computer: Vec<bool>,
    /// Pigs of each player.
    pub pigs: usize,
    /// How many seconds a turn has.
    pub turn: i32,
    /// The round after which those who come back have next to no health.
    pub last_round: Option<i32>,
    /// Whoever has so many points has won. Then the dead come back, and so do the crates.
    pub score_to_win: Option<i16>,
    /// Everybody chooses the pig for each turn.
    pub chooses_pig: bool,
    /// As [`crate::world::Battle::health_scale`] has it.
    pub health_scale: i32,
}

impl Party {
    pub const PLAYERS: std::ops::RangeInclusive<usize> = 2..=4;

    /// The rules as the game proposes them.
    pub fn new(by_computer: Vec<bool>) -> Party {
        // The more play, the fewer pigs each of them has.
        Party { pigs: 6usize.saturating_sub(by_computer.len()), by_computer, turn: 45, last_round: None, score_to_win: None, chooses_pig: false, health_scale: 2 }
    }
}

/// From which turn on crates come down, how likely, and how many at most.
const SUPPLIES: Supplies = Supplies { from: Some(30), chance: 4, most: 30, most_about: 10, dropped: 0 };

/// The computer plays on for somebody who has left. Their pigs stay where and how they are, and their turn goes on. A pause that only they could end is over.
pub fn take_over(world: &mut World, player: usize) {
    if world.stage.players.get(player).is_none_or(|seat| seat.by_computer) {
        return;
    }
    let is_theirs = world.stage.at_play == player || world.stage.paused_by == Some(player);
    if world.stage.state == State::Paused && is_theirs {
        pause::go_on(world);
    }
    for id in turns::squad(world, player) {
        pig_mut(world, id).by_computer = true;
    }
    let seat = &mut world.stage.players[player];
    (seat.by_computer, seat.computer) = (true, Some(Box::default()));
    world.stage.person = world.stage.players.iter().position(|seat| !seat.by_computer);
    if world.stage.at_play == player {
        world.battle.player.by_computer = true;
        // Nothing stays held down.
        world.stage.keys = Default::default();
    }
}

/// The battle, ready for its first step.
pub fn load(files: &dyn Files, choice: &Choice) -> Result<World, String> {
    let known = || usize::try_from(choice.mission).ok().and_then(|m| MAPS.get(m)).copied();
    let made_by_lot = |recipe: &Recipe| Some((chance::pattern_name(recipe.mission())?, recipe.landscape));
    let (map, landscape) = choice.recipe.as_ref().map_or_else(known, made_by_lot).ok_or("there is no such mission")?;
    fn in_file<T>(name: &str, result: hogs_formats::Result<T>) -> Result<T, String> {
        result.map_err(|e| format!("{name}: {e}"))
    }
    let file = |ending: &str| {
        let name = format!("maps/{map}.{ending}");
        files.read(&name).map(|bytes| (name, bytes))
    };
    let (name, bytes) = file("pog")?;
    let mut objects = in_file(&name, read_objects(&bytes))?;
    let mut random = Random(choice.seed);
    let ground = match (&choice.recipe, &choice.party) {
        (None, _) => {
            let (name, bytes) = file("pmg")?;
            in_file(&name, Ground::read(&bytes, 16))?
        }
        (Some(_), None) => return Err("a map made by lot is for several".into()),
        (Some(recipe), Some(party)) => {
            let (name, bytes) = file("gen")?;
            let pattern = in_file(&name, read_random_map(&bytes))?;
            let sides = party.by_computer.len();
            let made = chance::make(recipe, &pattern, &objects, sides, (sides * party.pigs) as i32);
            (objects, random) = (made.objects, made.random);
            made.ground
        }
    };
    let mut world = World::new(setup::ground(&ground));
    let (name, bytes) = file("ptg")?;
    world.water = Arc::new(Water::of(&in_file(&name, read_ground_textures(&bytes))?));

    const MOVEMENTS: &str = "chars/mcap.mad";
    const SKELETON: &str = "chars/pig.hir";
    const PROGRAM: &str = "warhogs_.exe";
    world.figures.movements = Arc::new(in_file(MOVEMENTS, read_movements(&files.read(MOVEMENTS)?))?);
    world.figures.skeleton = in_file(SKELETON, read_skeleton(&files.read(SKELETON)?))?;
    let program = files.read(PROGRAM)?;
    let names = in_file(PROGRAM, Program::read(&program).and_then(|p| ThingNames::read(&p)))?;

    world.random = random;
    // The camera is the first of all things.
    world.add(Thing::new(CAMERA, Kind::Passive, Body { settles: false, ..Body::stiff(0.0, Shape::Ball { radius: 0.0 }) }));
    take_view(&mut world, way::CIRCLES, false);
    (world.camera.place, world.camera.rise, world.camera.heading, world.camera.roll) = ([0; 3], 0, 0, 0);
    let seat = |squad: &Squad| Seat { nation: Some(squad.nation), next_cheer: 1, next_complaint: 5, ..Seat::default() };
    let training = choice.mission == TRAINING_CAMP;
    let computers = match &choice.party {
        Some(_) if choice.recipe.is_none() && !is_for_several(choice.mission) => return Err("this map is not for several".into()),
        Some(party) if !Party::PLAYERS.contains(&party.by_computer.len()) => return Err("two to four can play".into()),
        Some(party) => party.by_computer.clone(),
        None if training => vec![false],
        None => vec![false, true],
    };
    if choice.squads.len() < computers.len() {
        return Err("a player has no squad".into());
    }
    world.stage.players = computers.iter().zip(&choice.squads).map(|(&by_computer, squad)| {
        if by_computer {
            let computer = Computer { is_perfect: choice.enemy_is_perfect, ..Computer::default() };
            Seat { by_computer, computer: Some(Box::new(computer)), ..seat(squad) }
        } else {
            Seat { pad: KEYBOARD, ..seat(squad) }
        }
    }).collect();
    let sides = choice.party.as_ref().map_or(1, |party| party.by_computer.len());
    (world.battle.sides, world.battle.training, world.battle.simple_weapons) = (sides as i32, training, choice.simple_weapons);
    if let Some(party) = &choice.party {
        world.battle.health_scale = party.health_scale;
    }
    let rules = Rules {
        sides: world.stage.players.iter().map(|seat| Side { by_computer: seat.by_computer }).collect(),
        squads_in_play: sides,
        squad: choice.party.as_ref().map_or(MEMBERS, |party| party.pigs),
        demo: false,
        own_places: choice.recipe.as_ref().map(|recipe| Landing { seed: choice.seed, is_mirrored: recipe.is_mirrored, crates: recipe.crates }),
        plain_scenery: false,
        squads: choice.squads.clone(),
    };
    setup::place_things(&mut world, &objects, &rules, |name| names.number(name));
    begin(&mut world, &Plan { mission: choice.mission, landscape, training, simple_weapons: choice.simple_weapons, sides: sides as i32 });
    let turn = if let Some(party) = &choice.party {
        let battle = &mut world.battle;
        (battle.supplies, battle.trap_chance, battle.last_round) = (SUPPLIES, -1, party.last_round);
        (battle.crates_return, battle.score_to_win) = (party.score_to_win.is_some(), party.score_to_win);
        world.stage.chooses_pig = party.chooses_pig;
        if let Some(recipe) = &choice.recipe {
            battle.supplies.from = Some(recipe.supplies_from());
            battle.code = recipe.code;
            // Until the first turn goes by the light, snow alone counts.
            battle.is_cold = recipe.is_snow();
            // The players look at it first: they may want another one.
            world.stage.state = State::Opening;
        }
        party.turn * 100
    } else {
        let number = CAMPAIGN.iter().position(|&mission| mission == choice.mission).ok_or("the mission is not in the campaign")?;
        TURNS[number] * 100
    };
    (world.stage.turn_length, world.stage.next_turn_length, world.stage.usual_turn_length) = (turn, turn, turn);
    world.time.is_fresh = true;
    Ok(world)
}

impl Squad {
    /// A squad of a nation that begins its campaign: all without a rank, with names and voices drawn by lot, no voice twice.
    pub fn recruit(nation: usize, random: &mut Random) -> Squad {
        let mut speakers = [0u8; MEMBERS];
        let nation = nation.min(NATIONS.len() - 1);
        let members = (0..MEMBERS).map(|i| {
            // Who has none yet counts as the first speaker, so that nobody but the last can get that one.
            let is_taken = |speaker: u8| speakers.iter().enumerate().any(|(k, &other)| k != i && other == speaker);
            let person = draw_person(nation, is_taken, random);
            speakers[i] = person.speaker;
            Member { rank: 0, nation: NATIONS[nation], person }
        });
        Squad { nation: NATIONS[nation], members: members.collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_squad_has_no_voice_twice() {
        for nation in 0..7 {
            for seed in 0..50 {
                let squad = Squad::recruit(nation, &mut Random(seed));
                let mut speakers: Vec<u8> = squad.members.iter().map(|m| m.person.speaker).collect();
                speakers.sort_unstable();
                speakers.dedup();
                assert_eq!(speakers.len(), MEMBERS);
            }
        }
        assert_eq!(map_name(CAMPAIGN[1]), Some("estu"));
        assert_eq!(map_name(-1), None);
    }
}
