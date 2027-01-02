//! Battles from the files of an installed game, whose folder `HOGS_DATA` names. Without it these tests fail.

use std::path::PathBuf;

use hogs_formats::Files;
use hogs_host::play::{play_back, Nobody, Play};
use hogs_host::recording::{Beginning, Heard, Stop};
use hogs_render::hud::Flat;
use hogs_render::scene::{Scene, Snapshot};
use hogs_render::Screen;
use hogs_sound::{Output, Sound};
use hogs_sim::campaign::{is_for_several, map_name, Choice, Party, CAMPAIGN};
use hogs_sim::clouds::Use;
use hogs_sim::chance::{Feature, Features, Recipe, FIRST_MISSION};
use hogs_sim::game::Shell;
use hogs_sim::random::Random;
use hogs_sim::setup::Squad;
use hogs_sim::stage::keys;
use hogs_sim::thing::Kind;
use hogs_sim::world::World;

/// The game as it is installed, with whatever capital letters its names have.
struct Installed(PathBuf);

impl Installed {
    fn path(&self, name: &str) -> Result<PathBuf, String> {
        let mut path = self.0.clone();
        for part in name.split('/') {
            let entries = std::fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut names = entries.flatten().map(|entry| entry.path());
            path = names.find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(part))).ok_or_else(|| format!("{name} is missing"))?;
        }
        Ok(path)
    }
}

impl Files for Installed {
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let path = self.path(name)?;
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

fn game() -> Installed {
    Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into())
}

fn beginning(mission: i32, seed: u32) -> Beginning {
    let squads = [0, 1].map(|nation| Squad::recruit(nation, &mut Random(seed + 9))).to_vec();
    Beginning { choice: Choice { mission, simple_weapons: false, recipe: None, enemy_is_perfect: false, squads, party: None, seed }, computers_walk: true, repairs: Default::default(), has_speech: false, volumes: [0, 0], names: Vec::new() }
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
        // A map made by lot is accepted first.
        let pressed = match self.steps {
            ..3 => 0,
            3 => keys::ACTION,
            _ => self.held,
        };
        (pressed, 0)
    }
    fn alarm(&mut self, _: i32, _: i32) -> i32 {
        -1
    }
}

#[test]
fn a_battle_can_be_played_again() {
    let files = game();
    for mission in [CAMPAIGN[0], CAMPAIGN[1]] {
        let mut recording = Vec::new();
        let mut play = Play::begin(&files, &beginning(mission, 4), &mut recording).unwrap();
        let mut shell = ByLot { random: Random(mission as u32), steps: 0, held: 0 };
        for _ in 0..3000 {
            play.step(&Heard::default(), &mut shell).unwrap();
        }
        let played = play.end().unwrap();
        let (again, steps, stop) = play_back(&files, &recording, |_, _| {}).unwrap();
        assert_eq!((steps, stop), (3000, Stop::End));
        assert_eq!(again.random.0, played.random.0);
        assert!(recording.len() < 12_000, "{} bytes for two minutes", recording.len());
        // With one key more somewhere it is another battle, and that is noticed.
        let mut other = recording.clone();
        let half = other.len() / 2;
        other[half] ^= 1;
        assert_ne!(play_back(&files, &other, |_, _| {}).map(|(_, _, stop)| stop), Ok(Stop::End));
    }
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

#[test]
fn the_menu_of_a_pause_answers_between_two_steps() {
    use hogs_sim::pause::Line;
    use hogs_sim::stage::State;
    let files = game();
    let mut recording = Vec::new();
    let mut play = Play::begin(&files, &beginning(CAMPAIGN[1], 4), &mut recording).unwrap();
    let step = |play: &mut Play<&mut Vec<u8>>, keys: u32| play.step(&Heard::default(), &mut Held(keys)).unwrap();
    let answer = |play: &mut Play<&mut Vec<u8>>, keys: u32| play.answer(&Heard::default(), &mut Held(keys)).unwrap();
    // Until somebody is at play.
    for i in 0..400 {
        step(&mut play, if i % 40 == 0 { keys::ACTION } else { 0 });
    }
    // Outside of a pause nothing happens between the steps.
    let before = play.world.random.0;
    answer(&mut play, keys::START);
    assert_ne!(play.world.stage.state, State::Paused);
    step(&mut play, keys::START);
    step(&mut play, 0);
    assert_eq!((play.world.stage.state, play.world.stage.pause.line), (State::Paused, Line::GoOn));
    let (clock, camera) = (play.world.battle.clock, play.world.camera.place);
    for keys in [keys::BACK, 0, keys::BACK, 0] {
        answer(&mut play, keys);
    }
    assert_eq!((play.world.stage.pause.line, play.world.battle.clock, play.world.camera.place), (Line::Effects, clock, camera));
    step(&mut play, keys::BACK);
    step(&mut play, 0);
    assert_eq!(play.world.stage.pause.line, Line::Speech);
    answer(&mut play, keys::START);
    assert_ne!(play.world.stage.state, State::Paused);
    for _ in 0..100 {
        step(&mut play, keys::FORWARD);
    }
    assert_ne!(play.world.random.0, before);
    let played = play.end().unwrap();
    let (again, _, stop) = play_back(&files, &recording, |_, _| {}).unwrap();
    assert_eq!((again.random.0, stop), (played.random.0, Stop::End));
}

#[test]
fn every_mission_can_be_begun() {
    let files = game();
    for mission in CAMPAIGN {
        let mut play = Play::begin(&files, &beginning(mission, 1), std::io::sink()).unwrap();
        for _ in 0..50 {
            play.step(&Heard::default(), &mut Nobody).unwrap();
        }
        // Nobody but the player is in the training camp.
        let sides: Vec<bool> = play.world.stage.players.iter().map(|side| side.health > 0).collect();
        assert_eq!(sides, if mission == CAMPAIGN[0] { vec![true] } else { vec![true, true] }, "mission {mission}");
    }
}

/// A battle in which everybody is a computer.
fn party(mission: i32, players: usize, seed: u32) -> Beginning {
    let squads = (0..players).map(|nation| Squad::recruit(nation, &mut Random(seed + 9))).collect();
    // The maps behind all others are made by lot.
    let recipe = (mission >= FIRST_MISSION).then(|| {
        let mut wishes = Features::default();
        wishes.change(Feature::Theme, mission - FIRST_MISSION);
        for wish in [Feature::Land, Feature::Mines, Feature::Vehicles, Feature::Mirrored, Feature::Sky, Feature::Crates] {
            wishes.change(wish, seed as i32);
        }
        Recipe::by_features(&wishes, &mut Random(seed))
    });
    // Somebody has to accept a map made by lot.
    let by_computer = (0..players).map(|player| player > 0 || recipe.is_none()).collect();
    let choice = Choice { mission, simple_weapons: false, recipe, enemy_is_perfect: false, squads, party: Some(Party::new(by_computer)), seed };
    Beginning { choice, computers_walk: true, repairs: Default::default(), has_speech: false, volumes: [0, 0], names: Vec::new() }
}

#[test]
fn two_to_four_can_play_on_every_map_for_them() {
    let files = game();
    for mission in (0..60).filter(|&map| is_for_several(map)) {
        for players in Party::PLAYERS {
            let mut play = Play::begin(&files, &party(mission, players, 1), std::io::sink()).unwrap();
            for _ in 0..50 {
                play.step(&Heard::default(), &mut Nobody).unwrap();
            }
            let mut pigs = vec![0; players];
            for &pig in &play.world.pigs {
                if let hogs_sim::thing::Kind::Pig(pig) = &play.world.thing(pig).kind {
                    pigs[pig.owner.unwrap()] += 1;
                }
            }
            assert_eq!(pigs, vec![6 - players; players], "map {mission}");
        }
    }
}

#[test]
fn maps_made_by_lot_can_be_played() {
    let files = game();
    for (i, mission) in (0..12).map(|i| (i, FIRST_MISSION + i as i32 % 6)) {
        let players = 2 + i % 3;
        let mut recording = Vec::new();
        let mut play = Play::begin(&files, &party(mission, players, i as u32), &mut recording).unwrap();
        let mut shell = ByLot { random: Random(mission as u32), steps: 0, held: 0 };
        let mut steps = 0;
        while steps < 600 {
            steps += 1;
            if let hogs_sim::stage::Outcome::Ends(_) = play.step(&Heard::default(), &mut shell).unwrap() {
                break;
            }
        }
        assert_eq!(play.world.pigs.len(), players * (6 - players), "map {mission}");
        assert_ne!(play.world.stage.state, hogs_sim::stage::State::Opening, "map {mission}");
        assert!(play.world.battle.turn > 0 || steps > 100, "map {mission}: over after {steps} steps");
        let played = play.end().unwrap();
        let (again, repeated, stop) = play_back(&files, &recording, |_, _| {}).unwrap();
        assert_eq!((again.random.0, repeated, stop), (played.random.0, steps, Stop::End), "map {mission}");
    }
}

/// Steps of a battle of computers in which a new way was found, and how far their pigs have gone, in tiles.
fn walks(files: &Installed, computers_walk: bool, mission: i32, seed: u32, steps: u32) -> (u32, f32) {
    const FALLS: f32 = 200.0;
    let begun = Beginning { computers_walk, ..party(mission, 2, seed) };
    let mut recording = Vec::new();
    let mut play = Play::begin(files, &begun, &mut recording).unwrap();
    let (mut found, mut gone, mut before, mut had_way) = (0, 0.0, None::<(hogs_sim::world::ThingId, hogs_sim::math::Vector)>, false);
    let (mut slowest, mut taken) = (0, 0);
    for _ in 0..steps {
        let start = std::time::Instant::now();
        let outcome = play.step(&Heard::default(), &mut Nobody).unwrap();
        slowest = slowest.max(start.elapsed().as_micros());
        taken += 1;
        let world = &play.world;
        let mut ways = world.stage.players.iter().filter_map(|player| player.computer.as_ref()?.way);
        let has_way = ways.any(|way| way.is_found);
        found += u32::from(has_way && !had_way);
        had_way = has_way;
        let now = world.battle.player.pig.map(|pig| (pig, world.thing(pig).body.place));
        if let (Some((pig, was)), Some((same, is))) = (before, now) {
            let far = (is.x - was.x).hypot(is.z - was.z);
            if pig == same && far < FALLS && !world.thing(same).body.moving {
                gone += far / 512.0;
            }
        }
        before = now;
        if let hogs_sim::stage::Outcome::Ends(_) = outcome {
            break;
        }
    }
    println!("map {mission} seed {seed} walk {computers_walk}: {taken} steps, turn {}, {found} ways, {gone:.0} tiles, slowest step {slowest} us", play.world.battle.turn);
    let played = play.end().unwrap();
    let (again, repeated, stop) = play_back(files, &recording, |_, _| {}).unwrap();
    assert_eq!((again.random.0, repeated, stop), (played.random.0, taken, Stop::End));
    (found, gone)
}

/// The fault of the shipped game, and that it is gone with the switch. `WALKS=n`: so many battles on each map.
#[test]
fn computers_walk_only_with_the_switch() {
    let files = game();
    let many = std::env::var("WALKS").ok().and_then(|n| n.parse().ok());
    for mission in (0..60).filter(|&map| is_for_several(map) && map < FIRST_MISSION).take(if many.is_some() { 60 } else { 2 }) {
        for seed in 0..many.unwrap_or(1) {
            assert_eq!(walks(&files, false, mission, seed, 6000).0, 0, "map {mission}");
            assert!(walks(&files, true, mission, seed, 6000).0 > 0, "map {mission}");
        }
    }
}

/// What the battle seldom does by itself, all the time: hardly any place is left for effects, so that a new one takes the place of one that
/// is still in use, all over the map something bursts, and things are thrown to the edge of the map and behind it.
fn treat_roughly(world: &mut World, random: &mut Random) {
    let Some(places) = [50, 50, 3, 2, 1, 0].get(random.below(400) as usize) else {
        if random.below(4) == 0 {
            let whom = world.order[random.below(world.order.len() as i32) as usize];
            let place = world.thing(whom).place();
            world.burst(0x41 + random.below(0x1b), place, 300, 40, random.below(20) * 128);
        }
        if random.below(12) == 0 {
            let whom = world.order[random.below(world.order.len() as i32) as usize];
            let is_mover = matches!(world.thing(whom).kind, Kind::Pig(_) | Kind::Ammunition(_) | Kind::Vehicle(_) | Kind::Pickup(_));
            if is_mover && !matches!(&world.thing(whom).kind, Kind::Pig(pig) if pig.inside.is_some()) {
                const EDGES: [i32; 6] = [-0x7fff, -0x4000, -0x4000, 0x4000, 0x4000, 0x7fff];
                let mut along = || (EDGES[random.below(6) as usize] + random.below(600) - 300).clamp(-0x8000, 0x7fff) as f32;
                let (x, z) = (along(), along());
                let body = &mut world.thing_mut(whom).body;
                match random.below(3) {
                    0 => body.place.x = x,
                    1 => body.place.z = z,
                    _ => (body.place.x, body.place.z) = (x, z),
                }
            }
        }
        return;
    };
    world.clouds.open = world.clouds.open.min(*places);
    if *places == 50 {
        world.clouds.queue.iter_mut().filter(|(_, used)| *used == Use::Kept).for_each(|(_, used)| *used = Use::Used);
        world.clouds.open = 50;
    }
}

/// What the player sees and hears of a battle: the instruments and the sound, and with `SEEN=1` the picture itself, in a hidden window.
struct Senses<'f> {
    flat: Flat,
    sound: Sound<'f>,
    before: Snapshot,
    drawn: Option<(Screen, Scene)>,
    /// Sounds that go on until somebody ends them, by their number: for how many steps in a row nobody could hear them.
    endless: std::collections::BTreeMap<i32, u32>,
}

impl<'f> Senses<'f> {
    fn open(files: &'f Installed, world: &World, mission: i32) -> Senses<'f> {
        let sound = Sound::open(files, world.battle.landscape, Output::Memory).unwrap();
        let drawn = std::env::var_os("SEEN").map(|_| {
            let mut screen = Screen::hidden((320, 240)).unwrap();
            let (gpu, renderer) = screen.parts();
            let scene = Scene::load(gpu, renderer, files, map_name(mission).unwrap(), world, false, (None, None)).unwrap();
            (screen, scene)
        });
        Senses { flat: Flat::load(files).unwrap(), sound, before: Snapshot::of(world), drawn, endless: Default::default() }
    }

    /// What the battle is told before a step, as in the game.
    fn heard(&mut self, world: &World) -> Heard {
        self.sound.step(world);
        let sounds = self.sound.take_notes().into_iter().map(|note| (note.thing, note.sound)).collect();
        Heard { voice: self.sound.voice(), speaker: self.sound.speaking_pig(), sounds }
    }

    /// How many places for sounds that must be heard are taken by some that go on and on without being heard.
    fn blocked(&mut self) -> usize {
        const LONG: u32 = 250;
        let silent: Vec<i32> = self.sound.voices().into_iter().skip(4).flatten().filter(|heard| heard.loops && heard.volume == 0).map(|heard| heard.number).collect();
        self.endless.retain(|number, _| silent.contains(number));
        silent.into_iter().for_each(|number| *self.endless.entry(number).or_insert(0) += 1);
        self.endless.values().filter(|&&steps| steps > LONG).count()
    }

    fn step(&mut self, world: &World) {
        for wish in &world.wishes {
            self.sound.hear(wish, world);
            self.flat.hear(wish);
            if let Some((_, scene)) = &mut self.drawn {
                scene.hear(wish);
            }
        }
        let now = Snapshot::of(world);
        self.flat.step(world);
        assert!(self.flat.list(world, 0.5, (640, 480)).iter().flat_map(|quad| quad.corners).all(|corner| corner.at.iter().all(|v| v.is_finite())));
        self.sound.samples(100);
        if let Some((screen, scene)) = &mut self.drawn {
            scene.step(&now);
            let (gpu, renderer) = screen.parts();
            scene.draw(gpu, renderer, &self.before, &now, 0.5, (320, 240));
            screen.show(false).unwrap();
        }
        self.before = now;
    }
}

/// A battle by lot, until it ends or for so many steps.
fn play_by_lot(files: &Installed, mission: i32, seed: u32, steps: u32, is_rough: bool, out: Box<dyn std::io::Write>) -> (Play<Box<dyn std::io::Write>>, u32, bool) {
    let start = if is_for_several(mission) || mission >= FIRST_MISSION { party(mission, 2 + seed as usize % 3, seed) } else { beginning(mission, seed) };
    let mut play = Play::begin(files, &start, out).unwrap();
    let mut shell = ByLot { random: Random(seed * 100 + mission as u32), steps: 0, held: 0 };
    let mut dice = Random(seed + 77);
    let mut senses = Senses::open(files, &play.world, mission);
    let (mut done, mut blocked) = (0, 0);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        while done < steps {
            if is_rough {
                treat_roughly(&mut play.world, &mut dice);
            }
            let heard = senses.heard(&play.world);
            if let hogs_sim::stage::Outcome::Ends(_) = play.step(&heard, &mut shell).unwrap() {
                break;
            }
            senses.step(&play.world);
            blocked = blocked.max(senses.blocked());
            done += 1;
        }
    }));
    assert_eq!(blocked, 0, "mission {mission} seed {seed}: places taken by sounds nobody hears");
    (play, done, result.is_err())
}

/// In each of these somebody once asked for a thing that was gone: a cloud or burst that had lost its place, or the building somebody was climbing out of.
#[test]
fn rough_treatment_does_not_stop_a_battle() {
    let files = game();
    for (mission, seed) in [(3, 0), (7, 3), (14, 18), (15, 4), (12, 19), (15, 1021), (18, 2024), (18, 3004)] {
        let (_, steps, is_stopped) = play_by_lot(&files, mission, seed, 5000, true, Box::new(std::io::sink()));
        assert!(!is_stopped, "mission {mission}, seed {seed}: stopped after {steps} steps");
    }
}

/// Only by hand: how long the steps of recorded battles take, the thinking of the computer player with them. `PLAYS=file.hogsplay:another.hogsplay`.
#[test]
#[ignore]
fn how_long_a_step_takes() {
    let files = game();
    let mut all = Vec::new();
    for name in std::env::var("PLAYS").unwrap().split(':') {
        let recording = std::fs::read(name).unwrap();
        let (mut last, mut times, mut step) = (std::time::Instant::now(), Vec::new(), 0);
        let played = play_back(&files, &recording, |world, _| {
            times.push((last.elapsed(), step, world.battle.turn));
            step += 1;
            last = std::time::Instant::now();
        });
        let Ok((_, steps, stop)) = played else {
            println!("{name}: can not be played");
            continue;
        };
        // The first one has the loading in it.
        let Some((time, step, turn)) = times.iter().skip(1).max() else { continue };
        println!("{name}: {steps} steps, {stop:?}; the longest is step {step} in turn {turn}: {time:?}");
        all.extend(times.iter().skip(1).map(|(time, ..)| *time));
    }
    all.sort_unstable();
    println!("{} steps in all; half of them within {:?}, 999 of 1000 within {:?}, all within {:?}", all.len(), all[all.len() / 2], all[all.len() * 999 / 1000], all[all.len() - 1]);
}

/// Long, and only by hand: battles by lot, in which nothing may stop the program. `STEPS`, `SEEDS`, `FROM=100`, `MISSIONS=10,25`, `ROUGH=1`.
#[test]
#[ignore]
fn nothing_stops_a_battle() {
    let files = game();
    let number = |name: &str, usual: u32| std::env::var(name).map_or(usual, |v| v.parse().unwrap());
    let missions: Vec<i32> = std::env::var("MISSIONS").map_or(CAMPAIGN.to_vec(), |v| v.split(',').map(|m| m.parse().unwrap()).collect());
    let mut stopped = 0;
    for mission in missions {
        for seed in number("FROM", 0)..number("FROM", 0) + number("SEEDS", 2) {
            let start = std::time::Instant::now();
            // `KEEP=folder`: the battles are kept, for looking at them.
            let out: Box<dyn std::io::Write> = match std::env::var_os("KEEP") {
                Some(folder) => Box::new(std::fs::File::create(PathBuf::from(folder).join(format!("{mission}-{seed}.hogsplay"))).unwrap()),
                None => Box::new(std::io::sink()),
            };
            let (play, done, is_stopped) = play_by_lot(&files, mission, seed, number("STEPS", 20_000), number("ROUGH", 0) != 0, out);
            let stage = &play.world.stage;
            stopped += u32::from(is_stopped);
            println!("mission {mission} seed {seed}: {} steps, turn {}, {:?}, won {:?}, {:.0} steps/s{}", done, play.world.battle.turn, stage.state,
                &stage.winners[..stage.players.len()], f64::from(done) / start.elapsed().as_secs_f64(), if is_stopped { "  STOPPED" } else { "" });
        }
    }
    assert_eq!(stopped, 0);
}

#[test]
fn the_page_of_the_settings_has_room_for_every_word() {
    use hogs_host::choices::{title, topics, Language};
    use hogs_render::pages::menu::settings::SettingsPage;
    use hogs_settings::{Preset, Settings};
    let files = game();
    // With a mix of one's own the style has all its values.
    let mut settings = Settings::of(Preset::Modern).unwrap();
    hogs_host::choices::choose(&mut settings, 0, 0, 0);
    hogs_host::choices::choose(&mut settings, 0, 0, 1);
    let wide = |language| {
        let page = SettingsPage::load(&files, title(language), topics(&settings, language)).unwrap();
        page.too_wide().iter().map(|letters| format!("{language:?}: {}", String::from_utf8_lossy(letters))).collect::<Vec<_>>()
    };
    let all: Vec<String> = Language::ALL.into_iter().flat_map(wide).collect();
    assert!(all.is_empty(), "{all:?}");
}

/// All films of the installed language, picture by picture and with their sound, and all lines of speech.
#[test]
#[ignore = "takes half a minute"]
fn every_film_and_every_line_can_be_played() {
    use bink1::{sound::Sound, Decoder, Film, Tables};
    let files = game();
    let names: Vec<String> = ["infologo", "sheff"].into_iter().map(String::from).chain((1..=hogs_host::films::LAST).map(|number| format!("fmv {number:02}"))).collect();
    let films = names.iter().map(|name| (name, files.read(&format!("language/streams/{name}.bik")).unwrap()));
    // The English game has two films as part of the one before, and in their place files with a single letter.
    let (films, empty): (Vec<_>, Vec<_>) = films.partition(|(_, bytes)| bytes.len() > 1);
    println!("empty: {:?}", empty.iter().map(|(name, _)| name).collect::<Vec<_>>());
    assert!(empty.len() <= 2);
    // An installed game has it at the top.
    let tables = Tables::find(&files.read("binkw32.dll").unwrap()).unwrap();
    let play = |bytes: &[u8]| {
        let film = Film::read(bytes).unwrap();
        let (mut decoder, mut sound, mut heard) = (Decoder::new(film.size, tables.clone()), Sound::new(film.tracks[0]).unwrap(), 0);
        for number in 0..film.frames() {
            let frame = film.frame(number).unwrap();
            decoder.decode(frame.picture).unwrap();
            if let Some((bytes, packet)) = frame.sound[0] {
                heard += sound.decode(packet, bytes).unwrap().len();
            }
        }
        (film.frames(), heard)
    };
    let played: Vec<(usize, usize)> = std::thread::scope(|scope| {
        let threads: Vec<_> = films.iter().map(|(_, bytes)| scope.spawn(|| play(bytes))).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    for ((name, _), (pictures, samples)) in films.iter().zip(&played) {
        println!("{name}: {pictures} pictures, {samples} samples");
        assert!(*pictures > 0 && *samples > 0);
    }
    let mut lines = 0;
    for voice in std::fs::read_dir(files.path("speech/sku1").unwrap()).unwrap() {
        for line in std::fs::read_dir(voice.unwrap().path()).unwrap() {
            let path = line.unwrap().path();
            let bytes = std::fs::read(&path).unwrap();
            assert!(hogs_sound::length_of(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display())) > 0, "{}", path.display());
            lines += 1;
        }
    }
    println!("{lines} lines of speech");
    assert_eq!(lines, 1823);
}
