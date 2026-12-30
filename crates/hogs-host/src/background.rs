//! Work with the disk for which the picture must not wait: a slow one can take a quarter of a second for one small file.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread::{Builder, JoinHandle};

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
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
