//! The finer pictures of the ground on the maps of the game.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hogs_formats::Files;
use hogs_host::play::{step, Nobody};
use hogs_render::scene::fine::{Fine, Fineness, Way, SIDE};
use hogs_render::scene::finer_pigs::PigDetail;
use hogs_render::scene::ground::{finer, read_pictures, ways};
use hogs_render::scene::textures::{Holes, Wash};
use hogs_render::scene::{prepare, Scene, Snapshot};
use hogs_render::Screen;
use hogs_sim::campaign::{is_for_several, load, map_name, Choice, Party, CAMPAIGN};
use hogs_sim::chance::{mission_of_colours, pattern_name, Code, Recipe};
use hogs_sim::random::Random;
use hogs_sim::setup::Squad;
use hogs_sim::world::{Wish, World};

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

/// Tiles along a side of a map.
const TILES: usize = 64;

/// `GROUND=painted`: the same tests for that.
fn fineness() -> Fineness {
    if std::env::var("GROUND").is_ok_and(|ground| ground == "painted") { Fineness::Painted } else { Fineness::Finer }
}

/// `PIGS=full` or `light`.
fn detail() -> Option<PigDetail> {
    std::env::var("PIGS").ok().map(|pigs| if pigs == "light" { PigDetail::Light } else { PigDetail::Full })
}

fn files() -> Installed {
    Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA").into())
}

fn world(files: &Installed, mission: i32) -> World {
    let squads = (0..2).map(|nation| Squad::recruit(nation, &mut Random(3))).collect();
    let party = is_for_several(mission).then(|| Party::new(vec![true, true]));
    load(files, &Choice { mission, simple_weapons: false, recipe: None, enemy_is_perfect: false, squads, party, seed: 3 }).unwrap()
}

/// The same when the battle has gone on for a while: before its first step no pig stands as it should.
fn begun(files: &Installed, mission: i32) -> World {
    const STEPS: usize = 400;
    let mut world = world(files, mission);
    for _ in 0..STEPS {
        step(&mut world, &mut Nobody);
    }
    world
}

/// A map that this edition of the game does not have is passed over.
fn maps(files: &Installed) -> Vec<i32> {
    let maps: BTreeSet<i32> = CAMPAIGN.into_iter().chain((0..60).filter(|&map| is_for_several(map))).collect();
    let maps: Vec<i32> = maps.into_iter().filter(|&map| map_name(map).is_some_and(|name| files.read(&format!("maps/{name}.pog")).is_ok())).collect();
    assert!(maps.len() > 30, "only {} maps", maps.len());
    maps
}

fn light(fine: &Fine, number: usize, x: usize, y: usize) -> [f32; 3] {
    let [left, top] = fine.spots[number].at;
    let at = ((top + y) * fine.size[0] + left + x) * 4;
    [0, 1, 2].map(|i| f32::from(fine.levels[0][at + i]))
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum()
}

/// On every map: each picture keeps its colour as a whole, and where the game's own pictures go on from tile to tile, ours do.
#[test]
fn every_map_gets_finer_pictures() {
    let files = files();
    let mut slowest = 0.0_f64;
    for mission in maps(&files) {
        let world = world(&files, mission);
        let map = map_name(mission).unwrap();
        let textures = read_pictures(&files, map).unwrap();
        let wash = Wash::of_mission(mission_of_colours(world.battle.mission, world.battle.landscape));
        let mut dyed = textures.clone();
        dyed.iter_mut().for_each(|texture| wash.on_ground(texture));
        let began = Instant::now();
        let fine = finer(&textures, &dyed, &world.ground, map, fineness());
        let seconds = began.elapsed().as_secs_f64();
        slowest = slowest.max(seconds);
        let ways: Vec<Way> = ways(&world.ground);

        // The mean colour of a picture that has no holes.
        let used: BTreeSet<Way> = ways.iter().copied().collect();
        let mut most = 0.0_f32;
        for &way in used.iter().filter(|way| dyed.get(way.0).is_some_and(|texture| Holes::of(texture) == Holes::None)) {
            let number = fine.number(way).expect("every way of the map is there");
            let plain = hogs_render::scene::textures::Points::of_ground(&dyed[way.0]);
            let mean = |sum: [f32; 3], count: usize| sum.map(|part| part / count as f32);
            let add = |sum: [f32; 3], point: [f32; 3]| [0, 1, 2].map(|i| sum[i] + point[i]);
            let before = mean(plain.points.iter().map(|p| [p[0], p[1], p[2]].map(f32::from)).fold([0.0; 3], add), plain.points.len());
            let now = mean((0..SIDE * SIDE).map(|at| light(&fine, number, at % SIDE, at / SIDE)).fold([0.0; 3], add), SIDE * SIDE);
            most = most.max(apart(before, now));
        }
        assert!(most < 12.0, "{map}: a picture has another colour, by {most}");

        // Steps of brightness from tile to tile and inside a tile.
        let (mut over, mut inside, mut count) = (0.0, 0.0, 0);
        for (at, pair) in ways.windows(2).enumerate().filter(|(at, _)| at % TILES + 1 < TILES) {
            let _ = at;
            let is_land = |way: Way| dyed.get(way.0).is_some_and(|texture| Holes::of(texture) == Holes::None);
            if !pair.iter().all(|&way| is_land(way)) {
                continue;
            }
            let [left, right] = [pair[0], pair[1]].map(|way| fine.number(way).unwrap());
            for y in 0..SIDE {
                over += apart(light(&fine, left, SIDE - 1, y), light(&fine, right, 0, y));
                inside += apart(light(&fine, left, SIDE / 2 - 1, y), light(&fine, left, SIDE / 2, y));
                count += 1;
            }
        }
        let [over, inside] = [over, inside].map(|sum| sum / count.max(1) as f32);
        // The same for what is left without the fine structure: a strip on both sides of the edge against one in the middle.
        let strip = |number: usize, x: usize, y: usize| -> f32 { (0..64).map(|i| light(&fine, number, x + i % 8, y + i / 8).iter().sum::<f32>() / 3.0).sum::<f32>() / 64.0 };
        let (mut soft_over, mut soft_inside, mut strips) = (0.0, 0.0, 0);
        for (at, pair) in ways.windows(2).enumerate().filter(|(at, _)| at % TILES + 1 < TILES) {
            if !pair.iter().all(|&way| dyed.get(way.0).is_some_and(|texture| Holes::of(texture) == Holes::None)) { continue }
            let [left, right] = [0, 1].map(|i| fine.number_at(at + i, pair[i]).unwrap());
            for y in (0..SIDE).step_by(8) {
                soft_over += (strip(left, SIDE - 8, y) - strip(right, 0, y)).abs();
                soft_inside += (strip(left, SIDE / 2 - 8, y) - strip(left, SIDE / 2, y)).abs();
                strips += 1;
            }
        }
        let [soft_over, soft_inside] = [soft_over, soft_inside].map(|sum| sum / strips.max(1) as f32);
        let bytes: usize = fine.levels.iter().map(Vec::len).sum();
        println!("{mission:2} {map:8} {:3} pictures, {:3} ways, {:3} MB, {seconds:.2} s, colour {most:.1}, steps {over:.1} over the edge, {inside:.1} inside, strips {soft_over:.2} over, {soft_inside:.2} inside", textures.len(), fine.spots.len(), bytes >> 20);
        assert!(fine.size.iter().all(|&side| side <= 8192), "{map}: too large for a graphics card");
        if std::env::var_os("SUMS").is_some() {
            println!("sum {map} {:08x}", fine.levels.iter().flatten().fold(0x811c_9dc5u32, |sum, &byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193)));
        }
        if let Some(folder) = std::env::var_os("SHEETS") {
            save(&PathBuf::from(folder).join(format!("{mission}-{map}.ppm")), fine.size, &fine.levels[0]);
        }
    }
    println!("slowest {slowest:.2} s");
}

fn save(file: &std::path::Path, [width, height]: [usize; 2], points: &[u8]) {
    let mut out = format!("P6 {width} {height} 255\n").into_bytes();
    out.extend(points.chunks(4).flat_map(|point| [point[0], point[1], point[2]]));
    std::fs::write(file, out).unwrap();
}

/// Maps made by lot are laid only when the battle is loaded. Every tile of them has its finer picture, too, in the way it lies.
#[test]
fn maps_made_by_lot_get_them_too() {
    let files = files();
    let mut random = Random(8);
    let mut themes = BTreeSet::new();
    for _ in 0..40 {
        let recipe = Recipe::by_code(Code::draw(&mut random), 1);
        let squads = (0..2).map(|nation| Squad::recruit(nation, &mut random)).collect();
        let choice = Choice { mission: recipe.mission(), simple_weapons: false, recipe: Some(recipe.clone()), enemy_is_perfect: false, squads, party: Some(Party::new(vec![true, true])), seed: 3 };
        let world = load(&files, &choice).unwrap();
        let map = pattern_name(recipe.mission()).unwrap();
        themes.insert(map);
        let textures = read_pictures(&files, map).unwrap();
        let fine = finer(&textures, &textures, &world.ground, map, fineness());
        let known = textures.len() - 1;
        for way in ways(&world.ground).into_iter().filter(|way| way.0 < known) {
            let number = fine.number(way).unwrap_or_else(|| panic!("{map}: no picture for {way:?}"));
            assert_eq!(fine.plain()[number], way.0);
        }
        assert!(fine.size.iter().all(|&side| side <= 8192) && fine.spots.len() > 50);
    }
    println!("{} patterns: {themes:?}", themes.len());
    assert!(themes.len() > 3);
}

/// Brightness of a picture in the game's 32 x 32 points, smoothed over 3 x 3 of them so that the dots of its 16 colours do not count.
fn drawn(point: impl Fn(usize, usize) -> f32) -> Vec<f32> {
    const SMALL: usize = 32;
    let near = |at: usize| at.saturating_sub(1)..(at + 2).min(SMALL);
    (0..SMALL * SMALL).map(|at| {
        let all: Vec<f32> = near(at / SMALL).flat_map(|y| near(at % SMALL).map(move |x| (x, y))).map(|(x, y)| point(x, y)).collect();
        all.iter().sum::<f32>() / all.len() as f32
    }).collect()
}

/// How much of what is drawn on a picture is still there in ours, 1 being all of it: by so much ours gets darker where the game's does. And how strong the
/// drawing is, and how strong what ours adds to it.
fn kept(game: &[f32], ours: &[f32]) -> [f32; 3] {
    let mean = |of: &[f32]| of.iter().sum::<f32>() / of.len() as f32;
    let (a, b) = (mean(game), mean(ours));
    let sum = |of: &dyn Fn(f32, f32) -> f32| game.iter().zip(ours).map(|(x, y)| of(x - a, y - b)).sum::<f32>() / game.len() as f32;
    let drawing = sum(&|x, _| x * x).max(1e-6);
    let part = sum(&|x, y| x * y) / drawing;
    [part, drawing.sqrt(), sum(&|x, y| (y - part * x) * (y - part * x)).sqrt()]
}

/// Paths, tracks and the edges between two kinds of ground are drawn on the pictures, and ours keep them.
#[test]
fn what_is_drawn_on_the_ground_stays() {
    /// Weaker than that nobody sees it: steps of brightness, of 255.
    const FAINT: f32 = 2.0;
    let files = files();
    let mut all = Vec::new();
    for mission in maps(&files) {
        let world = world(&files, mission);
        let map = map_name(mission).unwrap();
        let textures = read_pictures(&files, map).unwrap();
        let wash = Wash::of_mission(mission_of_colours(world.battle.mission, world.battle.landscape)).under_lamps();
        let mut dyed = textures.clone();
        dyed.iter_mut().for_each(|texture| wash.on_ground(texture));
        let fine = finer(&textures, &dyed, &world.ground, map, fineness());
        for way in ways(&world.ground).into_iter().filter(|way| way.1 == 0).collect::<BTreeSet<Way>>() {
            if dyed.get(way.0).is_none_or(|texture| Holes::of(texture) != Holes::None) { continue }
            let plain = hogs_render::scene::textures::Points::of_ground(&dyed[way.0]);
            let bright = |rgb: [f32; 3]| rgb.iter().sum::<f32>() / 3.0;
            let game = drawn(|x, y| { let p = plain.points[y * 32 + x]; bright([p[0], p[1], p[2]].map(f32::from)) });
            let number = fine.number(way).unwrap();
            let ours = drawn(|x, y| (0..16).map(|i| bright(light(&fine, number, x * 4 + i % 4, y * 4 + i / 4))).sum::<f32>() / 16.0);
            let [part, drawing, added] = kept(&game, &ours);
            if drawing >= FAINT { all.push((part, drawing, added, mission, map, way.0)); }
        }
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let count = all.len();
    println!("{count} pictures; kept: least {:.2}, a tenth below {:.2}, half below {:.2}", all[0].0, all[count / 10].0, all[count / 2].0);
    for (part, drawing, added, mission, map, picture) in all.iter().take(25) {
        println!("  {part:.2} of a drawing of {drawing:.1}, added {added:.1}: {mission} {map} picture {picture}");
    }
    match fineness() {
        Fineness::Finer => assert!(all[0].0 > 0.7 && all[count / 10].0 > 0.92 && all[count / 2].0 > 0.97, "drawings get paler"),
        Fineness::Painted => {
            // The maps of patchwork are painted as sewn cloth in place of their dots.
            let rest: Vec<f32> = all.iter().filter(|one| !one.4.starts_with("play")).map(|one| one.0).collect();
            assert!(rest[0] > 0.6 && rest[rest.len() / 10] > 0.85 && rest[rest.len() / 2] > 0.97, "drawings get paler: {} {} {}", rest[0], rest[rest.len() / 10], rest[rest.len() / 2]);
        }
    }
    all.sort_by(|a, b| (b.2 / b.1).total_cmp(&(a.2 / a.1)));
    println!("most covered:");
    for (part, drawing, added, mission, map, picture) in all.iter().take(12) {
        println!("  added {added:.1} to a drawing of {drawing:.1}, {part:.2} kept: {mission} {map} picture {picture}");
    }
}

/// The points that something on the ground covers, and those around it, from a picture with it and one without. `None` where it covers too little.
fn covered(with: &[u8], without: &[u8], width: usize) -> Option<[Vec<usize>; 2]> {
    const RING: usize = 8;
    let count = with.len() / 4;
    let is_it: Vec<bool> = (0..count).map(|at| apart(colour(with, at), colour(without, at)) > 24.0).collect();
    let its: Vec<usize> = (0..count).filter(|&at| is_it[at]).collect();
    if its.len() < 300 {
        return None;
    }
    let mut is_near = vec![false; count];
    for &at in &its {
        for y in (at / width).saturating_sub(RING)..=(at / width + RING).min(count / width - 1) {
            for x in (at % width).saturating_sub(RING)..=(at % width + RING).min(width - 1) {
                is_near[y * width + x] = true;
            }
        }
    }
    let around = (0..count).filter(|&at| is_near[at] && !is_it[at]).collect();
    Some([its, around])
}

fn colour(image: &[u8], at: usize) -> [f32; 3] {
    [0, 1, 2].map(|i| f32::from(image[at * 4 + i]))
}

/// What one sees of it: how far its colours are from the ground around it, each point for itself, because a sign is yellow and black and not brown. And how
/// uneven that ground is.
fn stands_out(with: &[u8], without: &[u8], [its, around]: &[Vec<usize>; 2]) -> (f32, f32) {
    let mean = |image: &[u8], places: &[usize]| [0, 1, 2].map(|i| places.iter().map(|&at| colour(image, at)[i]).sum::<f32>() / places.len().max(1) as f32);
    let ground = mean(without, around);
    let long = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum::<f32>();
    let apart = |image: &[u8], places: &[usize]| (places.iter().map(|&at| long(colour(image, at), ground)).sum::<f32>() / places.len().max(1) as f32).sqrt();
    (apart(with, its), apart(without, around))
}

/// By hand, on a graphics card: whether the signs for mines stand out from the finer ground as they do from the game's own, and how it is with pigs and crates.
/// A line for each: `seen <map> <ground> <what> <its number> <how far away> <difference> <unevenness of the ground>`.
#[test]
#[ignore = "takes a graphics card"]
fn what_stands_on_the_ground_is_seen() {
    const SIZE: (u32, u32) = (960, 540);
    const MOST: usize = 8;
    let files = files();
    let wanted: Option<Vec<i32>> = std::env::var("MAPS").ok().map(|maps| maps.split(',').map(|map| map.parse().unwrap()).collect());
    type Place = (&'static str, usize, i32, usize);
    let mut seen: BTreeMap<Place, [(f32, f32); 2]> = BTreeMap::new();
    for mission in maps(&files).into_iter().filter(|map| wanted.as_ref().is_none_or(|wanted| wanted.contains(map))) {
        let world = begun(&files, mission);
        let map = map_name(mission).unwrap();
        let mut screen = Screen::hidden(SIZE).unwrap();
        screen.smooth_edges(true);
        // The same points on each ground, those of the game's own.
        let mut points: BTreeMap<(usize, usize), Option<[Vec<usize>; 2]>> = BTreeMap::new();
        for (name_of, fineness) in [("off", None), ("fine", Some(Fineness::Finer)), ("painted", Some(Fineness::Painted))] {
            let (gpu, renderer) = screen.parts();
            let mut scene = Scene::load(gpu, renderer, &files, map, &world, true, (fineness, None)).unwrap();
            scene.finish(gpu, renderer, &files, &world, true).unwrap();
            (scene.has_haze, scene.is_near_ground_flat) = (false, false);
            let all = Snapshot::of(&world);
            let empty = Snapshot { things: Vec::new(), pigs: Vec::new(), glows: Vec::new(), ..all.clone() };
            let pigs = all.pigs.iter().take(MOST).map(|pig| ("pig", pig.bones[0].place, Snapshot { pigs: vec![pig.clone()], ..empty.clone() }, None));
            let crates = all.things.iter().filter(|thing| world.pickups.contains(&thing.id)).take(MOST).map(|thing| ("crate", thing.frame.place, Snapshot { things: vec![thing.clone()], ..empty.clone() }, None));
            // Tiles by lot, the same for each ground. The middle of a map is at 0.
            let mut lots = Random(7);
            let signs = (0..MOST).map(|_| {
                let tile = [0, 1].map(|_| (lots.below(48) + 8) as u8);
                let [x, z] = tile.map(|at| (i32::from(at) - TILES as i32 / 2) * 512 + 256);
                let y = world.ground.height(x as i16, z as i16);
                ("sign", [x as f32, y as f32, z as f32], empty.clone(), Some(tile))
            }).filter(|(_, place, ..)| place[1] > 0.0);
            for (number, (what, place, with, tile)) in pigs.chain(crates).chain(signs.collect::<Vec<_>>()).enumerate() {
                let mut pictures = Vec::new();
                for (far, above) in [(900.0, 500.0), (2500.0, 1200.0)] {
                    let eye = [place[0] - far, place[1] + above, place[2]];
                    for (with_it, snapshot) in [(false, &empty), (true, &with)] {
                        // The signs are taken last, when the ground without them is done.
                        pictures.push((far, with_it, eye, snapshot));
                    }
                }
                pictures.sort_by_key(|picture| picture.1);
                let mut taken = Vec::new();
                for (far, with_it, eye, snapshot) in pictures {
                    if let (true, Some(tile)) = (with_it, tile) {
                        scene.hear(&Wish::ShowTile { tile, picture: None });
                    }
                    let mut now = snapshot.clone();
                    (now.look.place, now.look.rise, now.look.heading, now.look.watched) = (eye, 3770, 0, None);
                    let (gpu, renderer) = screen.parts();
                    scene.draw(gpu, renderer, &now, &now, 1.0, SIZE);
                    taken.push((far, with_it, screen.show(true).unwrap().unwrap().rgba));
                }
                for i in 0..2 {
                    let points = points.entry((number, i)).or_insert_with(|| covered(&taken[i + 2].2, &taken[i].2, SIZE.0 as usize));
                    if let Some(points) = points {
                        let (difference, uneven) = stands_out(&taken[i + 2].2, &taken[i].2, points);
                        println!("seen {map} {name_of} {what} {number} {} {difference:.1} {uneven:.1}", taken[i].0);
                        let clear = (difference, uneven);
                        let place = seen.entry((what, number, mission, i)).or_default();
                        if name_of == "off" { place[0] = clear } else if name_of == "painted" { place[1] = clear }
                    }
                }
                if let Some(folder) = std::env::var_os("VIEWS") {
                    for (far, with_it, image) in taken.iter().filter(|picture| picture.1) {
                        save(&PathBuf::from(&folder).join(format!("{map}-{what}-{number}-{far}-{name_of}-{with_it}.ppm")), [SIZE.0 as usize, SIZE.1 as usize], image);
                    }
                }
            }
            scene.close(screen.parts().1);
        }
    }
    // A mine that was laid in the battle is shown by its sign only; the small map has those that were there from the beginning. Pigs have names over them
    // and, like crates, a mark on the small map. So for those there are only numbers.
    // The sign itself has to be about as strong as the game's own. The ground around it may be livelier, but not without end.
    const OWN: f32 = 0.95;
    const AROUND: f32 = 0.70;
    let is_too_weak = |[(before, smooth), (now, lively)]: &[(f32, f32); 2]| now / before < OWN || now / (lively + 6.0) < before / (smooth + 6.0) * AROUND;
    // This one lies behind a rock, on each ground. What is measured there is the rock.
    const HIDDEN: Place = ("sign", 14, 40, 1);
    let too_little: Vec<String> = seen.iter().filter(|(place, both)| place.0 == "sign" && **place != HIDDEN && is_too_weak(both)).map(|((what, number, mission, i), both)| {
        format!("{what} {number} on map {mission}, {}: {both:.1?}", ["near", "far"][*i])
    }).collect();
    println!("{} places, {} of them too unclear: {too_little:#?}", seen.len(), too_little.len());
    assert!(!seen.is_empty() && too_little.is_empty());
}

/// By hand, on a graphics card: `VIEWS=<folder> MAPS=9`: the first seconds of a battle for which nothing was painted ahead, and how long its pictures take.
/// With fewer places of the processor (`taskset`) it is as on a slower PC.
#[test]
#[ignore = "takes a graphics card"]
fn the_first_seconds() {
    const SIZE: (u32, u32) = (1920, 1080);
    const MOMENTS: [f32; 7] = [0.0, 0.25, 0.5, 1.0, 2.0, 3.5, 5.0];
    let files = files();
    let folder = PathBuf::from(std::env::var_os("VIEWS").expect("VIEWS"));
    let mission = std::env::var("MAPS").map_or(9, |map| map.parse().unwrap());
    let world = begun(&files, mission);
    let map = map_name(mission).unwrap();
    let mut screen = Screen::hidden(SIZE).unwrap();
    screen.smooth_edges(true);
    let looks = (Some(Fineness::Painted), Some(PigDetail::Full));
    let loading = Instant::now();
    let (gpu, renderer) = screen.parts();
    let mut scene = Scene::load(gpu, renderer, &files, map, &world, true, looks).unwrap();
    println!("loaded in {:.2} s", loading.elapsed().as_secs_f64());
    scene.has_haze = false;
    let mut now = Snapshot::of(&world);
    let pig = now.pigs[0].bones[0].place;
    (now.look.place, now.look.rise, now.look.heading) = ([pig[0] - 800.0, pig[1] + 250.0, pig[2]], 3900, 0);
    // What the program does as soon as it knows the battle.
    let paints = std::thread::spawn({
        let (files, world) = (Installed(files.0.clone()), world.clone());
        move || prepare(&files, map, &world, true, (None, looks.1), &Arc::new(AtomicBool::new(false)))
    });
    let (began, mut moments, mut times) = (Instant::now(), MOMENTS.into_iter().peekable(), Vec::new());
    let mut finished = None;
    while finished.is_none() || moments.peek().is_some() {
        let picture = Instant::now();
        let shot = moments.next_if(|&moment| began.elapsed().as_secs_f32() >= moment);
        let (gpu, renderer) = screen.parts();
        scene.draw(gpu, renderer, &now, &now, 1.0, SIZE);
        let image = screen.show(shot.is_some()).unwrap();
        if let (Some(moment), Some(image)) = (shot, image) {
            save(&folder.join(format!("first-{map}-{moment}.ppm")), [SIZE.0 as usize, SIZE.1 as usize], &image.rgba);
        } else if finished.is_none() {
            times.push(picture.elapsed().as_secs_f64() * 1000.0);
        }
        if finished.is_none() && scene.is_finished() {
            finished = Some(began.elapsed());
        }
        std::thread::sleep(Duration::from_millis(16).saturating_sub(picture.elapsed()));
        assert!(began.elapsed() < Duration::from_secs(60), "for ever");
    }
    paints.join().unwrap();
    times.sort_by(f64::total_cmp);
    println!("all is painted after {:.1} s; {} pictures until then: half within {:.1} ms, 99 of 100 within {:.1} ms, the longest {:.1} ms", finished.unwrap().as_secs_f64(), times.len(), times[times.len() / 2], times[times.len() * 99 / 100], times[times.len() - 1]);
    scene.close(screen.parts().1);
}

/// By hand, on a graphics card: `VIEWS=<folder>`: each kind of body from behind and from the side, as in the file (`false`) and repaired.
#[test]
#[ignore = "takes a graphics card"]
fn bodies_from_behind() {
    const SIZE: (u32, u32) = (1600, 1600);
    let files = files();
    let folder = PathBuf::from(std::env::var_os("VIEWS").expect("VIEWS"));
    /// By day, on grass.
    const MAP: i32 = 9;
    let world = begun(&files, MAP);
    let mut screen = Screen::hidden(SIZE).unwrap();
    for is_repaired in [false, true] {
        let (gpu, renderer) = screen.parts();
        let mut scene = Scene::load(gpu, renderer, &files, map_name(MAP).unwrap(), &world, is_repaired, (None, detail())).unwrap();
        scene.finish(gpu, renderer, &files, &world, is_repaired).unwrap();
        scene.has_haze = false;
        let mut now = Snapshot::of(&world);
        now.pigs.truncate(1);
        let pig = now.pigs[0].bones[0].place;
        for (build, side) in (0..9).flat_map(|build| (4..8).map(move |side| (build, side))) {
            now.pigs[0].build = build;
            let turn = side as f32 * std::f32::consts::FRAC_PI_6;
            let [back, aside] = [turn.cos() * 1000.0, turn.sin() * 1000.0];
            (now.look.place, now.look.rise, now.look.heading) = ([pig[0] - back, pig[1] + 120.0, pig[2] - aside], 3960, side * 4096 / 12);
            let (gpu, renderer) = screen.parts();
            scene.draw(gpu, renderer, &now, &now, 1.0, SIZE);
            let image = screen.show(true).unwrap().unwrap();
            save(&folder.join(format!("body-{build}-{side}-{is_repaired}{}.ppm", if detail().is_some() { "-finer" } else { "" })), [SIZE.0 as usize, SIZE.1 as usize], &image.rgba);
        }
        scene.close(screen.parts().1);
    }
}

/// By hand, on a graphics card: `VIEWS=<folder> MAPS=1,2 SIZE=3440x1440`: every map from near the ground and from above, with the game's pictures and ours.
#[test]
#[ignore = "takes a graphics card"]
fn views_off_and_on() {
    let files = files();
    let folder = PathBuf::from(std::env::var_os("VIEWS").expect("VIEWS"));
    let (width, height) = std::env::var("SIZE").ok().and_then(|size| size.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap()))).unwrap_or((1280, 720));
    let wanted: Option<Vec<i32>> = std::env::var("MAPS").ok().map(|maps| maps.split(',').map(|map| map.parse().unwrap()).collect());
    for mission in maps(&files).into_iter().filter(|map| wanted.as_ref().is_none_or(|wanted| wanted.contains(map))) {
        let world = world(&files, mission);
        let map = map_name(mission).unwrap();
        let mut screen = Screen::hidden((width, height)).unwrap();
        screen.smooth_edges(true);
        for (name_of, fineness) in [("off", None), ("on", Some(Fineness::Finer)), ("painted", Some(Fineness::Painted))] {
            let (gpu, renderer) = screen.parts();
            let began = Instant::now();
            let mut scene = Scene::load(gpu, renderer, &files, map, &world, true, (fineness, None)).unwrap();
            scene.finish(gpu, renderer, &files, &world, true).unwrap();
            let loaded = began.elapsed().as_secs_f64();
            (scene.has_haze, scene.is_near_ground_flat) = (false, false);
            let mut now = Snapshot::of(&world);
            let pig = world.thing(world.pigs[0]).place();
            for (name, back, above, rise) in [("near", 900, 350, 3980), ("low", 300, 180, 3900), ("above", 2500, 3500, 3400)] {
                let [x, z] = [pig[0] - back as i16, pig[2]];
                let y = world.ground.height(x, z).max(world.ground.height(pig[0], z)) + above;
                (now.look.place, now.look.rise, now.look.heading) = ([f32::from(x), y as f32, f32::from(z)], rise, 0);
                let (gpu, renderer) = screen.parts();
                scene.draw(gpu, renderer, &now, &now, 1.0, (width, height));
                let image = screen.show(true).unwrap().unwrap();
                save(&folder.join(format!("{mission}-{name}-{}.ppm", name_of)), [width as usize, height as usize], &image.rgba);
            }
            // Pictures as fast as they come, the last one fetched so that all are done.
            const PICTURES: u32 = 300;
            let began = Instant::now();
            for i in 1..=PICTURES {
                let (gpu, renderer) = screen.parts();
                scene.draw(gpu, renderer, &now, &now, 1.0, (width, height));
                screen.show(i % 10 == 0).unwrap();
            }
            println!("{mission} {map}, ground {name_of}: loaded in {loaded:.3} s, {:.2} ms a picture", began.elapsed().as_secs_f64() * 1000.0 / f64::from(PICTURES));
            scene.close(screen.parts().1);
        }
    }
}
