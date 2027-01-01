//! What stops the shipped game, in both positions of its switches, with the files of an installed game whose folder `HOGS_DATA` names.

use std::path::PathBuf;

use hogs_formats::Files;
use hogs_host::play::Play;
use hogs_host::recording::{Beginning, Heard};
use hogs_sim::camera::{self, way};
use hogs_sim::campaign::{Choice, CAMPAIGN};
use hogs_sim::faults::{Fault, Repairs};
use hogs_sim::firing::fire;
use hogs_sim::game::Shell;
use hogs_sim::random::Random;
use hogs_sim::setup::Squad;
use hogs_sim::pause::Line;
use hogs_sim::pig::{take_weapon, Pig};
use hogs_sim::stage::{keys, Outcome, State};
use hogs_sim::thing::Kind;
use hogs_sim::turns::next_turn;
use hogs_sim::use_weapon::begin_use;
use hogs_sim::weapons::LEAVE_VEHICLE;
use hogs_sim::world::ThingId;

/// An installed game, in which capital and small letters are mixed.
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

fn game() -> Installed {
    Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into())
}

fn beginning(mission: i32, seed: u32, repairs: Repairs) -> Beginning {
    let squads = [0, 1].map(|nation| Squad::recruit(nation, &mut Random(seed + 9))).to_vec();
    let choice = Choice { mission, simple_weapons: false, recipe: None, enemy_is_perfect: false, squads, party: None, seed };
    Beginning { choice, computers_walk: true, repairs, has_speech: false, volumes: [0, 0], names: Vec::new() }
}

/// Presses keys by lot, each for a while.
struct ByLot {
    random: Random,
    steps: u32,
    held: u32,
}

impl Shell for ByLot {
    fn keys(&mut self, _: usize, _: bool) -> (u32, u32) {
        const KEYS: [u32; 12] = [0, keys::FORWARD, keys::FORWARD, keys::FORWARD | keys::LEFT, keys::RIGHT, keys::BACK, keys::ACTION, keys::ACTION, keys::JUMP, keys::MENU, keys::AIM_UP, keys::PUT_AWAY];
        if self.steps.is_multiple_of(12) {
            self.held = KEYS[self.random.below(KEYS.len() as i32) as usize];
        }
        self.steps += 1;
        (self.held, 0)
    }
    fn alarm(&mut self, _: i32, _: i32) -> i32 {
        -1
    }
}

/// By hand: battles by lot in which the shipped game would stop. `SEEDS`, `STEPS`.
#[test]
#[ignore]
fn where_the_shipped_game_stops() {
    let files = game();
    let number = |name: &str, usual: u32| std::env::var(name).map_or(usual, |v| v.parse().unwrap());

    let missions: Vec<i32> = std::env::var("MISSIONS").map_or(CAMPAIGN.to_vec(), |v| v.split(',').map(|m| m.parse().unwrap()).collect());
    for mission in missions {
        for seed in 0..number("SEEDS", 4) {
            let mut play = Play::begin(&files, &beginning(mission, seed, SHIPPED), std::io::sink()).unwrap();
            let mut shell = ByLot { random: Random(seed), steps: 0, held: 0 };
            for step in 0..number("STEPS", 20_000) {
                let outcome = play.step(&Heard::default(), &mut shell).unwrap();
                let faults = play.world.faults;
                if faults.stands_still || matches!(outcome, Outcome::Ends(_)) {
                    if faults.stands_still || faults.stopped_by.is_some() {
                        println!("mission {mission} seed {seed} step {step}: {faults:?}");
                    }
                    break;
                }
            }
        }
    }
}

const SHIPPED: Repairs = Repairs { camp_ends: false, nothing_stops: false };

/// Goes on until somebody is at play.
fn until_normal(play: &mut Play<std::io::Sink>) {
    for i in 0..2000 {
        if play.world.stage.state == State::Normal {
            return;
        }
        play.step(&Heard::default(), &mut Held(if i % 40 == 0 { keys::ACTION } else { 0 })).unwrap();
    }
    panic!("nobody ever is at play");
}

/// Holds these keys.
struct Held(u32);

impl Shell for Held {
    fn keys(&mut self, _: usize, _: bool) -> (u32, u32) {
        (self.0, 0)
    }
    fn alarm(&mut self, _: i32, _: i32) -> i32 {
        -1
    }
}

/// The camp, whose only pig has just died, for so many steps or until its end.
fn camp_without_its_pig(files: &Installed, repairs: Repairs) -> (Play<std::io::Sink>, Option<State>) {
    let mut play = Play::begin(files, &beginning(CAMPAIGN[0], 4, repairs), std::io::sink()).unwrap();
    until_normal(&mut play);
    let pig = play.world.stage.players[0].pig.unwrap();
    let Kind::Pig(it) = &mut play.world.thing_mut(pig).kind else { panic!() };
    it.state = Pig::GONE;
    next_turn(&mut play.world);
    for _ in 0..3000 {
        if let Outcome::Ends(state) = play.step(&Heard::default(), &mut Held(0)).unwrap() {
            return (play, Some(state));
        }
    }
    (play, None)
}

#[test]
fn the_camp_without_its_pig_is_lost() {
    let (play, end) = camp_without_its_pig(&game(), Repairs::default());
    assert_eq!((end, play.world.stage.winners[0], play.world.faults.stands_still), (Some(State::Decided), false, false));
}

#[test]
fn as_shipped_the_camp_stands_still_and_the_pause_leads_out() {
    let (mut play, end) = camp_without_its_pig(&game(), Repairs { camp_ends: false, ..Repairs::default() });
    assert_eq!((end, play.world.faults.stands_still), (None, true));
    let step = |play: &mut Play<std::io::Sink>, held: u32| {
        play.step(&Heard::default(), &mut Held(held)).unwrap();
        play.step(&Heard::default(), &mut Held(0)).unwrap()
    };
    let still = |play: &Play<std::io::Sink>| (play.world.battle.clock, play.world.random.0, play.world.camera.place, play.world.battle.turn);
    let before = still(&play);
    // The pause comes and goes as often as one likes, and nothing moves.
    for _ in 0..3 {
        step(&mut play, keys::START);
        assert_eq!(play.world.stage.state, State::Paused);
        step(&mut play, keys::START);
        assert_ne!(play.world.stage.state, State::Paused);
    }
    for held in [keys::FORWARD, keys::ACTION, keys::MENU, keys::JUMP] {
        step(&mut play, held);
    }
    assert_eq!(still(&play), before);
    step(&mut play, keys::START);
    while play.world.stage.pause.line != Line::Leave {
        step(&mut play, keys::BACK);
    }
    step(&mut play, keys::ACTION);
    while !play.world.stage.pause.is_sure {
        step(&mut play, keys::LEFT);
    }
    assert_eq!(step(&mut play, keys::ACTION), Outcome::Ends(State::Left));
}

/// A battle in which the pig at play sits in a vehicle without a gun.
fn in_a_carrier(files: &Installed, repairs: Repairs) -> (Play<std::io::Sink>, ThingId) {
    for mission in CAMPAIGN {
        let mut play = Play::begin(files, &beginning(mission, 4, repairs), std::io::sink()).unwrap();
        let world = &play.world;
        let carrier = world.order.iter().copied().find(|&id| matches!(&world.thing(id).kind, Kind::Vehicle(vehicle) if vehicle.turret.is_none()));
        let Some(carrier) = carrier else { continue };
        until_normal(&mut play);
        let pig = play.world.stage.players[play.world.stage.at_play].pig.unwrap();
        let Kind::Pig(it) = &mut play.world.thing_mut(pig).kind else { panic!() };
        (it.state, it.inside) = (Pig::ABOARD[0], Some(carrier));
        return (play, pig);
    }
    panic!("no map has one")
}

/// The next step ends the battle with this fault, or with the repair goes on.
fn expect(fault: Fault, cause: impl Fn(&Installed, Repairs) -> Play<std::io::Sink>) {
    let files = game();
    for repairs in [Repairs::default(), Repairs { nothing_stops: false, ..Repairs::default() }] {
        let mut play = cause(&files, repairs);
        let outcome = play.step(&Heard::default(), &mut Held(0)).unwrap();
        let expected = (!repairs.nothing_stops).then_some(fault);
        assert_eq!(play.world.faults.stopped_by, expected);
        assert_eq!(outcome == Outcome::Ends(State::Left), expected.is_some(), "{fault:?}: {outcome:?}");
    }
}

#[test]
fn a_gun_that_is_not_there() {
    const GUN_OF_VEHICLES: i32 = 0x2f;
    expect(Fault::NoGunToFire, |files, repairs| {
        let (mut play, pig) = in_a_carrier(files, repairs);
        fire(&mut play.world, pig, GUN_OF_VEHICLES);
        play
    });
    expect(Fault::NoGunToSee, |files, repairs| {
        let (mut play, _) = in_a_carrier(files, repairs);
        (play.world.camera.mode, play.world.camera.at_once) = (way::GUN_SIGHT, true);
        camera::step(&mut play.world);
        play
    });
    // A view that glides there does not ask the gun.
    let (mut play, _) = in_a_carrier(&game(), Repairs { nothing_stops: false, ..Repairs::default() });
    (play.world.camera.mode, play.world.camera.at_once) = (way::GUN_SIGHT, false);
    camera::step(&mut play.world);
    assert_eq!(play.world.faults.stopped_by, None);
}

#[test]
fn a_vehicle_that_is_not_there() {
    expect(Fault::NothingToEnter, |files, repairs| {
        let mut play = Play::begin(files, &beginning(CAMPAIGN[1], 4, repairs), std::io::sink()).unwrap();
        until_normal(&mut play);
        let pig = play.world.stage.players[play.world.stage.at_play].pig.unwrap();
        take_weapon(&mut play.world, pig, LEAVE_VEHICLE);
        begin_use(&mut play.world, pig, 0);
        play
    });
}

/// A burst in a dense wood. The sixth mission has such places: a battle beside the shipped game ended there.
#[test]
fn a_burst_among_too_many_trees() {
    const WIDE: i32 = 0x43;
    const TREE: i32 = 0x2a;
    let among = |files: &Installed, repairs, trees| {
        let mut play = Play::begin(files, &beginning(CAMPAIGN[6], 4, repairs), std::io::sink()).unwrap();
        until_normal(&mut play);
        let place = play.world.thing(play.world.stage.players[1].pig.unwrap_or(play.world.pigs[0])).place();
        for _ in 0..trees { hogs_sim::scenery::create(&mut play.world, TREE, place, 0); }
        play.world.burst(WIDE, place, 1000, 40, 0);
        play
    };
    expect(Fault::TooMuchAround, |files, repairs| among(files, repairs, 60));
    let mut play = among(&game(), Repairs { nothing_stops: false, ..Repairs::default() }, 20);
    play.step(&Heard::default(), &mut Held(0)).unwrap();
    assert_eq!(play.world.faults.stopped_by, None);
}

/// By hand: the camp protects its pig from everything but a wall it is stuck on and water without a way out. On which tiles is it lost? On none.
#[test]
#[ignore]
fn where_the_camp_loses_its_pig() {
    let files = game();
    let mut start = Play::begin(&files, &beginning(CAMPAIGN[0], 4, Repairs::default()), std::io::sink()).unwrap();
    until_normal(&mut start);
    let pig = start.world.stage.players[0].pig.unwrap();
    let (mut lost, mut tried) = (Vec::new(), 0);
    for column in 8..56i16 {
        for row in 8..56i16 {
            let mut world = start.world.clone();
            let [x, z] = [column, row].map(|i| i * 512 - 0x4000 + 256);
            let height = world.ground.height(x, z);
            let body = &mut world.thing_mut(pig).body;
            (body.place.x, body.place.y, body.place.z) = (x.into(), height as f32 + 100.0, z.into());
            tried += 1;
            for step in 0..900 {
                hogs_host::play::step(&mut world, &mut Held(0));
                if matches!(&world.thing(pig).kind, Kind::Pig(it) if it.state == Pig::GONE) {
                    let tile = world.ground.tile(x, z);
                    lost.push((column, row, step, tile.kind, tile.wall.is_some(), tile.water));
                    break;
                }
            }
        }
    }
    println!("{} of {tried} tiles: {lost:?}", lost.len());
}

#[test]
fn what_is_said_about_a_crash_fits_on_the_screen() {
    use hogs_host::app::{crash_notice, crash_words};
    use hogs_host::choices::Language;
    use hogs_render::hud::art::{Art, Face};
    use hogs_render::hud::text::width;
    let art = Art::load(&game()).unwrap();
    for fault in [Fault::NothingToEnter, Fault::NoGunToFire, Fault::NoGunToSee, Fault::EffectLost, Fault::TooMuchAround] {
        for language in Language::ALL {
            for (i, line) in crash_notice(language, crash_words(fault), hogs_settings::Setting::NothingStops).iter().enumerate() {
                let wide = width(&art, if i == 0 { Face::Big } else { Face::Small }, line);
                assert!(wide < 600.0, "{wide}: {}", String::from_utf8_lossy(line));
            }
        }
    }
}
