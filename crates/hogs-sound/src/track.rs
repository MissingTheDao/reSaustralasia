//! One track of music, read from its file little by little.

use retro_audio::{Channels, StreamSource};

// Without the decoder there never is one.
#[cfg_attr(not(feature = "vorbis"), allow(dead_code))]
pub struct Track {
    pub channels: Channels,
    pub rate: u32,
    source: Source,
}

impl StreamSource for Track {
    fn read(&mut self, out: &mut [f32]) -> usize {
        self.source.read(out) / self.channels.count()
    }
}

#[cfg(feature = "vorbis")]
mod vorbis {
    use std::io::Cursor;

    use lewton::inside_ogg::OggStreamReader;
    use retro_audio::format::i16_to_f32;
    use retro_audio::Channels;

    pub struct Source {
        file: OggStreamReader<Cursor<Vec<u8>>>,
        /// What was read last, and how much of it has been given away.
        packet: Vec<i16>,
        given: usize,
    }

    impl super::Track {
        pub fn open(bytes: Vec<u8>) -> Result<Self, String> {
            let file = OggStreamReader::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
            let (channels, rate) = (file.ident_hdr.audio_channels, file.ident_hdr.audio_sample_rate);
            let channels = Channels::from_count(channels.into()).ok_or_else(|| format!("{channels} channels"))?;
            Ok(super::Track { channels, rate, source: Source { file, packet: Vec::new(), given: 0 } })
        }
    }

    impl Source {
        /// Gives back how many samples there were. A broken file ends where it breaks.
        pub fn read(&mut self, out: &mut [f32]) -> usize {
            let mut filled = 0;
            while filled < out.len() {
                if self.given == self.packet.len() {
                    let Ok(Some(packet)) = self.file.read_dec_packet_itl() else { break };
                    (self.packet, self.given) = (packet, 0);
                    continue;
                }
                let count = (out.len() - filled).min(self.packet.len() - self.given);
                let samples = &self.packet[self.given..self.given + count];
                for (out, &sample) in out[filled..].iter_mut().zip(samples) {
                    *out = i16_to_f32(sample);
                }
                filled += count;
                self.given += count;
            }
            filled
        }
    }
}

#[cfg(feature = "vorbis")]
use vorbis::Source;

#[cfg(not(feature = "vorbis"))]
enum Source {}

#[cfg(not(feature = "vorbis"))]
impl Track {
    pub fn open(_: Vec<u8>) -> Result<Self, String> {
        Err("this program was built without music".to_string())
    }
}

#[cfg(not(feature = "vorbis"))]
impl Source {
    fn read(&mut self, _: &mut [f32]) -> usize {
        match *self {}
    }
}
