//! How large the state of a battle is, how long a copy of it takes and how long a step: what a battle over a network would have to do again and again. By hand:
//! `PLAY=recording,recording`, `HOGS_DATA` as everywhere. The sums of the whole state are printed, so that two PCs can be compared.

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use hogs_formats::Files;
use hogs_host::play::play_back;

/// Counts what is asked for.
struct Counting;
static BYTES: AtomicUsize = AtomicUsize::new(0);
static PIECES: AtomicUsize = AtomicUsize::new(0);

// SAFETY: everything is handed on to the system's own.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        PIECES.fetch_add(1, Ordering::Relaxed);
        // SAFETY: as the caller promises.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: as the caller promises.
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALL: Counting = Counting;

struct Installed(PathBuf);

impl Files for Installed {
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let mut path = self.0.clone();
        for part in name.split('/') {
            let entries = std::fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            path = entries.flatten().map(|entry| entry.path()).find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(part))).ok_or_else(|| format!("{name} is missing"))?;
        }
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// The middle, the highest but one in a hundred, the highest.
fn spread(mut all: Vec<f64>) -> String {
    all.sort_by(f64::total_cmp);
    let at = |part: f64| all[((all.len() - 1) as f64 * part) as usize];
    format!("middle {:.1}, 99 of 100 below {:.1}, longest {:.1} us", at(0.5), at(0.99), at(1.0))
}

#[test]
#[ignore = "by hand: measures"]
fn how_long_copies_and_steps_take() {
    let files = Installed(std::env::var_os("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game").into());
    for path in std::env::var("PLAY").expect("PLAY names recordings").split(',') {
        let recording = std::fs::read(path).unwrap();
        let (mut steps, mut copies, mut size, mut pieces) = (Vec::new(), Vec::new(), 0, 0);
        let mut last = Instant::now();
        let mut is_first = true;
        let (world, count, stop) = play_back(&files, &recording, |world, _| {
            if !std::mem::take(&mut is_first) { steps.push(last.elapsed().as_secs_f64() * 1e6) }
            if steps.len() % 20 == 0 {
                let before = [&BYTES, &PIECES].map(|it| it.load(Ordering::Relaxed));
                let began = Instant::now();
                let copy = world.clone();
                copies.push(began.elapsed().as_secs_f64() * 1e6);
                size = size.max(BYTES.load(Ordering::Relaxed) - before[0] + std::mem::size_of_val(&copy));
                pieces = pieces.max(PIECES.load(Ordering::Relaxed) - before[1]);
            }
            last = Instant::now();
        }).unwrap();
        println!("{path}: {count} steps, {stop:?}, random number at the end {:08x}", world.random.0);
        println!("  a copy: at most {} KB in {pieces} pieces; {}", size / 1024, spread(copies));
        println!("  a step: {}", spread(steps));
    }
}
