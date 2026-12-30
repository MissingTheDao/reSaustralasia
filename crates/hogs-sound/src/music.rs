//! Music: tracks 2 to 32 of the game's disc, which the game has as files now. Track 2 is the theme, the others are short pieces
//! for what happens in a battle. Nothing in a battle depends on them, so they follow the clock of the loudspeakers.

use std::collections::VecDeque;
use std::ops::RangeInclusive;

use hogs_formats::Files;
use hogs_sim::battle_step::STEP_TIME;
use retro_audio::Volume;

use crate::level::{loudness, Volumes, NOTHING};
use crate::player::{Group, Live, Player};
use crate::track::Track;

const TRACKS: RangeInclusive<i32> = 2..=32;

/// The game orders "from track 2 to track 3". What that means depends on what plays it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Manner {
    /// As the version with files does it: both tracks, one after the other, and on through a pause. The volumes are plain parts of the
    /// whole (measured: 0.56 for a piece of 70 at 80, 0.60 for the theme), while speech and sounds follow a curve.
    #[default]
    Files,
    /// As it was meant for a disc: only up to the beginning of the second track but always one, with the volumes of the game, and not
    /// in a pause.
    Meant,
}

/// How loud a piece is ordered, and how loud everything is, out of 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Loudness {
    pub piece: i16,
    pub all: i16,
}

pub struct Music {
    pub manner: Manner,
    waiting: VecDeque<i32>,
    playing: Live,
    piece: i16,
    is_held: bool,
}

impl Default for Music {
    fn default() -> Self {
        Music { manner: Manner::default(), waiting: VecDeque::new(), playing: None, piece: 100, is_held: false }
    }
}

fn file_of(track: i32) -> String {
    format!("music/track{track:02}.ogg")
}

pub fn files() -> impl Iterator<Item = String> {
    TRACKS.map(file_of)
}

/// The tracks an order means.
fn tracks(manner: Manner, first: i32, then: i32) -> VecDeque<i32> {
    if !TRACKS.contains(&first) || !TRACKS.contains(&then) {
        return VecDeque::new();
    }
    match manner {
        Manner::Files => (first..=then.max(first)).collect(),
        Manner::Meant => (first..then.max(first + 1)).collect(),
    }
}

impl Music {
    /// The tracks still to come, and how loud they are ordered.
    pub fn ordered(&self) -> (Vec<i32>, i16) {
        (self.waiting.iter().copied().collect(), self.piece)
    }

    /// Whatever is played ends, also when the new tracks do not exist.
    pub fn play(&mut self, first: i32, then: i32, loudness: Loudness, player: &mut Player) {
        self.end(player);
        self.waiting = tracks(self.manner, first, then);
        self.piece = loudness.piece;
    }

    /// For every picture: when a track is over the next one begins. Gives back what went wrong with a file.
    pub fn go_on(&mut self, all: i16, files: &dyn Files, player: &mut Player) -> Option<String> {
        if player.is_silent() || self.is_held || player.is_playing(self.playing) {
            return None;
        }
        self.playing = None;
        let number = self.waiting.pop_front()?;
        let name = file_of(number);
        let track = files.read(&name).and_then(Track::open);
        match track {
            Ok(track) => {
                let (channels, rate) = (track.channels, track.rate);
                self.playing = player.start_stream(track, channels, rate, self.loudness(all));
                None
            }
            Err(what) => Some(format!("{name}: {what}")),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing.is_some() || !self.waiting.is_empty()
    }

    /// The menus' slider. In the version with files it forgets how loud the piece was ordered.
    pub fn set_volume(&mut self, all: i16, player: &mut Player) {
        if self.manner == Manner::Files {
            self.piece = 100;
        }
        player.set_loudness(self.playing, self.loudness(all));
    }

    /// The slider of the pause. In the version with files only the next piece hears of it.
    pub fn set_volume_in_battle(&mut self, all: i16, player: &mut Player) {
        if self.manner == Manner::Files {
            return;
        }
        player.set_loudness(self.playing, self.loudness(all));
    }

    pub fn hold(&mut self, on: bool, player: &mut Player) {
        if self.manner == Manner::Meant {
            self.is_held = on;
            player.hold(self.playing, on);
        }
    }

    pub fn end(&mut self, player: &mut Player) {
        self.waiting.clear();
        self.is_held = false;
        player.stop(self.playing.take());
    }

    fn loudness(&self, all: i16) -> Volume {
        let part = |volume: i16| f32::from(volume.clamp(0, 100)) / 100.0;
        Volume::linear(match self.manner {
            Manner::Files => part((i32::from(self.piece) * i32::from(all) / 100) as i16),
            // One volume for everything has to do the same to everything, or speech is lost in the music when it is turned down.
            Manner::Meant => part(self.piece) * of_all(all),
        })
    }
}

fn of_all(volume: i16) -> f32 {
    let loudness = loudness(volume, Volumes { all: 100, kind: 100 });
    if loudness <= -NOTHING { 0.0 } else { Volume::millibels(loudness).as_linear() }
}

/// Music steps back while somebody speaks, softly, and comes back when nobody has spoken for a moment.
#[derive(Debug, Default)]
pub struct StepsBack {
    pub is_wanted: bool,
    /// Decibels.
    down: f32,
    /// Seconds until it may come back.
    stays: f32,
}

impl StepsBack {
    const DEPTH: f32 = 10.0;
    /// Seconds for the whole way.
    const DOWN: f32 = 0.2;
    const UP: f32 = 1.0;
    /// Between two sentences it does not come back.
    const HOLD: f32 = 0.5;

    /// For every step of the battle.
    pub fn step(&mut self, speaks: bool, player: &mut Player) {
        const STEP: f32 = STEP_TIME as f32 / 1000.0;
        self.stays = if speaks { Self::HOLD } else { self.stays - STEP };
        let way = if self.is_wanted && self.stays > 0.0 { STEP / Self::DOWN } else { -STEP / Self::UP };
        let down = (self.down + way * Self::DEPTH).clamp(0.0, Self::DEPTH);
        if down != self.down {
            self.down = down;
            player.set_level(Group::Music, 10f32.powf(-down / 20.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_played() {
        assert_eq!(tracks(Manner::Files, 2, 3), [2, 3]);
        assert_eq!(tracks(Manner::Files, 2, 2), [2]);
        assert_eq!(tracks(Manner::Meant, 2, 3), [2]);
        assert_eq!(tracks(Manner::Meant, 2, 2), [2]);
        assert!(tracks(Manner::Files, 32, 33).is_empty(), "nothing is played if one of them is missing");
    }

    #[test]
    fn it_follows_the_volume_of_everything() {
        let loudness = |manner, piece, all| Music { manner, piece, ..Music::default() }.loudness(all).as_linear();
        assert_eq!([(70, 80), (60, 100), (100, 80), (70, 0)].map(|(piece, all)| loudness(Manner::Files, piece, all)), [0.56, 0.6, 0.8, 0.0]);
        assert_eq!((loudness(Manner::Meant, 70, 100), loudness(Manner::Meant, 100, 5)), (0.7, 0.0));
        // 20 points less are 7 decibels, as for speech.
        assert!((20.0 * loudness(Manner::Meant, 100, 80).log10() + 7.0).abs() < 0.01);
    }

    #[test]
    fn it_steps_back_for_speech() {
        let mut back = StepsBack { is_wanted: true, ..StepsBack::default() };
        let mut after = |steps: usize, speaks: bool| {
            (0..steps).for_each(|_| back.step(speaks, &mut Player::silent()));
            back.down
        };
        assert!((after(1, true) - 2.0).abs() < 0.01);
        assert_eq!((after(5, true), after(12, false)), (10.0, 10.0));
        assert!((after(14, false) - 5.0).abs() < 1.0);
        assert_eq!(after(20, false), 0.0);
    }

    #[test]
    fn a_new_piece_ends_the_old_one() {
        let (mut music, mut player) = (Music::default(), Player::silent());
        let loudness = Loudness { piece: 100, all: 100 };
        music.play(5, 6, loudness, &mut player);
        music.play(8, 9, loudness, &mut player);
        assert_eq!(music.waiting, [8, 9]);
        music.play(1, 2, loudness, &mut player);
        assert!(!music.is_playing());
    }
}
