//! What is read ahead for a battle, with the files of an installed game whose folder `HOGS_DATA` names.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use hogs_formats::Files;
use hogs_host::background::Ahead;
use hogs_host::play::Play;
use hogs_host::recording::{Beginning, Heard};
use hogs_sim::campaign::{Choice, CAMPAIGN};
use hogs_sim::game::Shell;
use hogs_sim::random::Random;
use hogs_sim::setup::Squad;
use hogs_sim::stage::{keys, Outcome};
use hogs_sound::{files_of_battle, Output, Sound};

/// An installed game, in which capital and small letters are mixed. It writes down what it is asked for.
struct Installed {
    folder: PathBuf,
    asked: Mutex<Vec<String>>,
}

impl Installed {
    fn path(&self, name: &str) -> Option<PathBuf> {
        name.split('/').try_fold(self.folder.clone(), |path, part| {
            let mut entries = std::fs::read_dir(path).ok()?.flatten().map(|entry| entry.path());
            entries.find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(part)))
        })
    }
}

impl Files for Installed {
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        self.asked.lock().unwrap().push(name.to_string());
        std::fs::read(self.path(name).ok_or_else(|| format!("{name} is missing"))?).map_err(|e| e.to_string())
    }
}

fn game() -> Installed {
    Installed { folder: std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into(), asked: Mutex::default() }
}

fn beginning(mission: i32, seed: u32) -> Beginning {
    let squads = [0, 1].map(|nation| Squad::recruit(nation, &mut Random(seed + 9))).to_vec();
    let choice = Choice { mission, simple_weapons: false, recipe: None, enemy_is_perfect: false, squads, party: None, seed };
    Beginning { choice, computers_walk: true, repairs: Default::default(), has_speech: true, volumes: [100, 100], names: Vec::new() }
}

/// Presses keys by lot, each for a while.
struct ByLot {
    random: Random,
    steps: u32,
    held: u32,
}

impl Shell for ByLot {
    fn keys(&mut self, _: usize, _: bool) -> (u32, u32) {
        const KEYS: [u32; 10] = [0, keys::FORWARD, keys::FORWARD | keys::LEFT, keys::RIGHT, keys::ACTION, keys::ACTION, keys::JUMP, keys::MENU, keys::AIM_UP, keys::PUT_AWAY];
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

/// Nothing is asked of the disk in the middle of a battle that was not on the list at its beginning.
#[test]
fn everything_a_battle_asks_for_was_read_ahead() {
    let files = game();
    let (mut speech, mut music) = (0, 0);
    for (mission, seed) in [(CAMPAIGN[0], 1), (CAMPAIGN[1], 2), (CAMPAIGN[4], 3), (CAMPAIGN[12], 4)] {
        let mut play = Play::begin(&files, &beginning(mission, seed), std::io::sink()).unwrap();
        let mut sound = Sound::open(&files, play.world.battle.landscape, Output::Memory).unwrap();
        let ahead = files_of_battle(&play.world);
        let is_there = ahead.iter().filter(|file| files.path(file).is_some()).count();
        assert!(is_there * 10 >= ahead.len() * 9, "mission {mission}: only {is_there} of {} are there", ahead.len());
        files.asked.lock().unwrap().clear();
        let mut shell = ByLot { random: Random(seed), steps: 0, held: 0 };
        for _ in 0..6000 {
            sound.step(&play.world);
            let sounds = sound.take_notes().into_iter().map(|note| (note.thing, note.sound)).collect();
            let heard = Heard { voice: sound.voice(), speaker: sound.speaking_pig(), sounds };
            let outcome = play.step(&heard, &mut shell).unwrap();
            for wish in &play.world.wishes {
                sound.hear(wish, &play.world);
            }
            sound.play_on();
            sound.samples(1764);
            if matches!(outcome, Outcome::Ends(_)) {
                break;
            }
        }
        for file in files.asked.lock().unwrap().iter() {
            assert!(ahead.contains(file), "mission {mission}: {file} was not read ahead");
            if file.starts_with("music") { music += 1 } else { speech += 1 }
        }
    }
    println!("{speech} lines and {music} tracks");
    assert!(speech > 20 && music > 3, "{speech} lines and {music} tracks prove nothing");
}

/// By hand, with files that the system does not have in its memory: how long the longest line takes, at once, and with `AHEAD=1` when it was read ahead. It runs behind everything
/// else, so a line can also wait for the processor.
#[test]
#[ignore]
fn how_long_a_line_takes() {
    let files = game();
    let play = Play::begin(&files, &beginning(CAMPAIGN[1], 2), std::io::sink()).unwrap();
    let list: Vec<PathBuf> = files_of_battle(&play.world).iter().filter_map(|file| files.path(file)).collect();
    let ahead = std::env::var("AHEAD").is_ok().then(|| Ahead::read(list.clone()));
    std::thread::sleep(Duration::from_secs(if ahead.is_some() { 15 } else { 0 }));
    let mut took: Vec<Duration> = list.iter().map(|file| {
        let start = Instant::now();
        std::fs::read(file).unwrap();
        start.elapsed()
    }).collect();
    took.sort();
    println!("{} files: half within {:?}, the five longest {:?}", took.len(), took[took.len() / 2], &took[took.len() - 5..]);
}
