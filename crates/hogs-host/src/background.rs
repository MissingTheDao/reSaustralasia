//! Work for which the picture must not wait: with the disk, where a slow one can take a quarter of a second for one small file, and the painting of what the
//! next battle will show.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{Builder, JoinHandle};

use hogs_formats::Files;
use hogs_render::scene::fine::Fineness;
use hogs_render::pages::stand::Order;
use hogs_render::scene::finer_pigs::{self, PigDetail};
use hogs_render::scene::prepare;
use hogs_sim::campaign::{load, map_name, Choice};
use hogs_sim::chance::Recipe;

use crate::journal;

/// Where a play is written down, by a thread of its own. If that does not work, as on a full disk, the battle goes on all the same, and only cannot
/// be watched later. Whoever drops it waits until everything is on the disk.
#[derive(Default)]
pub struct Paper {
    /// Nothing: nobody writes.
    tell: Option<Sender<Vec<u8>>>,
    writer: Option<JoinHandle<()>>,
}

impl Paper {
    pub fn on(mut out: impl Write + Send + 'static) -> Paper {
        let (tell, told) = channel::<Vec<u8>>();
        let write = move || {
            for bytes in told {
                if let Err(e) = out.write_all(&bytes).and_then(|()| out.flush()) {
                    journal::note(&format!("this battle is not written down any further: {e}"));
                    // Nobody listens from now on, and what comes is lost.
                    return;
                }
            }
        };
        match Builder::new().name("recording".into()).spawn(write) {
            Ok(writer) => Paper { tell: Some(tell), writer: Some(writer) },
            Err(e) => {
                journal::note(&format!("this battle is not written down: {e}"));
                Paper::default()
            }
        }
    }
}

impl Write for Paper {
    /// Never fails and never waits.
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.tell.as_ref().is_some_and(|tell| tell.send(bytes.to_vec()).is_err()) {
            self.tell = None;
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for Paper {
    fn drop(&mut self) {
        self.tell = None;
        if let Some(writer) = self.writer.take() {
            // It cannot panic: it only writes.
            let _ = writer.join();
        }
    }
}

/// Reads files once and throws away what is in them: the system keeps them in its memory for a while, and whoever needs one of them then does not wait
/// for the disk. If the system has no room for that, it is as if nobody had read ahead.
///
/// That is all: whoever needs a file still reads it at the moment it is needed. The battle counts how long a line of speech is, so a line that came
/// later because of the disk would make another battle.
pub struct Ahead(Arc<AtomicBool>);

impl Ahead {
    /// In this order, one after the other. What is not there is passed over: whoever needs it says so.
    pub fn read(files: Vec<PathBuf>) -> Ahead {
        let stops = Arc::new(AtomicBool::new(false));
        let is_over = stops.clone();
        let read = move || {
            for file in files {
                if is_over.load(Ordering::Relaxed) {
                    return;
                }
                let _ = std::fs::File::open(file).and_then(|mut file| std::io::copy(&mut file, &mut std::io::sink()));
            }
        };
        // Without the thread it is as before.
        let _ = Builder::new().name("reads ahead".into()).spawn(read);
        Ahead(stops)
    }
}

/// It ends with the file it is reading, and nobody waits for that.
impl Drop for Ahead {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// What is finer than in the files: whether there are lamps, and how the ground and the pigs are made.
pub type Finer = (bool, Option<Fineness>, Option<PigDetail>);

/// What the picture of a battle depends on.
#[derive(Debug, Clone, PartialEq)]
struct Subject {
    mission: i32,
    recipe: Option<Recipe>,
    nations: Vec<i32>,
    finer: Finer,
}

/// Without a subject a battle goes on with it.
type Job = (Option<Subject>, Arc<AtomicBool>);

/// Begins to paint the ground and the pigs of the next battle as soon as somebody knows which one it will be. Nobody waits for it: the battle begins with what is
/// there, and the rest comes while it goes on. All copies of it paint the same picture.
#[derive(Clone)]
pub struct Brush {
    files: Arc<dyn Files + Send + Sync>,
    now: Arc<Mutex<Option<Job>>>,
}

impl Brush {
    pub fn new(files: impl Files + Send + Sync + 'static) -> Brush {
        Brush { files: Arc::new(files), now: Arc::default() }
    }

    /// This will be the next battle, and no other.
    pub fn paint(&self, choice: &Choice, finer: Finer) {
        let nations = choice.squads.iter().map(|squad| squad.nation).collect();
        let subject = Subject { mission: choice.mission, recipe: choice.recipe.clone(), nations, finer };
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        if now.as_ref().is_some_and(|(its, _)| its.as_ref() == Some(&subject)) {
            return;
        }
        if let Some((_, stops)) = now.take() {
            stops.store(true, Ordering::Relaxed);
        }
        if (finer.1, finer.2) == (None, None) {
            return;
        }
        let stops = Arc::new(AtomicBool::new(false));
        *now = Some((Some(subject), stops.clone()));
        let (files, choice) = (self.files.clone(), choice.clone());
        let paint = move || match (map_name(choice.mission), load(&*files, &choice)) {
            (Some(map), Ok(world)) => prepare(&*files, map, &world, finer.0, (finer.1, finer.2), &stops),
            // The battle will say the same.
            (_, world) => journal::note(&format!("nothing is painted ahead: {:?}", world.err())),
        };
        // Without the thread the battle has the pigs of the files and begins with its ground by itself.
        let _ = Builder::new().name("paints ahead".into()).spawn(paint);
    }

    /// The battle has begun and takes what is made for it. The next one is painted anew, even if it is the same.
    pub fn is_fetched(&self) {
        if let Some((subject, _)) = self.now.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            *subject = None;
        }
    }

    /// Dresses the pigs of a page that shows lesser ones meanwhile.
    pub fn dress(&self, (nations, detail, wash, is_over): Order) {
        let files = self.files.clone();
        let _ = Builder::new().name("dresses pigs".into()).spawn(move || finer_pigs::prepare(&*files, &nations, detail, &wash, &is_over));
    }
}

/// How much memory this PC has, if it says so.
#[cfg(target_os = "linux")]
pub fn memory() -> Option<u64> {
    let all = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kilobytes: u64 = all.lines().find_map(|line| line.strip_prefix("MemTotal:"))?.split_whitespace().next()?.parse().ok()?;
    Some(kilobytes * 1024)
}

#[cfg(windows)]
pub fn memory() -> Option<u64> {
    /// `MEMORYSTATUSEX` of Windows.
    #[repr(C)]
    #[derive(Default)]
    struct Status {
        length: u32,
        load: u32,
        /// The first is all the memory there is.
        sizes: [u64; 7],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }
    let mut status = Status { length: size_of::<Status>() as u32, ..Status::default() };
    // SAFETY: the structure is the one Windows describes and says how long it is.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.sizes[0])
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn memory() -> Option<u64> {
    None
}

/// How much memory a graphics card has for itself, where the system says so: on Linux with cards by AMD.
pub fn memory_of_card([vendor, device]: [u32; 2]) -> Option<u64> {
    let number = |file: PathBuf| std::fs::read_to_string(file).ok().and_then(|text| u32::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok());
    std::fs::read_dir("/sys/class/drm").ok()?.flatten().map(|card| card.path().join("device")).find_map(|card| {
        let is_it = number(card.join("vendor")) == Some(vendor) && number(card.join("device")) == Some(device);
        is_it.then(|| std::fs::read_to_string(card.join("mem_info_vram_total")).ok()?.trim().parse().ok()).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A disk on which every write takes so long. After so many writes it is full.
    struct Slow {
        takes: Duration,
        left: usize,
        written: Arc<Mutex<Vec<u8>>>,
    }

    impl Write for Slow {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            std::thread::sleep(self.takes);
            self.left = self.left.checked_sub(1).ok_or(std::io::ErrorKind::StorageFull)?;
            self.written.lock().unwrap().extend(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_slow_disk_is_waited_for_only_at_the_end() {
        let written = Arc::new(Mutex::new(Vec::new()));
        let mut paper = Paper::on(Slow { takes: Duration::from_millis(60), left: 9, written: written.clone() });
        let start = Instant::now();
        (0..5u8).for_each(|i| paper.write_all(&[i; 300]).unwrap());
        paper.flush().unwrap();
        assert!(start.elapsed() < Duration::from_millis(50), "{:?}", start.elapsed());
        drop(paper);
        assert_eq!(*written.lock().unwrap(), (0..5u8).flat_map(|i| [i; 300]).collect::<Vec<_>>(), "all of it, and in order");
    }

    #[test]
    fn a_full_disk_keeps_what_was_there_and_nobody_notices() {
        let written = Arc::new(Mutex::new(Vec::new()));
        let mut paper = Paper::on(Slow { takes: Duration::ZERO, left: 2, written: written.clone() });
        for i in 0..100u8 {
            paper.write_all(&[i]).unwrap();
            std::thread::sleep(Duration::from_micros(200));
        }
        assert!(paper.tell.is_none(), "it has given up");
        drop(paper);
        assert_eq!(*written.lock().unwrap(), [0, 1]);
    }
}
