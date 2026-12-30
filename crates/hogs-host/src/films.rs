//! The game's films. They are played from the files as they are, and any key goes past them.

use std::time::Instant;

use bink1::colour::Surface;
use bink1::sound::Sound;
use bink1::{Decoder, Film, Tables};
use hogs_formats::Files;
use hogs_render::Around;
use hogs_sound::FilmSound;

use crate::app::{App, Held, Touch};
use crate::journal;
use crate::pictures::Picture;

/// The films of the war, from 1 on. The first two are shown when the program begins.
pub const LAST: u8 = 9;

/// How a film came to its end.
#[derive(PartialEq, Eq)]
enum End {
    Over,
    /// A key was pressed: those that would follow are left out, too.
    Skipped,
}

impl Touch {
    fn is_any(&self) -> bool {
        self.pressed != 0 || self.key.is_some() || self.buttons != 0 || self.mouse.chose
    }
}

impl App<'_> {
    /// Before the title: who made it, who has published it, and how it all began. Nothing: the window was closed.
    pub(crate) fn opening(&mut self) -> Result<Option<()>, String> {
        const LASTS: u32 = 3000;
        for name in ["infologo", "sheff"] {
            match self.film(name)? {
                None => return Ok(None),
                Some(End::Skipped) => return Ok(Some(())),
                Some(End::Over) => {}
            }
        }
        self.hang(&Picture::publisher(self.files)?, Around::Black, false)?;
        let (start, mut held) = (Instant::now(), Held::default());
        while start.elapsed().as_millis() < LASTS.into() {
            let Some((touch, shot)) = self.look_around(&mut held) else { return Ok(None) };
            if touch.is_any() {
                return Ok(Some(()));
            }
            self.limiter.wait();
            self.screen.draw_still();
            self.present(shot)?;
        }
        self.films(&[1, 2])
    }

    /// Films of the war, one after the other. Nothing: the window was closed.
    pub(crate) fn films(&mut self, numbers: &[u8]) -> Result<Option<()>, String> {
        for number in numbers {
            match self.film(&format!("fmv {number:02}"))? {
                None => return Ok(None),
                Some(End::Skipped) => break,
                Some(End::Over) => {}
            }
        }
        Ok(Some(()))
    }

    fn film(&mut self, name: &str) -> Result<Option<End>, String> {
        journal::page(&format!("film {name}"));
        // The music of the menus is over.
        self.sound = None;
        // Without its films the game goes on; the original does so, too.
        Reel::load(self.files, name).and_then(|reel| self.show_film(&reel)).or_else(|trouble| {
            journal::note(&format!("the film {name:?} is not shown: {trouble}"));
            Ok(Some(End::Over))
        })
    }

    fn show_film(&mut self, reel: &Reel) -> Result<Option<End>, String> {
        let film = Film::read(&reel.film).map_err(text)?;
        let mut decoder = Decoder::new(film.size, reel.tables.clone());
        let mut surface = Surface::new(film.size);
        let samples = whole_sound(&film)?;
        let volume = if self.settings.get(hogs_settings::Setting::FilmVolume) == "full" { 100 } else { self.own.sound.percent()[0] };
        let mut sound = film.tracks.first().map(|track| {
            FilmSound::play(&samples, if track.is_stereo { 2 } else { 1 }, track.samples_per_second, volume, self.output)
        });
        let size = (film.size.0 as u32, film.size.1 as u32);
        let (start, mut held, mut next) = (Instant::now(), Held::default(), 0);
        loop {
            let Some((touch, shot)) = self.look_around(&mut held) else { return Ok(None) };
            if touch.is_any() {
                return Ok(Some(End::Skipped));
            }
            let heard = sound.as_mut().and_then(FilmSound::play_on);
            let due = (heard.unwrap_or_else(|| start.elapsed().as_secs_f64()) * f64::from(film.rate.0) / f64::from(film.rate.1)) as usize;
            if due >= film.frames() {
                return Ok(Some(End::Over));
            }
            // Every picture is made out of the one before, so none can be left out.
            if next <= due {
                while next <= due {
                    decoder.decode(film.frame(next).map_err(text)?.picture).map_err(text)?;
                    surface.draw(&decoder);
                    next += 1;
                }
                self.screen.set_film(size, &surface.points)?;
            }
            self.limiter.wait();
            self.screen.draw_still();
            self.present(shot)?;
        }
    }
}

/// What is needed to show a film.
struct Reel {
    film: Vec<u8>,
    tables: Tables,
}

impl Reel {
    fn load(files: &dyn Files, name: &str) -> Result<Reel, String> {
        let film = files.read(&format!("language/streams/{name}.bik"))?;
        let tables = Tables::find(&files.read("data/binkw32.dll")?).map_err(text)?;
        Film::read(&film).map_err(text)?;
        Ok(Reel { film, tables })
    }
}

/// The first track from beginning to end: it runs by itself then, and the pictures follow the clock.
fn whole_sound(film: &Film) -> Result<Vec<i16>, String> {
    let mut samples = Vec::new();
    let Some(&track) = film.tracks.first() else { return Ok(samples) };
    let mut sound = Sound::new(track).map_err(text)?;
    for number in 0..film.frames() {
        if let Some((bytes, packet)) = film.frame(number).map_err(text)?.sound[0] {
            samples.extend(sound.decode(packet, bytes).map_err(text)?);
        }
    }
    Ok(samples)
}

fn text(error: bink1::Error) -> String {
    error.to_string()
}
