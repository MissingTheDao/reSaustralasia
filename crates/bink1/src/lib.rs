//! Films of the first Bink format, revision f, as games of the year 2000 have them: the file, its pictures and its sound.
//!
//! The library that such a game brings with it is needed once: the numbers of the format that nobody has published (codes, orders,
//! factors) are read out of it, see [`Tables::find`]. None of them is written down here. What else is known, and how it was found,
//! is in `FILMS.md` beside this crate.

mod bits;
mod blocks;
mod codes;
pub mod colour;
mod film;
mod frequencies;
mod picture;
pub mod sound;
mod tables;
mod values;

pub use film::{Film, Frame, Track};
pub use picture::Decoder;
pub use tables::Tables;

/// Why a film can not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub &'static str);

pub type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Error {}
