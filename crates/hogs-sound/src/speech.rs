//! Speech: what pigs, the sergeant of the training camp and the commentator say. One of them speaks at a time. A pig that is
//! hurt or dies is only shown on when it has finished, so how long somebody speaks is counted in steps of the battle.

use hogs_sim::battle_step::STEP_TIME;
use hogs_sim::pig::Pig;
use hogs_sim::thing::Kind;
use hogs_sim::world::{ThingId, World};

use crate::level::Tone;
use crate::player::Live;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaker {
    Pig(ThingId),
    Sergeant,
    Commentator,
}

impl Speaker {
    /// The number by which the battle knows who speaks.
    pub fn voice(self) -> i32 {
        match self {
            Speaker::Pig(_) => 1,
            Speaker::Sergeant => 2,
            Speaker::Commentator => 3,
        }
    }
}

/// Somebody speaks.
pub struct Speech {
    pub speaker: Speaker,
    pub volume: i16,
    pub tone: Tone,
    /// The way to the pig that speaks, see [`crate::level::Listener::direction_of`].
    pub from: Option<i32>,
    pub live: Live,
    pub is_held: bool,
    /// Steps until the battle is told that it is over.
    pub steps_left: u32,
}

/// What a pig speaks about. For everything there are six lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    /// How it feels.
    Health,
    /// It attacks.
    Attack,
    /// It dies.
    Farewell,
}

/// The nations in the order of their numbers, by the letters in the names of the files. The makers of the game, who come last, have none.
const NATIONS: [&str; 6] = ["en", "am", "fr", "ge", "ru", "ja"];

/// The file with a line of a pig. The worse it feels, the further back in the row are its words about that.
pub fn line_of_pig(pig: &Pig, health: i32, about: About, number: i32) -> Option<String> {
    const WELL: i32 = 25 << 7;
    const WEAK: i32 = 10 << 7;
    let (mut part, mut line) = match about {
        About::Health if health > WELL => (1, number),
        About::Health if health > WEAK => (1, number + 2),
        About::Health => (1, number + 4),
        About::Attack => (2, number),
        About::Farewell => (4, number),
    };
    if line > LINES {
        (part, line) = (part + 1, line - LINES);
    }
    if part > LAST_PART {
        part = 1;
    }
    file_of_pig(pig, part, line)
}

/// The lines of a pig lie in so many parts of so many lines.
const LINES: i32 = 6;
const LAST_PART: i32 = 5;

fn file_of_pig(pig: &Pig, part: i32, line: i32) -> Option<String> {
    let speaker = u32::from(pig.speaker) + 1;
    let nation = NATIONS.get(usize::from(pig.voice))?;
    Some(format!("speech/sku1/pig{speaker:02}/{speaker:02}{nation}{part:02}{line:02}.wav"))
}

/// Every file a pig can speak from.
fn files_of_pig(pig: &Pig) -> impl Iterator<Item = String> + '_ {
    (1..=LAST_PART).flat_map(move |part| (1..=LINES).filter_map(move |line| file_of_pig(pig, part, line)))
}

/// Every file with speech this battle can need: what is heard first, the pigs or in the camp the sergeant, and then the others. Some of them may not be
/// there.
pub fn files_of(world: &World) -> [Vec<String>; 2] {
    const SERGEANT: i32 = 28;
    let mut pigs = Vec::new();
    for &id in &world.pigs {
        let Kind::Pig(pig) = &world.thing(id).kind else { continue };
        for file in files_of_pig(pig) {
            if !pigs.contains(&file) {
                pigs.push(file);
            }
        }
    }
    let sergeant = (1..=SERGEANT).map(line_of_sergeant).collect();
    let (first, second): (Vec<_>, Vec<_>) = if world.battle.training { (sergeant, pigs) } else { (pigs, sergeant) };
    [first, files_of_commentator().chain(second).collect()]
}

pub fn line_of_sergeant(number: i32) -> String {
    format!("speech/sku1/train1/tr1_en{number:02}.wav")
}

/// The commentator has something to say about so many things, counted from 0, and eight lines for each.
const LAST_ABOUT: i32 = 21;
const LINES_ABOUT: i32 = 8;

/// `about` counts from 0, the lines from 1.
pub fn line_of_commentator(about: i32, number: i32) -> String {
    let about = if about > LAST_ABOUT { 0 } else { about };
    let (about, number) = if number > LINES_ABOUT { (about + 1, number - LINES_ABOUT) } else { (about, number) };
    format!("speech/sku1/sarge/sgen{:02}{number:02}.wav", about + 1)
}

fn files_of_commentator() -> impl Iterator<Item = String> {
    (0..=LAST_ABOUT).flat_map(|about| (1..=LINES_ABOUT).map(move |number| line_of_commentator(about, number)))
}

/// Steps from the beginning of a line until the battle notices that it is over. The game looks after a line five times a second,
/// has 2.4 seconds of it ready, and needs one more look to see that nothing is left. So this is up to 0.4 seconds more than the
/// line is long.
pub fn steps(frames: usize, rate: u32) -> u32 {
    const LOOK: u32 = 200;
    const READY: u64 = 2400 / LOOK as u64;
    let looks = frames as u64 * u64::from(1000 / LOOK);
    let rate = u64::from(rate);
    // How many looks go by until nothing is left differs with whether the whole line was read at the beginning.
    let until_end = if looks < READY * rate { looks.div_ceil(rate) } else { looks / rate };
    (until_end as u32 + 1) * (LOOK / STEP_TIME)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(health: i32, about: About, number: i32) -> String {
        let pig = Pig { speaker: 0, voice: 3, ..Pig::default() };
        line_of_pig(&pig, health << 7, about, number).unwrap()
    }

    /// Whatever a pig is told to say, in whatever state it is, comes from a file that was read ahead.
    #[test]
    fn every_line_is_among_the_files() {
        for (speaker, voice) in [(0, 0), (8, 5), (3, 2)] {
            let pig = Pig { speaker, voice, ..Pig::default() };
            let files: Vec<String> = files_of_pig(&pig).collect();
            assert_eq!(files.len(), 30);
            for health in [100 << 7, 20 << 7, 1 << 7] {
                for about in [About::Health, About::Attack, About::Farewell] {
                    for number in 1..=LINES {
                        let line = line_of_pig(&pig, health, about, number).unwrap();
                        assert!(files.contains(&line), "{line}");
                    }
                }
            }
        }
        let files: Vec<String> = files_of_commentator().collect();
        assert_eq!(files.len(), 176);
        for (about, number) in [(0, 1), (12, 8), (20, 9), (21, 8), (22, 1), (99, 5)] {
            assert!(files.contains(&line_of_commentator(about, number)), "{about} {number}");
        }
        // The makers of the game have no words of their own.
        assert_eq!(files_of_pig(&Pig { voice: 6, ..Pig::default() }).count(), 0);
    }

    #[test]
    fn lines_of_pigs() {
        let healths = [100, 26, 25, 11, 10, 0].map(|health| line(health, About::Health, 1));
        assert_eq!(healths.map(|name| name[22..].to_string()), ["0101.wav", "0101.wav", "0103.wav", "0103.wav", "0105.wav", "0105.wav"]);
        assert_eq!(line(100, About::Attack, 2), "speech/sku1/pig01/01ge0202.wav");
        assert_eq!(line(0, About::Farewell, 6), "speech/sku1/pig01/01ge0406.wav");
        assert_eq!(line(0, About::Farewell, 7), "speech/sku1/pig01/01ge0501.wav");
        let lard = Pig { speaker: 8, voice: 7, ..Pig::default() };
        assert_eq!(line_of_pig(&lard, 0, About::Attack, 1), None);
    }

    #[test]
    fn lines_of_others() {
        assert_eq!(line_of_sergeant(1), "speech/sku1/train1/tr1_en01.wav");
        assert_eq!(line_of_commentator(0, 1), "speech/sku1/sarge/sgen0101.wav");
        assert_eq!(line_of_commentator(12, 9), "speech/sku1/sarge/sgen1401.wav");
        assert_eq!(line_of_commentator(22, 8), "speech/sku1/sarge/sgen0108.wav");
    }

    #[test]
    fn how_long_lines_take() {
        const RATE: u32 = 1000;
        let looks = |length| steps(length, RATE) / 5;
        // Short ones are over at the next look, and it is noticed at the one after.
        assert_eq!([1, 200, 201, 2399].map(looks), [2, 2, 3, 13]);
        assert_eq!([2400, 2599, 2600, 5000].map(looks), [13, 13, 14, 26]);
    }

    #[test]
    fn numbers_of_speakers() {
        assert_eq!([Speaker::Pig(ThingId(1)), Speaker::Sergeant, Speaker::Commentator].map(Speaker::voice), [1, 2, 3]);
    }
}
