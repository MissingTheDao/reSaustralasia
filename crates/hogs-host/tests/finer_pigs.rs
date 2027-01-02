//! The finer pigs, made from the files of the game.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use hogs_formats::Files;
use hogs_host::background::Brush;
use hogs_render::scene::fine::Fineness;
use hogs_render::scene::ground::{finer as finer_ground, ongoing, read_pictures};
use hogs_render::scene::finer_pigs::{bodies, caps, clothes, fetch, key, looks, Dressed, PigDetail};
use hogs_render::scene::pigs::NATIONS;
use hogs_render::scene::textures::{read_textures, Points, Wash};
use hogs_render::scene::nations_of;
use hogs_sim::campaign::{load, map_name, Choice, CAMPAIGN};
use hogs_sim::chance::mission_of_colours;
use hogs_sim::random::Random;
use hogs_sim::setup::Squad;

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

fn files() -> Installed {
    Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA").into())
}

/// Every point of a finer body lies in a picture that is there, its bones are bones, and it is as large as the body it was made from.
#[test]
fn bodies_are_whole() {
    let files = files();
    let sizes: Vec<[usize; 2]> = read_textures(&files, "chars/british.mtd").unwrap().iter().map(|picture| [picture.width, picture.height]).collect();
    for (detail, most) in [(PigDetail::Light, 6_000), (PigDetail::Full, 31_000)] {
        let began = Instant::now();
        let made = bodies(&files, detail).unwrap();
        println!("{detail:?}: bodies in {:.2} s", began.elapsed().as_secs_f64());
        assert_eq!((made.pigs.len(), made.hats.len()), (27, 7));
        for (number, body) in made.pigs.iter().enumerate() {
            let Some(body) = body else {
                assert_eq!(number % 3, 2, "only what is far away stays as it is");
                continue;
            };
            let triangles = body.corners.len() / 3;
            assert!(body.corners.len() % 3 == 0 && body.parts.iter().sum::<usize>() == body.corners.len());
            assert!((3_000..most).contains(&triangles), "{number}: {triangles} triangles");
            assert!(body.parts[1] > 0 && body.parts[2] > 0, "{number} has no face");
            for corner in &body.corners {
                assert!(corner.place.iter().chain(&corner.way).all(|v| v.is_finite()) && corner.place.iter().all(|v| v.abs() < 1_000.0));
                assert_eq!(corner.parts.iter().map(|&part| u32::from(part)).sum::<u32>(), 255);
                assert!(corner.bones.iter().all(|&bone| bone < 15));
                // Eyes and mouth have pictures of their own.
                if let Some([w, h]) = sizes[..118].get(corner.picture as usize) {
                    // Or on its rim, which repeats the edge.
                    let is_in = |at: f32, side: usize| at > -1.0 && at < side as f32;
                    assert!(is_in(corner.point[0], *w) && is_in(corner.point[1], *h), "{number}: {corner:?} in {w} x {h}");
                }
            }
        }
        if let (PigDetail::Full, Some(folder)) = (detail, std::env::var_os("PIGS_REFERENCE")) {
            for (number, body) in made.pigs.iter().enumerate().filter_map(|(number, body)| Some((number, body.as_ref()?))) {
                let file = std::fs::read(PathBuf::from(&folder).join(format!("pig-{number}.bin"))).unwrap();
                let places: Vec<[f32; 3]> = file[12 + 12 * 15..].as_chunks::<44>().0.iter().map(|corner| [0, 4, 8].map(|at| f32::from_le_bytes(corner[at..at + 4].try_into().unwrap()))).collect();
                let farthest = places.iter().zip(&body.corners).flat_map(|(a, b)| (0..3).map(|i| (a[i] - b.place[i]).abs())).fold(0.0, f32::max);
                println!("body {number}: {} corners, {} in the reference, at most {farthest} apart", body.corners.len(), places.len());
                assert!(places.len() == body.corners.len() && farthest < 0.01);
            }
        }
    }
}

/// Each picture keeps its size and what is not there, and its colour as a whole.
#[test]
fn clothes_keep_their_colours() {
    let files = files();
    for detail in [PigDetail::Light, PigDetail::Full] {
        let side = detail.side();
        let mut worst = (0.0, String::new());
        let mut sum = 0x811c_9dc5_u32;
        let all = (0..NATIONS.len()).map(|nation| (format!("chars/{}.mtd", NATIONS[nation]), clothes(&files, nation, detail)));
        let began = Instant::now();
        for (name, drawn) in all.chain([("chars/faces.mtd".into(), looks(&files, detail)), ("chars/fhats.mtd".into(), caps(&files, detail))]) {
            let plain: Vec<Points> = read_textures(&files, &name).unwrap().iter().map(Points::of_thing).collect();
            let drawn = drawn.unwrap().dyed(&plain);
            assert_eq!(drawn.len(), plain.len());
            sum = drawn.iter().flatten().flatten().fold(sum, |sum, &byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193));
            for (number, (fine, own)) in drawn.iter().zip(&plain).enumerate() {
                assert_eq!(fine.len(), own.points.len() * side * side, "{name} {number}");
                let mean = |points: &[[u8; 4]]| {
                    let solid: f32 = points.iter().map(|point| f32::from(point[3])).sum::<f32>() / 255.0;
                    ([0, 1, 2].map(|i| points.iter().map(|point| f32::from(point[i])).sum::<f32>() / solid.max(1.0)), solid / points.len() as f32)
                };
                let ((a, a_solid), (b, b_solid)) = (mean(fine), mean(&own.points));
                assert!((a_solid - b_solid).abs() < 0.2, "{name} {number}: {a_solid} of it is there in place of {b_solid}");
                let off = (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max);
                if off > worst.0 {
                    worst = (off, format!("{name} {number}"));
                }
            }
        }
        println!("{detail:?}: all nations, faces and hats in {:.2} s; colour at most {:.1} off, {}; sum {sum:08x}", began.elapsed().as_secs_f64(), worst.0, worst.1);
    }
}

/// What was begun before a battle is there when it begins, as far as it is done, and another level puts an end to it.
#[test]
fn a_battle_is_painted_ahead() {
    const LONG: Duration = Duration::from_secs(60);
    let files = files();
    let choice = |mission| Choice { mission, simple_weapons: false, recipe: None, enemy_is_perfect: false, squads: (0..2).map(|nation| Squad::recruit(nation, &mut Random(3))).collect(), party: None, seed: 3 };
    let brush = Brush::new(Installed(files.0.clone()));
    let ground = |mission| {
        let world = load(&files, &choice(mission)).unwrap();
        let textures = read_pictures(&files, map_name(mission).unwrap()).unwrap();
        let wash = Wash::of_mission(mission_of_colours(world.battle.mission, world.battle.landscape)).under_lamps();
        let mut dyed = textures.clone();
        dyed.iter_mut().for_each(|texture| wash.on_ground(texture));
        (textures, dyed, world.ground, map_name(mission).unwrap())
    };
    // The first one is given up for the second.
    let finer = (true, Some(Fineness::Painted), Some(PigDetail::Full));
    brush.paint(&choice(CAMPAIGN[1]), finer);
    brush.paint(&choice(CAMPAIGN[2]), finer);
    let nations = nations_of(&load(&files, &choice(CAMPAIGN[2])).unwrap());
    println!("nations {nations:?}");
    let wash = Wash::default().under_lamps();
    let wanted = key(&files, &nations, PigDetail::Full, &wash).unwrap();
    let began = Instant::now();
    let mut dressed = None;
    while dressed.as_ref().is_none_or(|dressed: &Dressed| dressed.detail != PigDetail::Full) {
        assert!(began.elapsed() < LONG, "pigs take for ever");
        let now = dressed.as_ref().map(|dressed| dressed.detail);
        dressed = fetch(wanted, now).or(dressed);
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("full pigs after {:.1?}", began.elapsed());
    assert!(fetch(wanted, None).is_none(), "lesser ones are left over");
    let (textures, dyed, tiles, map) = ground(CAMPAIGN[2]);
    let fetching = Instant::now();
    let painted = ongoing(&textures, &dyed, &tiles, map, Fineness::Painted);
    println!("the ground was fetched in {:.1?}", fetching.elapsed());
    while !painted.is_painted() {
        assert!(began.elapsed() < LONG, "the ground takes for ever");
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("and painted after {:.1?}", began.elapsed());
    let (sheet, is_painted) = painted.sheet();
    assert!(is_painted.iter().all(|&is_painted| is_painted));
    assert!(sheet.levels == finer_ground(&textures, &dyed, &tiles, map, Fineness::Painted).levels, "it is another picture");
}

/// A battle that begins at once has a ground of the same colours, and every piece of it is painted in the end.
#[test]
fn the_ground_is_there_at_once() {
    let files = files();
    let world = load(&files, &Choice { mission: CAMPAIGN[4], simple_weapons: false, recipe: None, enemy_is_perfect: false, squads: (0..2).map(|nation| Squad::recruit(nation, &mut Random(3))).collect(), party: None, seed: 3 }).unwrap();
    let map = map_name(CAMPAIGN[4]).unwrap();
    let textures = read_pictures(&files, map).unwrap();
    let began = Instant::now();
    let ground = ongoing(&textures, &textures, &world.ground, map, Fineness::Painted);
    // Some may be painted already. Those are on this sheet and do not come again.
    let (quick, mut taken) = ground.sheet();
    println!("the first ground is there after {:.1?}", began.elapsed());
    let whole = finer_ground(&textures, &textures, &world.ground, map, Fineness::Painted);
    assert!(quick.size == whole.size && quick.spots == whole.spots);
    // The nearest comes first.
    let count = whole.spots.len();
    ground.look_from(&(0..count).map(|at| (count - at) as f32).collect::<Vec<_>>());
    let mut largest = 0.0_f32;
    while taken.contains(&false) {
        for (at, taken) in taken.iter_mut().enumerate() {
            let Some(levels) = ground.take(at) else { continue };
            assert!(!std::mem::replace(taken, true), "twice");
            let ([left, top], side) = ground.place(at);
            let row = |sheet: &[u8], y: usize| sheet[((top + y) * whole.size[0] + left) * 4..][..side * 4].to_vec();
            assert!((0..side).all(|y| row(&whole.levels[0], y) == levels[0][y * side * 4..][..side * 4]), "piece {at}");
            // As a whole both have the same colour.
            let quick = &ground.quick(at)[0];
            let there: Vec<usize> = (0..side * side).map(|point| point * 4).filter(|&at| levels[0][at + 3] > 0 && quick[at + 3] > 0).collect();
            let mean = |points: &[u8], part: usize| there.iter().map(|&at| f32::from(points[at + part])).sum::<f32>() / there.len().max(1) as f32;
            let off = (0..3).map(|part| (mean(&levels[0], part) - mean(quick, part)).abs()).fold(0.0, f32::max);
            largest = largest.max(off);
            assert!(off < 12.0, "piece {at} changes its colour by {off}");
        }
        assert!(began.elapsed() < Duration::from_secs(60), "for ever");
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("all of it after {:.1?}; no piece changes its colour by more than {largest:.1}", began.elapsed());
}
