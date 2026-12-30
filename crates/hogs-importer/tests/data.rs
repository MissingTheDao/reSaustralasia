//! Imports an installed game. `HOGS_DATA` names its folder, `HOGS_LANGUAGE` its language; without them these tests fail.

use hogs_importer::{Error, Installation};
use std::fs;
use std::path::{Path, PathBuf};

fn game() -> PathBuf {
    std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into()
}

/// A folder of its own for each test, empty at the beginning.
fn folder(name: &str) -> PathBuf {
    // One for each language: both games may be tested at the same time.
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(std::env::var("HOGS_LANGUAGE").unwrap_or_default()).join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// A second installation that shares all files with the first, except for what a test changes.
fn linked_game(name: &str) -> PathBuf {
    let copy = folder(name);
    for entry in fs::read_dir(game()).unwrap() {
        let entry = entry.unwrap();
        link(&entry.path(), &copy.join(entry.file_name()));
    }
    copy
}

fn link(from: &Path, to: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(fs::canonicalize(from).unwrap(), to).unwrap();
    #[cfg(not(unix))]
    panic!("these tests need links: {} {}", from.display(), to.display());
}

/// Replaces a linked folder by a real one with links to its files, so that one of them can be changed.
fn unfold(folder: &Path) {
    let source = fs::canonicalize(folder).unwrap();
    fs::remove_file(folder).unwrap();
    fs::create_dir(folder).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        link(&entry.path(), &folder.join(entry.file_name()));
    }
}

#[test]
fn copies_a_game() {
    let game = Installation::check(&game()).unwrap();
    let wanted = std::env::var("HOGS_LANGUAGE").expect("HOGS_LANGUAGE has to be German, English, French or Spanish");
    assert_eq!(format!("{:?}", game.language), wanted);
    let target = folder("copies").join("game");
    fs::create_dir_all(folder("copies").join("game.unfinished/left over")).unwrap();
    game.copy_to(&target).unwrap();
    let copy = Installation::check(&target).unwrap();
    assert_eq!((copy.language, copy.file_count()), (game.language, game.file_count()));
    assert!(target.join("maps/camp.pog").exists() && !target.with_extension("unfinished").exists());
    assert!(matches!(game.copy_to(&target), Err(Error::TargetExists(_))));
    fs::remove_dir_all(&target).unwrap();
}

#[test]
fn refuses_other_folders() {
    assert!(matches!(Installation::check(&folder("empty")), Err(Error::Missing("warhogs_.exe"))));
    assert!(matches!(Installation::check(Path::new("/does/not/exist")), Err(Error::File(..))));
    let game = linked_game("without_maps");
    fs::remove_file(game.join("Maps")).unwrap();
    assert!(matches!(Installation::check(&game), Err(Error::Missing("maps"))));
}

#[test]
fn finds_a_changed_file() {
    let game = linked_game("changed");
    unfold(&game.join("Maps"));
    let map = fs::read_dir(game.join("Maps")).unwrap().map(|e| e.unwrap().path()).find(|p| p.to_str().unwrap().to_lowercase().ends_with("camp.pog")).unwrap();
    let mut bytes = fs::read(&map).unwrap();
    bytes[50] ^= 1;
    fs::remove_file(&map).unwrap();
    fs::write(&map, bytes).unwrap();
    assert!(matches!(Installation::check(&game), Err(Error::Changed { part: "maps", files: 311, .. })));
    fs::remove_file(&map).unwrap();
    assert!(matches!(Installation::check(&game), Err(Error::Changed { part: "maps", files: 310, .. })));
}

#[test]
fn finds_the_game_below_a_folder() {
    let above = folder("above");
    fs::create_dir_all(above.join("GOG/other")).unwrap();
    assert!(hogs_importer::find(&above).is_empty());
    link(&game(), &above.join("GOG/Hogs of War"));
    assert_eq!(hogs_importer::find(&above), [above.join("GOG/Hogs of War")]);
    assert_eq!(hogs_importer::find(&game()), [game()]);
}

/// `HOGS_INSTALLER` names the program from GOG that installs the game of `HOGS_DATA`.
#[test]
#[ignore = "needs the program that installs the game"]
fn unpacks_the_game_as_it_is_installed() {
    let installer = std::env::var_os("HOGS_INSTALLER").expect("HOGS_INSTALLER has to name the program");
    let target = folder("unpacked").join("game");
    let language = hogs_importer::unpack(Path::new(&installer), &target).unwrap();
    assert_eq!(language, Installation::check(&game()).unwrap().language);
    assert_eq!(Installation::check(&target).unwrap().file_count(), Installation::check(&game()).unwrap().file_count());
    fs::remove_dir_all(target).unwrap();
}
