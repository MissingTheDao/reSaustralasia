//! The way to the loudspeakers. Without a device everything goes on as with one, only that nothing is heard: how long a sound
//! lasts is never asked here but counted in steps of the battle.

use std::sync::Arc;

use retro_audio::backend::{AudioOutput, OfflineOutput, Sdl3Output};
use retro_audio::pan::ds_pan_from_millibels;
use retro_audio::{BusId, BusParams, Channels, Engine, EngineConfig, Layout, PanLaw, SampleFormat, SoundBuffer, StreamSource, VoiceId, VoiceParams, Volume};

use crate::level::{Tone, NOTHING};
use crate::wave::Wave;

/// A sound as the device wants it. There is none without a device.
pub type Samples = Option<Arc<SoundBuffer>>;
/// A sound that is on its way to the loudspeakers.
pub type Live = Option<VoiceId>;

/// What is mixed together before everything is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Effects,
    Speech,
    Music,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Effects, Group::Speech, Group::Music];

    fn bus(self) -> BusId {
        1 + self as BusId
    }
}

#[derive(Default)]
pub struct Player {
    device: Option<Device>,
    /// Of the groups only this one is heard.
    only: Option<Group>,
    /// Every sound and every line comes from the middle.
    pub is_mono: bool,
    /// What comes from a place is heard from there, also from behind: by the speakers there are, or by two the way the game for the
    /// PlayStation does it, with one side inverted for what is behind.
    has_directions: bool,
}

struct Device {
    engine: Engine,
    way: Way,
}

enum Way {
    /// Pulls the sound as long as it is there.
    #[expect(dead_code, reason = "it only has to live")]
    Loudspeakers(Sdl3Output),
    /// Whoever wants it asks for it.
    Memory(OfflineOutput),
}

impl Player {
    /// Plays through whatever the system plays through just now.
    pub fn open() -> Result<Player, String> {
        Self::through(Sdl3Output::open_default().map_err(|e| e.to_string())?, Layout::Stereo, Way::Loudspeakers)
    }

    /// The same with all speakers of a device that has five or seven of them and a bass.
    pub fn open_around() -> Result<Player, String> {
        let output = Sdl3Output::open_default_surround().map_err(|e| e.to_string())?;
        let layout = output.layout();
        Ok(Player { has_directions: true, ..Self::through(output, layout, Way::Loudspeakers)? })
    }

    /// Nobody hears it: [`Player::samples`] gives it back.
    pub fn to_memory(rate: u32) -> Result<Player, String> {
        Self::through(OfflineOutput::new(rate, 2), Layout::Stereo, Way::Memory)
    }

    /// The same with directions, for any speakers.
    pub fn around_to_memory(rate: u32, layout: Layout) -> Result<Player, String> {
        Ok(Player { has_directions: true, ..Self::through(OfflineOutput::new(rate, layout.channels() as u16), layout, Way::Memory)? })
    }

    fn through<T: AudioOutput>(mut output: T, layout: Layout, way: fn(T) -> Way) -> Result<Player, String> {
        let config = EngineConfig {
            sample_rate: output.format().sample_rate,
            max_buses: 1 + Group::ALL.len(),
            pan_law: PanLaw::DirectSound,
            reverb: false,
            layout,
            ..EngineConfig::default()
        };
        let (engine, mixer) = Engine::new(config);
        output.start(mixer).map_err(|e| e.to_string())?;
        Ok(Player { device: Some(Device { engine, way: way(output) }), only: None, is_mono: false, has_directions: false })
    }

    pub fn silent() -> Player {
        Player::default()
    }

    pub fn is_silent(&self) -> bool {
        self.device.is_none()
    }

    /// What the next `frames` pictures of the sound are, left and right in turn, and then the other speakers. Without memory to play into: nothing.
    pub fn samples(&mut self, frames: usize) -> Vec<f32> {
        match &mut self.device {
            Some(Device { way: Way::Memory(output), .. }) => output.render(frames),
            _ => Vec::new(),
        }
    }

    /// How much of a group is left in the sum, 1.0 for all of it. It changes without a click.
    pub fn set_level(&mut self, group: Group, level: f32) {
        if let Some(device) = &mut self.device {
            let _ = device.engine.set_bus_params(group.bus(), BusParams { gain: level, muted: self.only.is_some_and(|only| only != group), ..BusParams::default() });
        }
    }

    pub fn hear_only(&mut self, only: Option<Group>) {
        self.only = only;
        Group::ALL.into_iter().for_each(|group| self.set_level(group, 1.0));
    }

    /// The level of the sum.
    pub fn set_level_of_all(&mut self, level: f32) {
        if let Some(device) = &mut self.device {
            let _ = device.engine.set_master_volume(Volume::linear(level));
        }
    }

    pub fn load(&self, wave: &Wave) -> Samples {
        self.device.as_ref()?;
        let format = if wave.bits == 8 { SampleFormat::U8 } else { SampleFormat::S16Le };
        let channels = Channels::from_count(wave.channels)?;
        Some(Arc::new(SoundBuffer::from_pcm(wave.samples, format, channels, wave.rate)))
    }

    /// A sound that cannot be played now is left out; there is nothing the battle could do about it.
    pub fn start(&mut self, group: Group, samples: &Samples, tone: Tone, from: Option<i32>, loops: bool) -> Live {
        let (tone, direction) = (self.placed(tone), self.degrees(from));
        let volume = self.volume(tone, direction.is_some());
        let device = self.device.as_mut()?;
        device.engine.play(samples.as_ref()?, VoiceParams { looping: loops, bus: group.bus(), direction, volume, ..params(tone) }).ok()
    }

    pub fn start_stream(&mut self, source: impl StreamSource + 'static, channels: Channels, rate: u32, loudness: Volume) -> Live {
        /// Enough for as long as a picture may take.
        const SECONDS: usize = 2;
        let device = self.device.as_mut()?;
        let params = VoiceParams { volume: loudness.as_linear(), bus: Group::Music.bus(), ..VoiceParams::default() };
        device.engine.play_stream(source, channels, rate, rate as usize * SECONDS, params).ok()
    }

    fn placed(&self, tone: Tone) -> Tone {
        if self.is_mono { Tone { side: 0, ..tone } } else { tone }
    }

    /// With more than two speakers one alone plays what two would play in the middle: it gets as much louder, so that speech and music keep
    /// their distance.
    fn volume(&self, tone: Tone, has_direction: bool) -> f32 {
        let own = volume(tone.loudness).as_linear();
        let is_wide = self.device.as_ref().is_some_and(|device| device.engine.config().layout != Layout::Stereo);
        if !has_direction || !is_wide {
            return own;
        }
        let (left, right) = PanLaw::DirectSound.gains(ds_pan_from_millibels(tone.side));
        own * left.hypot(right)
    }

    fn degrees(&self, from: Option<i32>) -> Option<f32> {
        const ROUND: f32 = 4096.0;
        from.filter(|_| self.has_directions && !self.is_mono).map(|from| from as f32 * 360.0 / ROUND)
    }

    /// A sound that goes on comes from somewhere else now.
    pub fn turn(&mut self, live: Live, from: Option<i32>) {
        let direction = self.degrees(from);
        if let (Some(device), Some(voice), true) = (&mut self.device, live, self.has_directions) {
            let _ = device.engine.set_direction(voice, direction);
        }
    }

    /// `from` is only asked whether there is any, see [`Player::turn`].
    pub fn tune(&mut self, live: Live, tone: Tone, from: Option<i32>) {
        let tone = self.placed(tone);
        let volume = Volume::linear(self.volume(tone, self.degrees(from).is_some()));
        if let (Some(device), Some(voice)) = (&mut self.device, live) {
            // One that has just ended needs no tuning.
            let _ = device.engine.set_volume(voice, volume);
            let _ = device.engine.set_pan(voice, ds_pan_from_millibels(tone.side));
            let _ = device.engine.set_frequency(voice, tone.frequency);
        }
    }

    pub fn set_loudness(&mut self, live: Live, loudness: Volume) {
        if let (Some(device), Some(voice)) = (&mut self.device, live) {
            let _ = device.engine.set_volume(voice, loudness);
        }
    }

    pub fn hold(&mut self, live: Live, on: bool) {
        if let (Some(device), Some(voice)) = (&mut self.device, live) {
            let _ = device.engine.set_paused(voice, on);
        }
    }

    pub fn stop(&mut self, live: Live) {
        if let (Some(device), Some(voice)) = (&mut self.device, live) {
            let _ = device.engine.stop(voice);
        }
    }

    pub fn is_playing(&mut self, live: Live) -> bool {
        match (&mut self.device, live) {
            (Some(device), Some(voice)) => device.engine.is_playing(voice),
            _ => false,
        }
    }

    /// How much of it has been played, in seconds. Nothing: it is over, or there is no device.
    pub fn seconds(&mut self, live: Live, rate: u32) -> Option<f64> {
        let device = self.device.as_mut()?;
        let voice = live.filter(|&voice| device.engine.is_playing(voice))?;
        Some(device.engine.position(voice)? as f64 / f64::from(rate))
    }

    /// Music is read a little ahead of what is heard: for every picture.
    pub fn read_on(&mut self) {
        if let Some(device) = &mut self.device {
            device.engine.update();
        }
    }
}

fn volume(loudness: i32) -> Volume {
    if loudness <= -NOTHING { Volume::SILENT } else { Volume::millibels(loudness) }
}

fn params(tone: Tone) -> VoiceParams {
    VoiceParams {
        volume: volume(tone.loudness).as_linear(),
        pan: ds_pan_from_millibels(tone.side),
        frequency: tone.frequency,
        ..VoiceParams::default()
    }
}
