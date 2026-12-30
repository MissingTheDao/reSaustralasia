//! From where the sounds of a battle are heard. What is ahead and what is to the right is asked of the eye that shows the battle, and not of
//! the formula of the sound.

use hogs_formats::Files;
use hogs_render::scene::eye::Eye;
use hogs_sim::ground::{Ground, Tile, SIDE};
use hogs_sim::world::{Wish, World};
use hogs_sound::{Layout, Output, Sound};

/// One sound, a second of a tone. Everything else is missing.
struct Disc;

const RATE: u32 = 8000;

impl Files for Disc {
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let tone: Vec<u8> = (0..RATE).map(|i| if i / 8 % 2 == 0 { 0x40 } else { 0xc0 }).collect();
        match name {
            "audio/sfxday.srl" => Ok(b"1 0 0 A 0 A\\ONE.wav".to_vec()),
            "a/one.wav" => Ok([b"RIFF".as_slice(), &(36 + RATE).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &RATE.to_le_bytes(), &RATE.to_le_bytes(), &1u16.to_le_bytes(), &8u16.to_le_bytes(), b"data", &RATE.to_le_bytes(), &tone].concat()),
            _ => Err(format!("{name} is not there")),
        }
    }
}

/// A sound so far to the right and so far ahead of the camera: what each speaker plays of it, one row for every moment.
fn heard(output: Output, channels: usize, heading: i32, [right, ahead]: [f32; 2]) -> Vec<Vec<f32>> {
    let mut world = World::new(Ground { heights: vec![0; SIDE * SIDE], tiles: vec![Tile::default(); SIDE * SIDE] });
    (world.camera.place, world.camera.heading) = ([700, 400, -900], heading);
    let axes = Eye { place: [0.0; 3], rise: 0.0, heading: heading as f32, narrow: 15.0 }.axes().0;
    let place = [0, 1, 2].map(|i| (f32::from(world.camera.place[i]) + right * axes[0][i] + ahead * axes[2][i]).round() as i16);
    let files = Disc;
    let mut sound = Sound::open(&files, 0, output).unwrap();
    sound.step(&world);
    sound.hear(&Wish::Sound { number: 0, volume: 100, pan: 0, pitch: 100, place: Some(place), sort: 0 }, &world);
    sound.samples(4000).chunks(channels).map(<[f32]>::to_vec).collect()
}

fn loudest(rows: &[Vec<f32>]) -> Vec<f32> {
    (0..rows[0].len()).map(|at| rows.iter().fold(0.0f32, |most, row| most.max(row[at].abs()))).collect()
}

const HEADINGS: [i32; 6] = [0, 700, 1024, 2048, 3072, 4000];

#[test]
fn every_speaker_has_its_place() {
    // Ahead: the middle one. To the sides, and behind.
    let places = [([0.0, 1000.0], vec![2]), ([1000.0, 0.0], vec![7]), ([-1000.0, 0.0], vec![6]), ([500.0, -866.0], vec![5]), ([-500.0, -866.0], vec![4]), ([0.0, -1000.0], vec![4, 5]), ([500.0, 866.0], vec![1]), ([-500.0, 866.0], vec![0])];
    for heading in HEADINGS {
        for (place, speakers) in &places {
            let loud = loudest(&heard(Output::MemoryAround(Layout::Surround71), 8, heading, *place));
            for (speaker, loud) in loud.iter().enumerate() {
                assert_eq!(*loud > 0.1, speakers.contains(&speaker), "heading {heading}, {place:?}, speaker {speaker}: {loud}");
            }
        }
    }
}

#[test]
fn two_speakers_invert_what_is_behind() {
    for heading in HEADINGS {
        for (place, is_behind) in [([0.0, 1000.0], false), ([30.0, 900.0], false), ([300.0, -900.0], true), ([-900.0, -100.0], true), ([0.0, -900.0], true)] {
            let rows = heard(Output::MemoryAround(Layout::Stereo), 2, heading, place);
            let (alike, against) = rows.iter().fold((0.0f32, 0.0f32), |(alike, against), row| (alike.max((row[0] - row[1]).abs()), against.max((row[0] + row[1]).abs())));
            assert_eq!(against < 1e-6, is_behind, "heading {heading}, {place:?}: {alike} {against}");
            assert!(loudest(&rows)[0] > 0.1);
        }
    }
}

/// Whatever the speakers, a sound has the power it has in stereo: then it keeps its distance to the music, which has two in all of them.
#[test]
fn no_speakers_change_the_mix() {
    let power = |rows: Vec<Vec<f32>>| rows[1000..].iter().flatten().map(|v| f64::from(v * v)).sum::<f64>();
    for place in [[0.0, 900.0], [50.0, 900.0], [400.0, 800.0], [-900.0, 0.0], [-600.0, -600.0], [0.0, -900.0]] {
        let stereo = power(heard(Output::Memory, 2, 700, place));
        for (layout, channels) in [(Layout::Stereo, 2), (Layout::Surround51, 6), (Layout::Surround71, 8)] {
            let here = power(heard(Output::MemoryAround(layout), channels, 700, place));
            // With two speakers what is behind plays on both, wherever it is.
            let is_louder = layout == Layout::Stereo && place[1] <= 0.0;
            let decibels = 10.0 * (here / stereo).log10();
            assert!((-0.2..if is_louder { 3.2 } else { 0.2 }).contains(&decibels), "{layout:?} {place:?}: {decibels}");
        }
    }
}

/// The usual output knows nothing of all this.
#[test]
fn stereo_stays_as_it_was() {
    for heading in HEADINGS {
        let (behind, ahead) = (heard(Output::Memory, 2, heading, [0.0, -900.0]), heard(Output::Memory, 2, heading, [0.0, 900.0]));
        let near = |a: &[Vec<f32>], b: &[Vec<f32>]| a.iter().zip(b).all(|(a, b)| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.03));
        assert!(near(&behind, &ahead) && loudest(&behind)[1] > 0.1, "heading {heading}");
    }
}
