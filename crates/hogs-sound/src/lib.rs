//! What is heard: the sounds of the battle, speech and music.
//!
//! [`Sound`] hears the wishes of the battle. The order in every step is that of the game: [`Sound::step`] first, then the step of
//! the battle, then [`Sound::hear`] for each of its wishes. For every picture there is [`Sound::play_on`].
//!
//! What the battle asks back, who speaks and which thing makes a sound, is counted in steps and never taken from the device.
//! So it is the same with and without one, and the same again when a battle is repeated.

mod effects;
mod level;
mod music;
mod player;
mod speech;
mod track;
mod wave;

use hogs_formats::sounds::read_sound_list;
use hogs_formats::Files;
use hogs_sim::pig::Pig;
use hogs_sim::thing::Kind;
use hogs_sim::world::{ThingId, Wish, World};

use effects::{Clip, Effects, Hearing, Lasts, Order, Origin};
pub use effects::{Heard, Note, NOT_HEARD};
pub use level::Tone;
use level::{frequency, loudness, side, Listener, Volumes};
pub use music::Manner;
pub use player::Group;
pub use retro_audio::Layout;
use music::{Loudness, Music, StepsBack};
use player::{Live, Player};
use speech::{About, Speaker, Speech};
use wave::Wave;

/// Where the sound goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Device,
    /// Everything is mixed as for a device of 44,100 pictures of the sound in a second, and [`Sound::samples`] gives it back.
    Memory,
    /// All speakers of the device: what comes from a place is heard from there, also from behind. With two speakers what is behind plays
    /// on both, with one side inverted, which a decoder for that sends to the rear.
    Around,
    /// The same, given back as with [`Output::Memory`] for these speakers.
    MemoryAround(Layout),
    /// Everything is counted and nothing is heard: for tests, and for runs that must be silent.
    None,
}

/// How many samples a sound file of the game has.
pub fn length_of(file: &[u8]) -> Result<usize, String> {
    wave::Wave::read(file).map(|wave| wave.frames()).map_err(|e| e.to_string())
}

/// The sound of a film, from its first sample on, as long as this lives.
pub struct FilmSound {
    player: Player,
    live: Live,
    rate: u32,
}

impl FilmSound {
    /// Samples of 16 bits, left and right in turn if there are two channels. `volume` is out of 100.
    ///
    /// A device that can not be opened leaves the film without sound.
    pub fn play(samples: &[i16], channels: usize, rate: u32, volume: i16, output: Output) -> FilmSound {
        let mut player = open_player(output).unwrap_or_default();
        let bytes: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        let loaded = player.load(&Wave { channels, rate, bits: 16, samples: &bytes });
        let loudness = level::loudness(volume, Volumes { all: 100, kind: 100 });
        let live = player.start(Group::Effects, &loaded, Tone { loudness, side: 0, frequency: rate }, None, false);
        FilmSound { player, live, rate }
    }

    /// For every picture of the screen. Gives back how far the sound has come, in seconds, as long as there is any: a sound card has
    /// a clock of its own, and the film has to go by it.
    pub fn play_on(&mut self) -> Option<f64> {
        self.player.read_on();
        self.player.seconds(self.live, self.rate)
    }
}

pub struct Sound<'f> {
    files: &'f dyn Files,
    player: Player,
    effects: Effects,
    speech: Option<Speech>,
    music: Music,
    steps_back: StepsBack,
    /// As the battle last had them.
    volumes: [i16; 2],
    /// With other PCs: the volumes of this one, and those the battle had last, which are the same everywhere.
    own: Option<([i16; 2], Option<[i16; 2]>)>,
    /// Whoever turns them in the pause sits here.
    pub is_turned_here: bool,
    troubles: Vec<String>,
    /// By a pause of the battle.
    is_held: bool,
}

/// Sounds with a meaning of their own here.
mod number {
    pub const MOTOR: i32 = 11;
    pub const ALARM: i32 = 0x5f;
}

/// How loud speech is among the other sounds. Nothing in the game changes it.
const SPEECH: i16 = 100;

impl<'f> Sound<'f> {
    /// For a battle in this kind of land: at night other sounds are around.
    ///
    /// If there is no device, or it cannot be opened, the battle goes on without: [`Sound::take_troubles`] tells why.
    pub fn open(files: &'f dyn Files, landscape: i32, output: Output) -> Result<Sound<'f>, String> {
        const NIGHTS: [i32; 4] = [2, 3, 4, 8];
        let list = if NIGHTS.contains(&landscape) { "audio/sfxnight.srl" } else { "audio/sfxday.srl" };
        Self::open_list(files, list, output)
    }

    /// With the sounds of any list.
    pub fn open_list(files: &'f dyn Files, list: &str, output: Output) -> Result<Sound<'f>, String> {
        let mut troubles = Vec::new();
        let player = open_player(output).unwrap_or_else(|what| {
            troubles.push(format!("no sound: {what}"));
            Player::silent()
        });
        let names = read_sound_list(&files.read(list)?).map_err(|e| format!("{list}: {e}"))?;
        let clips = names.iter().map(|name| read_clip(files, &name.to_ascii_lowercase(), &player)).collect::<Result<_, _>>()?;
        Ok(Sound {
            files,
            player,
            effects: Effects::new(clips),
            speech: None,
            is_held: false,
            music: Music::default(),
            steps_back: StepsBack::default(),
            volumes: [100; 2],
            own: None,
            is_turned_here: false,
            troubles,
        })
    }

    /// Of everything, and of the effects alone, 0 to 100: for the menus. A battle brings its own.
    /// From now on the volumes of the battle do not count here, only how somebody at this PC turns them.
    pub fn keep_own(&mut self, volumes: [i16; 2]) {
        self.own = Some((volumes, None));
        self.is_turned_here = true;
        self.set_volumes(volumes);
    }

    fn follow_volumes(&mut self, world: &World) {
        const MOST: i16 = 100;
        let battle = world.stage.volumes;
        self.volumes = match &mut self.own {
            None => battle,
            Some((own, before)) => {
                let before = before.replace(battle).unwrap_or(battle);
                let by = [0, 1].map(|i| battle[i] - before[i]);
                if self.is_turned_here {
                    *own = [0, 1].map(|i| (own[i] + by[i]).clamp(0, MOST));
                }
                *own
            }
        };
    }

    pub fn set_volumes(&mut self, volumes: [i16; 2]) {
        self.volumes = volumes;
        self.music.set_volume(volumes[0], &mut self.player);
    }

    /// A sound of a menu, where there is no battle around it.
    pub fn click(&mut self, number: i32, volume: i16) {
        let listener = Listener { place: [0; 3], heading: 0 };
        let hearing = Hearing { listener, volumes: self.effect_volumes(), speech: false };
        // Those that are over make room.
        self.effects.step(&hearing, &|_| None, &mut self.player);
        let order = Order { number, volume, pitch: 100, sort: 0, lasts: Lasts::Once, from: Origin::Side(0) };
        self.effects.start(order, &hearing, &mut self.player);
    }

    /// One step of the battle has gone by. Before the battle takes its next one.
    pub fn step(&mut self, world: &World) {
        self.follow_volumes(world);
        let hearing = self.hearing(world);
        let place = |thing| place_of(world, thing);
        self.effects.step(&hearing, &place, &mut self.player);
        self.step_speech(&hearing.listener, &place);
        let speaks = self.speech.as_ref().is_some_and(|speech| !speech.is_held);
        self.steps_back.step(speaks, &mut self.player);
    }

    /// Sounds go to the device, and music is read ahead. For every picture.
    pub fn play_on(&mut self) {
        self.player.read_on();
        self.troubles.extend(self.music.go_on(self.volumes[0], self.files, &mut self.player));
    }

    /// Does what the battle wants to be heard. Everything else is left to others.
    pub fn hear(&mut self, wish: &Wish, world: &World) {
        self.follow_volumes(world);
        let once = |number, volume, pitch, sort, from| Order { number, volume, pitch, sort, lasts: Lasts::Once, from };
        match *wish {
            Wish::Sound { number, volume, pan, pitch, place, sort } => {
                let from = place.map_or(Origin::Side(pan), Origin::Place);
                self.start(once(number, volume, pitch.into(), sort, from), world);
            }
            Wish::SoundFrom { number, volume, pitch, thing } => {
                if let Some(place) = place_of(world, thing) {
                    self.start(once(number, volume, pitch.into(), 0, Origin::Thing(thing, place)), world);
                }
            }
            Wish::SoundOf { number, volume, pitch, thing } => {
                if let Some(place) = place_of(world, thing) {
                    let lasts = if number == number::MOTOR { Lasts::Motor } else { Lasts::Endless };
                    self.start(Order { number, volume, pitch: pitch.into(), sort: 0, lasts, from: Origin::Thing(thing, place) }, world);
                }
            }
            Wish::EndSound(sound) => self.effects.end(sound, &mut self.player),
            Wish::TuneSound { sound, volume, pitch } => {
                if let Some(volume) = volume {
                    let hearing = self.hearing(world);
                    self.effects.set_volume(sound, volume as i16, &hearing, &mut self.player);
                }
                if let Some(pitch) = pitch {
                    self.effects.set_pitch(sound, pitch, &mut self.player);
                }
            }
            Wish::Word { pig, number, volume } => self.let_pig_speak(world, pig, About::Health, number, volume),
            Wish::Shout { pig, number } => self.let_pig_speak(world, pig, About::Attack, number, 100),
            Wish::Farewell { pig, number } => self.let_pig_speak(world, pig, About::Farewell, number, 100),
            Wish::Speech { number } => self.speak(world, Speaker::Sergeant, &speech::line_of_sergeant(number), 100),
            Wish::Comment { about, number } => {
                self.speak(world, Speaker::Commentator, &speech::line_of_commentator(about, number), 100);
            }
            Wish::Hurry(number) => {
                const HURRY: i32 = 12;
                self.speak(world, Speaker::Commentator, &speech::line_of_commentator(HURRY, number), 100);
            }
            Wish::EndSpeech => self.end_speech(),
            Wish::Brag(number) => self.play_piece(number),
            Wish::Music { first, then, .. } => self.play_music(first, then, 100),
            Wish::SetVolume { .. } => self.music.set_volume_in_battle(self.volumes[0], &mut self.player),
            Wish::HoldSounds(on) => {
                self.is_held = on;
                self.hold(on);
            }
            _ => {}
        }
    }

    /// The pig that speaks, until it has said what it had to say.
    pub fn speaking_pig(&self) -> Option<ThingId> {
        match self.speech.as_ref()?.speaker {
            Speaker::Pig(id) => Some(id),
            _ => None,
        }
    }

    /// Who speaks, by the numbers of [`hogs_sim::world::Battle::voice`]: 0 nobody, 1 a pig, 2 the sergeant, 3 the commentator.
    pub fn voice(&self) -> i32 {
        self.speech.as_ref().map_or(0, |speech| speech.speaker.voice())
    }

    /// Begins the sound of the last seconds of a turn and gives its number, or [`NOT_HEARD`].
    pub fn alarm(&mut self, volume: i32, pitch: i32) -> i32 {
        const SIDE: i16 = 50;
        // The pitch is handed on as a byte.
        let order = Order { number: number::ALARM, volume: volume as i16, pitch: pitch & 0xff, sort: 2, lasts: Lasts::Endless, from: Origin::Side(SIDE) };
        let hearing = Hearing { listener: Listener::default(), volumes: self.effect_volumes(), speech: self.speech.is_some() };
        self.effects.start(order, &hearing, &mut self.player)
    }

    /// What is heard next, left and right in turn and then the other speakers: only with [`Output::Memory`] or
    /// [`Output::MemoryAround`].
    pub fn samples(&mut self, frames: usize) -> Vec<f32> {
        self.player.samples(frames)
    }

    /// For measuring: only one group, or all, and how much of the sum is left. 1.0 is all of it.
    pub fn hear_only(&mut self, group: Option<Group>, level: f32) {
        self.player.hear_only(group);
        self.player.set_level_of_all(level);
    }

    /// What every voice plays, for comparisons.
    pub fn voices(&self) -> Vec<Option<Heard>> {
        self.effects.voices()
    }

    /// How loud the line that is spoken was ordered, how it is heard, and whether it waits in a pause.
    pub fn line(&self) -> Option<(i16, Tone, bool)> {
        self.speech.as_ref().map(|speech| (speech.volume, speech.tone, speech.is_held))
    }

    pub fn ordered_music(&self) -> (Vec<i32>, i16) {
        self.music.ordered()
    }

    /// Things that have begun or ended a sound since the last question, in order. The battle keeps the last number for each.
    pub fn take_notes(&mut self) -> Vec<Note> {
        self.effects.take_notes()
    }

    /// What went wrong, for the player to read.
    pub fn take_troubles(&mut self) -> Vec<String> {
        std::mem::take(&mut self.troubles)
    }

    /// The theme, as the menus have it.
    pub fn play_theme(&mut self) {
        self.play_music(2, 3, 60);
    }

    /// Whether music is played or about to be. The menus begin the theme again when it is over.
    pub fn has_music(&self) -> bool {
        self.music.is_playing()
    }

    /// Everything but the music from the middle. What is heard already goes there when it changes, as in the original.
    pub fn set_mono(&mut self, on: bool) {
        self.player.is_mono = on;
    }

    /// What an order for music means and what becomes of its volume, and whether it is softer while somebody speaks.
    pub fn set_music(&mut self, manner: Manner, is_softer_under_speech: bool) {
        self.music.manner = manner;
        self.steps_back.is_wanted = is_softer_under_speech;
        self.music.set_volume(self.volumes[0], &mut self.player);
    }

    /// The battle is over: sounds and speech end, music goes on.
    pub fn end_battle(&mut self) {
        self.effects.end_all(&mut self.player);
        self.end_speech();
    }

    fn effect_volumes(&self) -> Volumes {
        let [all, kind] = self.volumes;
        Volumes { all, kind }
    }

    fn hearing(&self, world: &World) -> Hearing {
        let listener = Listener { place: world.camera.place, heading: world.camera.heading };
        Hearing { listener, volumes: self.effect_volumes(), speech: self.speech.is_some() }
    }

    fn start(&mut self, order: Order, world: &World) {
        let hearing = self.hearing(world);
        self.effects.start(order, &hearing, &mut self.player);
    }

    /// The battle stands still, and so does all sound, until it goes on. In a pause it was silent already.
    pub fn stand_still(&mut self, on: bool) {
        if !self.is_held {
            self.hold(on);
        }
    }

    fn hold(&mut self, on: bool) {
        let volumes = self.effect_volumes();
        if on {
            self.effects.hold(volumes, &mut self.player);
        } else {
            self.effects.let_go(volumes, &mut self.player);
        }
        if let Some(speech) = &mut self.speech {
            speech.is_held = on;
            self.player.hold(speech.live, on);
        }
        self.music.hold(on, &mut self.player);
    }

    /// Pigs are silent while the sergeant or the commentator speaks, but one of them interrupts another.
    fn let_pig_speak(&mut self, world: &World, id: ThingId, about: About, number: i32, volume: i16) {
        if !world.battle.has_speech || self.voice() > Speaker::Pig(id).voice() {
            return;
        }
        let Some((pig, health)) = pig_of(world, id) else { return };
        match speech::line_of_pig(pig, health, about, number) {
            Some(line) => self.speak(world, Speaker::Pig(id), &line, volume),
            // A nation without words of its own.
            None => self.end_speech(),
        }
    }

    /// Whoever spoke before is interrupted, also if there is no file with the new line.
    fn speak(&mut self, world: &World, speaker: Speaker, line: &str, volume: i16) {
        if !world.battle.has_speech {
            return;
        }
        self.end_speech();
        let Ok(bytes) = self.files.read(line) else { return };
        let wave = match Wave::read(&bytes) {
            Ok(wave) => wave,
            Err(what) => return self.troubles.push(format!("{line}: {what}")),
        };
        let ((heard, pan), from) = match speaker {
            Speaker::Pig(id) => {
                let listener = self.hearing(world).listener;
                place_of(world, id).map_or(((0, 0), None), |place| (listener.hear_first(place, volume), Some(listener.direction_of(place))))
            }
            Speaker::Sergeant | Speaker::Commentator => ((volume, 0), None),
        };
        let tone = Tone { loudness: loudness(heard, self.speech_volumes()), side: side(pan), frequency: frequency(wave.rate, 100) };
        let samples = self.player.load(&wave);
        let live = self.player.start(Group::Speech, &samples, tone, from, false);
        let steps_left = speech::steps(wave.frames(), wave.rate);
        self.speech = Some(Speech { speaker, volume, tone, from, live, is_held: false, steps_left });
    }

    fn speech_volumes(&self) -> Volumes {
        Volumes { all: self.volumes[0], kind: SPEECH }
    }

    /// A pig that speaks is heard from where it is, and falls silent when it is gone.
    fn step_speech(&mut self, listener: &Listener, place: &dyn Fn(ThingId) -> Option<[i16; 3]>) {
        let volumes = self.speech_volumes();
        let Some(speech) = &mut self.speech else { return };
        if !speech.is_held {
            speech.steps_left -= 1;
            if speech.steps_left == 0 {
                self.speech = None;
                return;
            }
        }
        let Speaker::Pig(id) = speech.speaker else { return };
        let Some(place) = place(id) else { return self.end_speech() };
        let (heard, pan) = listener.hear(place, speech.volume);
        let tone = Tone { loudness: loudness(heard, volumes), side: side(pan), ..speech.tone };
        if tone != speech.tone {
            speech.tone = tone;
            self.player.tune(speech.live, tone, speech.from);
        }
        let from = Some(listener.direction_of(place));
        if from != speech.from {
            speech.from = from;
            self.player.turn(speech.live, from);
        }
    }

    fn end_speech(&mut self) {
        if let Some(speech) = self.speech.take() {
            self.player.stop(speech.live);
        }
    }

    /// One of the short pieces: four for each nation, then what is played at the beginning, and one for the end.
    fn play_piece(&mut self, number: i32) {
        const FIRST_TRACK: i32 = 3;
        const LAST: i32 = 0x1d;
        const WELL_DONE: i32 = 0x1c;
        let first = number.min(LAST) + FIRST_TRACK;
        self.play_music(first, first + 1, if number == WELL_DONE { 80 } else { 70 });
    }

    fn play_music(&mut self, first: i32, then: i32, piece: i16) {
        self.music.play(first, then, Loudness { piece, all: self.volumes[0] }, &mut self.player);
    }
}

/// Every file that can be asked for in the middle of this battle, in the order in which it is good to have it: speech and music. The sounds of the battle
/// are read before it begins.
pub fn files_of_battle(world: &World) -> Vec<String> {
    let [first, others] = speech::files_of(world);
    first.into_iter().chain(music::files()).chain(others).collect()
}

fn open_player(output: Output) -> Result<Player, String> {
    const RATE: u32 = 44_100;
    match output {
        Output::None => Ok(Player::silent()),
        Output::Memory => Player::to_memory(RATE),
        Output::MemoryAround(layout) => Player::around_to_memory(RATE, layout),
        Output::Around => Player::open_around(),
        Output::Device => Player::open(),
    }
}

fn read_clip(files: &dyn Files, name: &str, player: &Player) -> Result<Clip, String> {
    let bytes = files.read(name)?;
    let wave = Wave::read(&bytes).map_err(|e| format!("{name}: {e}"))?;
    Ok(Clip { frames: wave.frames(), rate: wave.rate, samples: player.load(&wave) })
}

fn place_of(world: &World, thing: ThingId) -> Option<[i16; 3]> {
    world.exists(thing).then(|| world.thing(thing).place())
}

fn pig_of(world: &World, id: ThingId) -> Option<(&Pig, i32)> {
    if !world.exists(id) {
        return None;
    }
    let thing = world.thing(id);
    match &thing.kind {
        Kind::Pig(pig) => Some((pig, thing.health)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hogs_sim::body::{Body, Shape};
    use hogs_sim::ground::{Ground, Tile, SIDE};
    use hogs_sim::thing::Thing;

    /// Two sounds, and every line of speech is a second long. What the pigs of one nation say is missing.
    struct Disc;

    impl Files for Disc {
        fn read(&self, name: &str) -> Result<Vec<u8>, String> {
            const RATE: usize = 1000;
            match name {
                "audio/sfxday.srl" => Ok(b"2 0 0 A 0 A\\ONE.wav 1 A\\TWO.wav".to_vec()),
                "a/one.wav" | "a/two.wav" => Ok(wave::silent_file(RATE as u32, 400)),
                _ if name.starts_with("speech/") && !name.contains("fr") => Ok(wave::silent_file(RATE as u32, RATE)),
                _ => Err(format!("{name} is not there")),
            }
        }
    }

    /// The same, but one hears something: a tone of half the loudness.
    struct Loud;

    impl Files for Loud {
        fn read(&self, name: &str) -> Result<Vec<u8>, String> {
            let mut bytes = Disc.read(name)?;
            if name.ends_with(".wav") {
                let head = bytes.windows(4).position(|part| part == b"data").unwrap() + 8;
                bytes[head..].iter_mut().enumerate().for_each(|(i, byte)| *byte = if i / 8 % 2 == 0 { 0x40 } else { 0xc0 });
            }
            Ok(bytes)
        }
    }

    fn battle() -> (World, [ThingId; 2]) {
        let mut world = World::new(Ground { heights: vec![0; SIDE * SIDE], tiles: vec![Tile::default(); SIDE * SIDE] });
        world.battle.has_speech = true;
        let pigs = [0, 2].map(|voice| {
            let pig = Pig { voice, ..Pig::default() };
            let mut thing = Thing::new(0, Kind::Pig(pig), Body::stiff(60.0, Shape::Ball { radius: 100.0 }));
            thing.health = 100 << 7;
            world.add(thing)
        });
        (world, pigs)
    }

    fn sound() -> Sound<'static> {
        Sound::open(&Disc, 0, Output::None).unwrap()
    }

    fn word(pig: ThingId) -> Wish {
        Wish::Word { pig, number: 1, volume: 100 }
    }

    /// A line of a second: over at the fifth look, noticed at the sixth.
    const LINE: usize = 30;

    #[test]
    fn mono_comes_from_the_middle() {
        let heard = |is_mono| {
            let files = Loud;
            let mut sound = Sound::open(&files, 0, Output::Memory).unwrap();
            sound.set_mono(is_mono);
            let (world, _) = battle();
            sound.hear(&Wish::Sound { number: 0, volume: 100, pan: 100, pitch: 100, place: None, sort: 0 }, &world);
            let samples = sound.samples(2000);
            [0, 1].map(|side| samples.iter().skip(side).step_by(2).fold(0.0f32, |most, &sample| most.max(sample.abs())))
        };
        let ([left, right], [middle_left, middle_right]) = (heard(false), heard(true));
        assert!(left < 0.001 && right > 0.1, "{left} {right}");
        assert!(middle_left > 0.1 && middle_left == middle_right);
    }

    #[test]
    fn a_pig_speaks_and_falls_silent() {
        let (world, [pig, _]) = battle();
        let mut sound = sound();
        assert_eq!((sound.voice(), sound.speaking_pig()), (0, None));
        sound.hear(&word(pig), &world);
        assert_eq!((sound.voice(), sound.speaking_pig()), (1, Some(pig)));
        for _ in 1..LINE {
            sound.step(&world);
        }
        assert_eq!(sound.speaking_pig(), Some(pig));
        sound.step(&world);
        assert_eq!((sound.voice(), sound.speaking_pig()), (0, None));
    }

    #[test]
    fn who_interrupts_whom() {
        let (world, [pig, french]) = battle();
        let mut sound = sound();
        sound.hear(&word(pig), &world);
        sound.hear(&word(french), &world);
        assert_eq!(sound.voice(), 0, "interrupted, although the other one's words are missing");
        for (wish, voice) in [
            (Wish::Speech { number: 1 }, 2),
            (word(pig), 2),
            (Wish::Comment { about: 5, number: 1 }, 3),
            (Wish::Shout { pig, number: 1 }, 3),
            (Wish::Hurry(1), 3),
            (Wish::EndSpeech, 0),
            (Wish::Farewell { pig, number: 1 }, 1),
        ] {
            sound.hear(&wish, &world);
            assert_eq!(sound.voice(), voice, "{wish:?}");
        }
    }

    #[test]
    fn speech_waits_in_a_pause() {
        let (mut world, [pig, _]) = battle();
        let mut sound = sound();
        sound.hear(&word(pig), &world);
        sound.hear(&Wish::HoldSounds(true), &world);
        for _ in 0..2 * LINE {
            sound.step(&world);
        }
        assert_eq!(sound.voice(), 1);
        sound.hear(&Wish::HoldSounds(false), &world);
        for _ in 0..LINE {
            sound.step(&world);
        }
        assert_eq!(sound.voice(), 0);
        world.battle.has_speech = false;
        sound.hear(&word(pig), &world);
        assert_eq!(sound.voice(), 0);
    }

    #[test]
    fn a_pig_that_is_gone_says_nothing() {
        let (mut world, [pig, _]) = battle();
        let mut sound = sound();
        sound.hear(&word(pig), &world);
        world.remove(pig);
        sound.step(&world);
        assert_eq!(sound.voice(), 0);
    }

    #[test]
    fn numbers_of_sounds() {
        let (world, [pig, _]) = battle();
        let mut sound = sound();
        assert_eq!(sound.alarm(50, 100), NOT_HEARD, "this list has no such sound");
        sound.hear(&Wish::SoundFrom { number: 1, volume: 100, pitch: 100, thing: pig }, &world);
        assert_eq!(sound.take_notes(), [Note { thing: pig, sound: Some(0) }]);
        for _ in 0..10 {
            sound.step(&world);
        }
        assert_eq!(sound.take_notes(), [Note { thing: pig, sound: None }]);
        assert!(sound.take_troubles().is_empty());
    }
}
