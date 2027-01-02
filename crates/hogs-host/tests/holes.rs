//! Looks down on every map from many places with a loud colour behind the ground: wherever it shows there is a hole. By hand, on a graphics card:
//! `HOLES=<folder for pictures> cargo test -p hogs-host --release --test holes -- --ignored --nocapture`

use std::path::PathBuf;

use hogs_formats::Folder;
use hogs_render::scene::fine::Fineness;
use hogs_render::scene::{Scene, Snapshot};
use hogs_render::Screen;
use hogs_sim::campaign::{is_for_several, load, map_name, Choice, Party, CAMPAIGN};
use hogs_sim::random::Random;
use hogs_sim::setup::Squad;

const SIZE: (u32, u32) = (1280, 960);
const LOUD: [u8; 3] = [255, 0, 255];

/// Loud points that do not hang together with the upper edge: up there one looks over the end of the map.
fn holes(points: &[u8], width: usize) -> usize {
    let mut is_loud: Vec<bool> = points.chunks(4).map(|point| point[..3] == LOUD).collect();
    let mut open: Vec<usize> = (0..width).filter(|&at| is_loud[at]).collect();
    while let Some(at) = open.pop() {
        if !std::mem::take(&mut is_loud[at]) {
            continue;
        }
        let column = at % width;
        let beside = [(column > 0).then(|| at - 1), (column + 1 < width).then_some(at + 1), at.checked_sub(width), Some(at + width)];
        open.extend(beside.into_iter().flatten().filter(|&at| is_loud.get(at) == Some(&true)));
    }
    is_loud.into_iter().filter(|&is_loud| is_loud).count()
}

#[test]
fn a_hole_is_told_from_the_sky() {
    let picture = |rows: [&str; 4]| -> Vec<u8> { rows.concat().chars().flat_map(|c| if c == '#' { [255, 0, 255, 255] } else { [1, 2, 3, 255] }).collect() };
    assert_eq!(holes(&picture(["##...", ".#...", ".#...", "....."]), 5), 0);
    assert_eq!(holes(&picture(["##...", "...#.", "...##", "#...."]), 5), 4);
}

#[test]
#[ignore = "takes minutes and a graphics card"]
fn no_map_has_a_hole() {
    let files = Folder(std::env::var_os("HOGS_DATA").expect("HOGS_DATA").into());
    let folder = PathBuf::from(std::env::var_os("HOLES").expect("HOLES"));
    let mut maps: Vec<i32> = CAMPAIGN.into_iter().chain((0..60).filter(|&map| is_for_several(map))).collect();
    maps.sort_unstable();
    maps.dedup();
    let mut with_holes = 0;
    for mission in maps {
        let squads = (0..2).map(|nation| Squad::recruit(nation, &mut Random(3))).collect();
        let party = is_for_several(mission).then(|| Party::new(vec![true, true]));
        let choice = Choice { mission, simple_weapons: false, recipe: None, enemy_is_perfect: false, squads, party, seed: 3 };
        let world = load(&files, &choice).unwrap();
        let mut screen = Screen::hidden(SIZE).unwrap();
        let (gpu, renderer) = screen.parts();
        let mut scene = Scene::load(gpu, renderer, &files, map_name(mission).unwrap(), &world, false, (match std::env::var("FINE").as_deref() { Ok("painted") => Some(Fineness::Painted), Ok(_) => Some(Fineness::Finer), _ => None }, None)).unwrap();
        scene.finish(gpu, renderer, &files, &world, false).unwrap();
        (scene.has_haze, scene.is_near_ground_flat, scene.backdrop) = (false, false, Some(LOUD));
        let mut now = Snapshot::of(&world);
        let mut worst: Option<(usize, String, Vec<u8>)> = None;
        let (mut pictures, mut seen) = (0, 0);
        const SPOTS: i32 = 13;
        const APART: i32 = 1500;
        for (i, k) in (0..SPOTS).flat_map(|i| (0..SPOTS).map(move |k| (i, k))) {
            let [x, z] = [i, k].map(|n| ((n - SPOTS / 2) * APART + 37) as i16);
            for (above, rise, heading) in [(1500, 3172, 100), (1500, 3500, 1100), (700, 3400, 2300)] {
                let y = world.ground.height(x, z).max(0) + above;
                (now.look.place, now.look.rise, now.look.heading) = ([f32::from(x), y as f32, f32::from(z)], rise, heading);
                let (gpu, renderer) = screen.parts();
                scene.draw(gpu, renderer, &now, &now, 1.0, SIZE);
                let image = screen.show(true).unwrap().unwrap();
                let count = holes(&image.rgba, SIZE.0 as usize);
                pictures += 1;
                seen += usize::from(count > 0);
                if count > worst.as_ref().map_or(0, |worst| worst.0) {
                    worst = Some((count, format!("{x} {y} {z}, rise {rise}, heading {heading}"), image.rgba));
                }
            }
        }
        if let Some((count, from, points)) = worst {
            with_holes += 1;
            println!("map {mission} {}: holes in {seen} of {pictures} pictures, most {count} points from {from}", map_name(mission).unwrap());
            let mut out = format!("P6 {} {} 255\n", SIZE.0, SIZE.1).into_bytes();
            out.extend(points.chunks(4).flat_map(|point| [point[0], point[1], point[2]]));
            std::fs::write(folder.join(format!("{mission}.ppm")), out).unwrap();
        } else {
            println!("map {mission} {}: none in {pictures} pictures", map_name(mission).unwrap());
        }
    }
    assert_eq!(with_holes, 0, "maps with holes");
}
