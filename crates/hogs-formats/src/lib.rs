//! Readers for the files of the game.
//!
//! Every reader takes the whole file and either explains all of it or fails: a value nobody has seen in a file of the game, or bytes that
//! are left over, are errors. A reader never guesses and never writes a warning.

pub mod archive;
pub mod bitmap;
pub mod font;
pub mod ground;
pub mod model;
pub mod movement;
mod object_names;
pub mod objects;
pub mod packed;
pub mod program;
pub mod random_map;
mod reader;
pub mod sounds;
pub mod texts;
pub mod texture;

pub use reader::{Error, Reader};
pub type Result<T> = std::result::Result<T, Error>;

/// Where the game's files come from. Their names are in small letters, with `/` between folders.
pub trait Files {
    fn read(&self, name: &str) -> std::result::Result<Vec<u8>, String>;
}

/// The folder the importer has made.
pub struct Folder(pub std::path::PathBuf);

impl Files for Folder {
    fn read(&self, name: &str) -> std::result::Result<Vec<u8>, String> {
        let path = self.0.join(name);
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    }
}
