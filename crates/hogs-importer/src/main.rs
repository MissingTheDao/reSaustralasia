//! `hogs-import <folder of the game> [<new folder for the port>]`: checks the game; with a second folder also copies it. In place
//! of the first folder it can be the program from GOG that installs the game, which needs the second.

use hogs_importer::{unpack, Error, Installation};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (source, target) = match args.as_slice() {
        [source] => (source, None),
        [source, target] => (source, Some(target)),
        _ => {
            eprintln!("usage: hogs-import <folder of the game> [<new folder for the port>]\n       hogs-import <setup_hogs_of_war_... .exe from GOG> <new folder for the port>");
            return ExitCode::from(2);
        }
    };
    let (source, target) = (Path::new(source), target.map(Path::new));
    let result = match target {
        Some(target) if source.is_file() => unpack(source, target).map(|language| println!("{language:?} game, all as delivered")),
        _ => check(source, target),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn check(source: &Path, target: Option<&Path>) -> Result<(), Error> {
    let game = Installation::check(source)?;
    println!("{:?} game, {} files, all as delivered", game.language, game.file_count());
    target.map_or(Ok(()), |target| game.copy_to(target))
}
