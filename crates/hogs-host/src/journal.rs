//! What the program writes about itself, so that a fault can be found later: every change of page, window, style and focus with its time,
//! and where it stands if no picture has come for a while.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static START: OnceLock<Instant> = OnceLock::new();
/// When the last picture came, in milliseconds since then.
static PICTURE: AtomicU64 = AtomicU64::new(0);
/// Nobody shows pictures now, so none is missing.
static RESTS: AtomicBool = AtomicBool::new(true);
/// The page, and what is being done there.
static PLACE: Mutex<(String, &'static str)> = Mutex::new((String::new(), ""));
/// All pages since the program began, for a script that waits for them.
static PAGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn now() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// The file it is written into, beside the console.
static FILE: Mutex<Option<File>> = Mutex::new(None);

pub fn note(what: &str) {
    let now = now();
    let line = format!("[{:4}.{:03}] {what}\n", now / 1000, now % 1000);
    // There may be no console, and nothing depends on it.
    let _ = std::io::stderr().write_all(line.as_bytes());
    if let Ok(mut file) = FILE.lock() {
        // Without a buffer, so that nothing is lost when the program stops.
        let _ = file.as_mut().map(|file| file.write_all(line.as_bytes()));
    }
}

/// From now on everything goes into a new file in this folder, too. Only the newest ones stay. Without the file the program goes on all the same.
pub fn keep(folder: &Path, seconds: u64) {
    const NEWEST: usize = 10;
    let name = |seconds: u64| format!("{seconds}.txt");
    let number = |entry: std::fs::DirEntry| entry.file_name().to_str()?.strip_suffix(".txt")?.parse::<u64>().ok();
    let begun = std::fs::create_dir_all(folder).and_then(|()| File::create(folder.join(name(seconds))));
    match begun {
        Ok(file) => {
            if let Ok(mut kept) = FILE.lock() {
                *kept = Some(file);
            }
        }
        Err(e) => return note(&format!("nothing is written into {}: {e}", folder.display())),
    }
    let mut old: Vec<u64> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(number).collect();
    old.sort_unstable();
    for &seconds in old.iter().rev().skip(NEWEST) {
        let _ = std::fs::remove_file(folder.join(name(seconds)));
    }
}

/// Another page or a battle.
pub fn page(name: &str) {
    note(name);
    if let Ok(mut place) = PLACE.lock() {
        place.0 = name.to_string();
    }
    if let Ok(mut pages) = PAGES.lock() {
        pages.push(name.to_string());
    }
}

/// The pages that have come after the first so many.
pub fn pages_after(count: usize) -> Vec<String> {
    PAGES.lock().map(|pages| pages.get(count..).unwrap_or_default().to_vec()).unwrap_or_default()
}

/// What comes next in the round from one picture to the next.
pub fn step(what: &'static str) {
    if let Ok(mut place) = PLACE.lock() {
        place.1 = what;
    }
}

/// A picture has been shown.
pub fn picture() {
    PICTURE.store(now(), Ordering::Relaxed);
    RESTS.store(false, Ordering::Relaxed);
}

/// No more pictures come for now.
pub fn rest() {
    RESTS.store(true, Ordering::Relaxed);
}

/// Watches in a thread of its own. It only writes.
pub fn watch() {
    const OFTEN: Duration = Duration::from_millis(250);
    const LONG: u64 = 3000;
    now();
    std::thread::spawn(|| {
        let mut told = None;
        loop {
            std::thread::sleep(OFTEN);
            let last = PICTURE.load(Ordering::Relaxed);
            let stands = !RESTS.load(Ordering::Relaxed) && now().saturating_sub(last) > LONG;
            match told {
                None if stands => {
                    let place = PLACE.lock().map(|place| format!("{}, {}", place.0, place.1)).unwrap_or_default();
                    note(&format!("STANDS STILL: no picture for {} s, at: {place}", LONG / 1000));
                    told = Some(last);
                }
                Some(since) if !stands => {
                    note(&format!("goes on, after {:.1} s", (last.max(since) - since) as f32 / 1000.0));
                    told = None;
                }
                _ => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_files_stay() {
        let folder = std::env::temp_dir().join(format!("hogs-journal-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("mine.txt"), "").unwrap();
        for seconds in 98..112 {
            keep(&folder, seconds);
        }
        note("something");
        assert!(std::fs::read_to_string(folder.join("111.txt")).unwrap().contains("something"));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 11, "ten, and the one that is none of ours");
        assert!(folder.join("mine.txt").exists() && folder.join("102.txt").exists() && !folder.join("101.txt").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
