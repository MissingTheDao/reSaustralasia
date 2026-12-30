//! With the files of an installed game, whose folder `HOGS_DATA` names. Without it these tests fail.

use hogs_formats::model::{read_skeleton, BONES};
use hogs_formats::movement::read_movements;
use hogs_formats::objects::{read_objects, Kind as Sort, Object};
use hogs_sim::bones::{Course, Frame, Stance};
use hogs_sim::firing;
use hogs_sim::pig::{pig_mut, Run};
use hogs_sim::setup::{self, Rules, Side};
use hogs_sim::thing::Kind;
use hogs_sim::world::{ThingId, World};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    std::env::var("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into()
}

/// All files with this ending, wherever they lie. Names come in capitals and small letters.
fn with_ending(folder: &Path, ending: &str, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            with_ending(&path, ending, found);
        } else if path.to_str().unwrap().to_uppercase().ends_with(ending) {
            found.push(path);
        }
    }
    found.sort();
}

fn files(ending: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    with_ending(&root(), ending, &mut found);
    assert!(!found.is_empty(), "no file {ending}");
    found
}

fn figures(world: &mut World) {
    let movements = std::fs::read(&files("MCAP.MAD")[0]).unwrap();
    world.figures.movements = read_movements(&movements).unwrap().into();
    let skeleton = files("PIG.HIR").first().map(|path| std::fs::read(path).unwrap());
    world.figures.skeleton = read_skeleton(&skeleton.expect("no skeleton")).unwrap();
}

fn world(ground: &Path) -> World {
    let ground = hogs_formats::ground::Ground::read(&std::fs::read(ground).unwrap(), 16).unwrap();
    World::new(setup::ground(&ground))
}

fn maps() -> Vec<(PathBuf, Vec<Object>)> {
    files(".POG").into_iter().map(|path| {
        let objects = read_objects(&std::fs::read(&path).unwrap()).unwrap();
        (path, objects)
    }).collect()
}

/// A number of the right range for a name; which one exactly does not matter here.
fn number_of(objects: &[Object], name: &str) -> i32 {
    let object = objects.iter().find(|object| object.name == name).unwrap();
    match object.kind {
        Sort::Pig => 0x1c6,
        Sort::Building => 1,
        Sort::Vehicle => 0x1bd,
        Sort::Fish => 0x17e,
        Sort::Scenery if object.body.shape == 1 => 0x1c + 0x6e,
        Sort::Scenery => 0x1c + 2,
        Sort::Pickup => 0x14 + ["CRATE1", "CRATE2", "CRATE4", "PROPOINT", "DRUM", "DRUM2"].iter().position(|&n| n == name).unwrap() as i32,
        Sort::Unknown => 0,
    }
}

fn rules(people: usize, computers: usize) -> Rules {
    let side = |by_computer| Side { by_computer };
    let sides = [vec![side(false); people], vec![side(true); computers]].concat();
    Rules { sides, squads_in_play: people, squad: 5, demo: false, own_places: None, plain_scenery: false, squads: Vec::new() }
}

#[test]
fn every_map_comes_into_the_world() {
    let mut things = 0;
    let maps = maps();
    assert_eq!(maps.len(), 61);
    let mut dressed = world(&files(".PMG")[0]);
    figures(&mut dressed);
    for (path, objects) in &maps {
        let mut world = world(&path.with_extension(if path.with_extension("PMG").exists() { "PMG" } else { "pmg" }));
        world.figures = dressed.figures.clone();
        setup::place_things(&mut world, objects, &rules(1, 0), |name| number_of(objects, name));
        for &id in &world.order {
            let thing = world.thing(id);
            assert!(world.cells[usize::from(thing.cell)].contains(&id), "{path:?}: {id:?} is in no square");
        }
        assert_eq!(world.cells.iter().map(Vec::len).sum::<usize>(), world.order.len(), "{path:?}");
        things += world.order.len();
    }
    assert!(things > 4000, "{things}");
}

#[test]
fn the_ground_joins_at_its_corners() {
    for (path, _) in maps() {
        let world = world(&path.with_extension(if path.with_extension("PMG").exists() { "PMG" } else { "pmg" }));
        let ground = &world.ground;
        // The outermost corners are out of reach: places are pulled in to 15871 from the middle.
        for i in 2..63 {
            for j in 2..63 {
                let (x, z) = ((i * 0x200 - 0x4000) as i16, (j * 0x200 - 0x4000) as i16);
                let corner = i32::from(ground.heights[(64 - j as usize) * 64 + i as usize]) * 2;
                assert_eq!(ground.height(x, z), corner, "{path:?} at {x}, {z}");
            }
        }
    }
}

/// The bones of every picture of every movement hang together: each as far from the one it hangs on as the skeleton says.
#[test]
fn pigs_do_not_fall_apart() {
    let mut world = world(&files(".PMG")[0]);
    figures(&mut world);
    let skeleton = world.figures.skeleton;
    let mut pictures = 0;
    let mut stance = Stance::default();
    for (movement, poses) in world.figures.movements.iter().enumerate() {
        for picture in 0..poses.len() {
            stance.legs = Course { movement: Some(movement), picture, ..Course::default() };
            stance.pose_at_once(&world.figures.movements, &skeleton, &Frame::ONE);
            for i in 1..BONES {
                let (bone, parent) = (&stance.bones[i], &stance.bones[skeleton[i].parent]);
                let length = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
                let gap = length([0, 1, 2].map(|k| bone.place[k] - parent.place[k]));
                let wanted = length(skeleton[i].place.map(f32::from)) * 0.5;
                // The trunk hangs on hips that turn with it, and those are not kept: here both are one movement.
                assert!((gap - wanted).abs() < 0.01 + wanted * 1e-4, "movement {movement}, picture {picture}, bone {i}: {gap} instead of {wanted}");
            }
            pictures += 1;
        }
    }
    assert_eq!(pictures, 4530);
}

#[test]
fn a_change_of_movement_takes_four_pictures() {
    let mut world = world(&files(".PMG")[0]);
    figures(&mut world);
    let skeleton = world.figures.skeleton;
    let movements = &world.figures.movements;
    let pose = |stance: &mut Stance| stance.pose(movements, &skeleton, &Frame::ONE);
    let mut stance = Stance::default();
    (stance.legs.movement, stance.legs.from) = (Some(0), Some(0));
    pose(&mut stance);
    stance.legs.movement = Some(5);
    let mut goal = Stance::default();
    (goal.legs.movement, goal.legs.from) = (Some(5), Some(5));
    pose(&mut goal);
    let mut steps = 0;
    while stance.legs.from != Some(5) {
        pose(&mut stance);
        steps += 1;
    }
    // The fourth is already the goal, the fifth only says so.
    assert_eq!((steps, stance.bones), (5, goal.bones));
}

#[test]
fn rifles_and_shotguns_fire() {
    let mut world = world(&files(".PMG")[0]);
    figures(&mut world);
    let (path, objects) = maps().into_iter().find(|(_, o)| o.iter().any(|o| o.kind == Sort::Pig && o.flags & 1 != 0)).unwrap();
    setup::place_things(&mut world, &objects, &rules(1, 0), |name| number_of(&objects, name));
    let pig = *world.pigs.first().unwrap_or_else(|| panic!("no pig in {path:?}"));
    {
        let pig = pig_mut(&mut world, pig);
        (pig.stance.legs.movement, pig.stance.legs.from, pig.strength) = (Some(0), Some(0), 0x1000);
        (pig.legs, pig.trunk) = (Run::default(), Run::default());
    }
    let shots = |world: &World| world.order.iter().filter(|&&id| matches!(world.thing(id).kind, Kind::Ammunition(_))).copied().collect::<Vec<ThingId>>();
    firing::fire(&mut world, pig, 7);
    assert_eq!(shots(&world).len(), 1);
    // It starts within reach of the pig's arms.
    let (from, to) = (world.thing(pig).place(), world.thing(shots(&world)[0]).place());
    let far = (0..3).map(|i| (i32::from(from[i]) - i32::from(to[i])).abs()).max().unwrap();
    assert!((1..300).contains(&far), "{from:?} {to:?}");
    firing::fire(&mut world, pig, 12);
    assert_eq!(shots(&world).len(), 11);
}
