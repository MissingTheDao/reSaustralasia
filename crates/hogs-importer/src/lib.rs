//! Checks an installed game and copies what the port needs from it. The only source is the game from GOG, installed or as
//! the program that installs it; its files are recognised by their contents, never by the name of the folder. Nothing in the source is changed.

pub mod installer;
pub mod lzma;
pub mod sha256;

use installer::Installer;
use sha256::{hex, sha256};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    German,
    English,
    French,
    Spanish,
}

/// A folder of the game, or its program. The hash covers names and contents of all files in it.
struct Part {
    name: &'static str,
    files: usize,
    hash: &'static str,
}

const PROGRAM: Part = Part { name: "warhogs_.exe", files: 1, hash: "32eb8c28b383d532091dcae2057d98593be4dc064f2117212a65ced41509e246" };

/// The same in every language.
const COMMON: &[Part] = &[
    Part { name: "audio", files: 103, hash: "f94bc79b90aca0d1d833444f96d2f24416c97da6ecd1567eb1fe537b1a24b9dc" },
    Part { name: "chars", files: 34, hash: "fe4acba0396de84274284e99a32f3be4a6176c84c17354f975cce486145f1eba" },
    Part { name: "data", files: 3, hash: "3b63fb28bd0ec7b53453a9ed00ecc0ecc29628a52f16d1413173d9566b47e13c" },
    Part { name: "febmps", files: 1, hash: "30d4e081d4c36fbb24f61ae0d6953acdd408c0718d7a22b04abc94ee4e91b243" },
    Part { name: "fesounds", files: 65, hash: "7f9c54003ddf167e28be100048bf9641bd0b838506e89311b7c5852711b4900c" },
    Part { name: "fetext", files: 19, hash: "6d5c88545a00a43ad8f9bef5faa718af169899bd3a72cebb6fe4bfd59d745c98" },
    Part { name: "maps", files: 311, hash: "18060709e0baceb7af16e535dd07beb42039286cf725174be675674ad17aa237" },
    Part { name: "music", files: 31, hash: "e7cf5c86dec0c586cb37f2fec55c3d2ceebfcd0699cda617a5d2189135884d63" },
    Part { name: "skys", files: 78, hash: "010b974dbfd1c9ab1ad83be199932f24e95e01b3ea0b41cf86e17f120bb7b0c5" },
];

const LANGUAGES: &[(Language, [Part; 2])] = &[
    (Language::German, [
        Part { name: "language", files: 178, hash: "4a98f7921a4f8be2e06e9e4b2a61841b85403e0b514e333872426f985a5f9582" },
        Part { name: "speech", files: 1823, hash: "eb0235f6180e2ac32ad6cad8086ccb0cdd83ca81e47002dfe7f315b3be0fb329" },
    ]),
    (Language::English, [
        Part { name: "language", files: 178, hash: "fd675cd54c48064db2e6f844322805f65827f8635c56e0322b0843874b21a935" },
        Part { name: "speech", files: 1823, hash: "ae51ede87131c968b2a45d298a4142b74851f2f38ef6fe2f5a3b8132e56dd2ec" },
    ]),
    (Language::French, [
        Part { name: "language", files: 178, hash: "5c92c88eb079714aa61545b2570a3973ffe978eb56cf3d906845304717dd95c6" },
        Part { name: "speech", files: 1823, hash: "890c1bdbe1eef4ad85c5c5ee691fccbe520f7f852963d34dfb495a816053ebd0" },
    ]),
    (Language::Spanish, [
        Part { name: "language", files: 178, hash: "fc305760f267e715755d6551fab4c0556c4337da43f4052c9e94c7757d7f54ba" },
        Part { name: "speech", files: 1823, hash: "4f0e73c55cfbf212121feacabebb5430080edbadb9be58634f88a2e98ea37932" },
    ]),
];

#[derive(Debug)]
pub enum Error {
    /// Reading or writing failed.
    File(PathBuf, std::io::Error),
    /// A folder or the program is not there: this is no installation of the game.
    Missing(&'static str),
    /// It is there, but not as GOG delivers it.
    Changed { part: &'static str, files: usize, expected: usize },
    /// Texts and speech belong to different languages.
    MixedLanguages,
    /// A file that should be the program from GOG that installs the game, and is not.
    NoInstaller,
    /// It installs something with the way of GOG, but it is none of those that are known.
    UnknownInstaller,
    /// Whole, but with texts or speech that are none of the known languages.
    OtherLanguage,
    /// Two files whose names differ only in capital letters.
    SameName(String),
    /// There is something already where the files should go.
    TargetExists(PathBuf),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::File(path, e) => write!(f, "{}: {e}", path.display()),
            Error::Missing(part) => write!(f, "\"{part}\" is missing: this is not a folder with Hogs of War from GOG"),
            Error::Changed { part, files, expected } => {
                write!(f, "\"{part}\" is not as GOG delivers it ({files} files, {expected} expected). The setup program from GOG has them unchanged")
            }
            Error::MixedLanguages => write!(f, "texts and speech are of different languages"),
            Error::NoInstaller => write!(f, "this is not the program from GOG that installs Hogs of War, or it is damaged"),
            Error::UnknownInstaller => write!(f, "this setup program is not known here. Known are setup_hogs_of_war 2.0.0.6 (English), german_2.0.0.6, spanish_2.0.0.6 and french_2.0.0.10"),
            Error::OtherLanguage => write!(f, "texts or speech are not those of the German, English, French or Spanish game as GOG delivers it"),
            Error::SameName(name) => write!(f, "there are two files \"{name}\""),
            Error::TargetExists(path) => write!(f, "{} exists already", path.display()),
        }
    }
}

impl std::error::Error for Error {}

/// An installation that has been checked: every file the port needs, by its name in small letters, with the place where it lies.
#[derive(Debug)]
pub struct Installation {
    pub language: Language,
    files: BTreeMap<String, PathBuf>,
}

impl Installation {
    pub fn check(folder: &Path) -> Result<Self, Error> {
        let mut files = BTreeMap::new();
        let top = entries(folder)?;
        let program = top.get(PROGRAM.name).ok_or(Error::Missing(PROGRAM.name))?;
        if hex(&sha256(&read(program)?)) != PROGRAM.hash {
            return Err(Error::Changed { part: PROGRAM.name, files: 1, expected: PROGRAM.files });
        }
        files.insert(PROGRAM.name.to_string(), program.clone());
        let mut add = |part: &Part, candidates: &[&Part]| -> Result<usize, Error> {
            let place = top.get(part.name).ok_or(Error::Missing(part.name))?;
            let mut found = BTreeMap::new();
            collect(place, part.name, &mut found)?;
            let hash = hash_all(&found)?;
            let which = candidates.iter().position(|c| c.hash == hash && c.files == found.len());
            // Of a language there are as many files in every edition.
            let is_whole = candidates.len() > 1 && found.len() == part.files;
            let changed = Error::Changed { part: part.name, files: found.len(), expected: part.files };
            let which = which.ok_or(if is_whole { Error::OtherLanguage } else { changed })?;
            files.append(&mut found);
            Ok(which)
        };
        for part in COMMON {
            add(part, &[part])?;
        }
        let mut languages = [0; 2];
        for (i, language) in languages.iter_mut().enumerate() {
            let candidates: Vec<&Part> = LANGUAGES.iter().map(|(_, parts)| &parts[i]).collect();
            *language = add(candidates[0], &candidates)?;
        }
        if languages[0] != languages[1] {
            return Err(Error::MixedLanguages);
        }
        Ok(Installation { language: LANGUAGES[languages[0]].0, files })
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// Copies all files to a new folder, with names in small letters. The folder has its name only when everything is in it, so
    /// a copy that was broken off can not be mistaken for a whole one.
    pub fn copy_to(&self, target: &Path) -> Result<(), Error> {
        let unfinished = unfinished(target)?;
        for (name, source) in &self.files {
            if let Err(e) = read(source).and_then(|file| write(&unfinished.join(name), &file)) {
                return Err(clear(&unfinished, e));
            }
        }
        fs::rename(&unfinished, target).map_err(|e| Error::File(target.to_path_buf(), e))
    }
}

/// Unpacks the game out of the program that installs it, checks it and gives the folder its name only then.
pub fn unpack(installer: &Path, target: &Path) -> Result<Language, Error> {
    let mut installer = Installer::open(installer)?;
    let parts: Vec<&str> = COMMON.iter().chain(&LANGUAGES[0].1).map(|part| part.name).collect();
    let is_wanted = |name: &str| name == PROGRAM.name || name.split_once('/').is_some_and(|(part, _)| parts.contains(&part));
    let names: Vec<String> = installer.names().filter(|name| is_wanted(name)).map(str::to_string).collect();
    let unfinished = unfinished(target)?;
    for name in names {
        // No name may lead out of the folder.
        if name.split('/').any(|step| step.is_empty() || step == "." || step == ".." || step.contains(':')) {
            return Err(Error::NoInstaller);
        }
        if let Err(e) = installer.read(&name).and_then(|file| write(&unfinished.join(&name), &file)) {
            return Err(clear(&unfinished, e));
        }
    }
    // Nobody has changed anything in there: what is not as it should be is another edition.
    let other = |e| if matches!(e, Error::Missing(_) | Error::Changed { .. }) { Error::UnknownInstaller } else { e };
    let language = Installation::check(&unfinished).map_err(|e| clear(&unfinished, other(e)))?.language;
    fs::rename(&unfinished, target).map_err(|e| Error::File(target.to_path_buf(), e))?;
    Ok(language)
}

/// Takes away what did not become a whole game. Why it did not is more important than whether this succeeds.
fn clear(unfinished: &Path, why: Error) -> Error {
    let _ = fs::remove_dir_all(unfinished);
    why
}

/// Where the files go until all are there. It is empty.
fn unfinished(target: &Path) -> Result<PathBuf, Error> {
    if target.exists() {
        return Err(Error::TargetExists(target.to_path_buf()));
    }
    let mut unfinished = target.as_os_str().to_owned();
    unfinished.push(".unfinished");
    let unfinished = PathBuf::from(unfinished);
    // What lies there can only be from a copy that was broken off.
    if unfinished.exists() {
        fs::remove_dir_all(&unfinished).map_err(|e| Error::File(unfinished.clone(), e))?;
    }
    Ok(unfinished)
}

fn write(path: &Path, contents: &[u8]) -> Result<(), Error> {
    let folder = path.parent().expect("lies in a folder");
    fs::create_dir_all(folder).map_err(|e| Error::File(folder.to_path_buf(), e))?;
    fs::write(path, contents).map_err(|e| Error::File(path.to_path_buf(), e))
}

/// The folders of the game: this one or those below it, not deeper than two steps, in the order of their names. Which game each is, is not checked here.
pub fn find(folder: &Path) -> Vec<PathBuf> {
    fn within(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
        // What may not be read does not have it.
        let Ok(inside) = entries(folder) else { return };
        if inside.contains_key(PROGRAM.name) {
            found.push(folder.to_path_buf());
        } else if depth > 0 {
            inside.values().filter(|path| path.is_dir()).for_each(|path| within(path, depth - 1, found));
        }
    }
    let mut found = Vec::new();
    within(folder, 2, &mut found);
    found
}

fn read(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(|e| Error::File(path.to_path_buf(), e))
}

/// What lies in a folder, by names in small letters.
fn entries(folder: &Path) -> Result<BTreeMap<String, PathBuf>, Error> {
    let failed = |e| Error::File(folder.to_path_buf(), e);
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if found.insert(name.clone(), entry.path()).is_some() {
            return Err(Error::SameName(name));
        }
    }
    Ok(found)
}

fn collect(folder: &Path, name: &str, files: &mut BTreeMap<String, PathBuf>) -> Result<(), Error> {
    for (entry, path) in entries(folder)? {
        let name = format!("{name}/{entry}");
        if path.is_dir() {
            collect(&path, &name, files)?;
        } else {
            files.insert(name, path);
        }
    }
    Ok(())
}

/// The hash over all names and the hashes of the contents, in the order of the names.
fn hash_all(files: &BTreeMap<String, PathBuf>) -> Result<String, Error> {
    let mut all = Vec::new();
    for (name, path) in files {
        all.extend(name.as_bytes());
        all.push(0);
        all.extend(sha256(&read(path)?));
    }
    Ok(hex(&sha256(&all)))
}
