//! Log lines written by a thread of their own.
//!
//! The threads that make a frame say lines too, and the log is a file on whatever drive the player
//! chose: on a hard drive busy with other writes, one line can wait for seconds. So while the title
//! runs a line goes to memory and the thread here writes it. [`finish`] comes before every end of
//! the process that is ours to see, so the last lines are in the log then; after it, as before
//! [`start`], a line is written where it is said.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

/// The lines' room in memory: hours of the log. What does not fit is dropped and counted.
const ROOM: usize = 16 << 20;
/// How long [`finish`] waits for the drive.
const LAST_WAIT: Duration = Duration::from_secs(3);

static LINES: Lines = Lines::new();

/// Lines on their way to the log.
struct Lines {
    /// Whether lines are kept here for the writer.
    on: AtomicBool,
    kept: Mutex<Kept>,
    wake: Condvar,
}

struct Kept {
    lines: VecDeque<Vec<u8>>,
    bytes: usize,
    /// Lines dropped since the writer last said so.
    dropped: u64,
    /// The writer has taken lines that are not written yet.
    writing: bool,
}

impl Lines {
    const fn new() -> Self {
        Self {
            on: AtomicBool::new(false),
            kept: Mutex::new(Kept { lines: VecDeque::new(), bytes: 0, dropped: 0, writing: false }),
            wake: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Keeps `line` for the writer; false where it is the caller's to write.
    fn keep(&self, line: &[u8]) -> bool {
        // Relaxed: a line said as the state changes may go either way.
        if !self.on.load(Ordering::Relaxed) {
            return false;
        }
        let mut kept = self.lock();
        if kept.bytes + line.len() > ROOM {
            kept.dropped += 1;
        } else {
            kept.bytes += line.len();
            kept.lines.push_back(line.to_vec());
        }
        drop(kept);
        self.wake.notify_one();
        true
    }

    /// Writes the lines kept now to `to`, waiting for one where there is none. The lock is not held
    /// while the drive is waited for.
    fn write_once(&self, to: &mut impl Write) {
        let (lines, dropped) = {
            let mut kept = self.lock();
            while kept.lines.is_empty() && kept.dropped == 0 {
                kept = self.wake.wait(kept).unwrap_or_else(|e| e.into_inner());
            }
            kept.writing = true;
            kept.bytes = 0;
            (std::mem::take(&mut kept.lines), std::mem::take(&mut kept.dropped))
        };
        for line in lines {
            let _ = to.write_all(&line);
        }
        if dropped > 0 {
            crate::out::line(to, format_args!("log: {dropped} lines dropped, the drive did not keep up"));
        }
        self.lock().writing = false;
    }

    /// Ends the keeping, then [`Lines::settle`].
    fn finish(&self, limit: Duration) -> bool {
        !self.on.swap(false, Ordering::Relaxed) || self.settle(limit)
    }

    /// Waits at most `limit` for what is kept to be written; whether it was.
    /// It never waits for the lock itself: a thread that crashed can hold it.
    fn settle(&self, limit: Duration) -> bool {
        let began = Instant::now();
        loop {
            let done = match self.kept.try_lock() {
                Ok(kept) => kept.lines.is_empty() && !kept.writing,
                Err(TryLockError::Poisoned(e)) => {
                    let kept = e.into_inner();
                    kept.lines.is_empty() && !kept.writing
                }
                Err(TryLockError::WouldBlock) => false,
            };
            if done || began.elapsed() >= limit {
                return done;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// From here on the log's lines are written by a thread of their own.
pub fn start() {
    if LINES.on.load(Ordering::Relaxed) {
        return;
    }
    let started = std::thread::Builder::new().name("victyx-log".into()).spawn(|| {
        loop {
            LINES.write_once(&mut std::io::stderr());
        }
    });
    LINES.on.store(started.is_ok(), Ordering::Relaxed);
}

/// The lines said so far are in the log after this, or the drive has not taken them for
/// [`LAST_WAIT`]: for the moment before the process ends.
pub fn finish() {
    LINES.finish(LAST_WAIT);
}

/// As [`finish`], where the process may go on (a panic that is caught).
pub fn settle() {
    LINES.settle(LAST_WAIT);
}

/// The log's writer for `tracing`, which writes each line whole.
pub(crate) struct Log;

impl Write for Log {
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        if !LINES.keep(line) {
            std::io::stderr().write_all(line)?;
        }
        Ok(line.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Lines, ROOM};
    use std::io::Write;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::Duration;

    /// A drive that takes a write only when it is told to.
    struct Slow {
        reached: Sender<()>,
        go: Receiver<()>,
        wrote: Vec<u8>,
    }

    impl Write for Slow {
        fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
            let _ = self.reached.send(());
            let _ = self.go.recv();
            self.wrote.extend_from_slice(line);
            Ok(line.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn on() -> Lines {
        let lines = Lines::new();
        lines.on.store(true, Ordering::Relaxed);
        lines
    }

    #[test]
    fn a_line_is_kept_while_the_drive_takes_the_one_before() {
        let lines = on();
        let (reached, at_drive) = channel();
        let (let_go, go) = channel();
        assert!(lines.keep(b"first\n"));
        std::thread::scope(|s| {
            let writer = s.spawn(|| {
                let mut to = Slow { reached, go, wrote: Vec::new() };
                lines.write_once(&mut to);
                lines.write_once(&mut to);
                to.wrote
            });
            at_drive.recv().unwrap();
            // The drive holds the first line: the second is taken all the same, and is not lost.
            assert!(lines.keep(b"second\n"));
            assert!(!lines.finish(Duration::ZERO), "two lines are not written yet");
            let_go.send(()).unwrap();
            let_go.send(()).unwrap();
            assert_eq!(writer.join().unwrap(), b"first\nsecond\n");
        });
    }

    #[test]
    fn after_the_finish_a_line_is_the_callers_to_write() {
        let lines = on();
        assert!(lines.keep(b"kept\n"));
        let mut to = Vec::new();
        lines.write_once(&mut to);
        assert!(lines.finish(Duration::ZERO));
        assert!(!lines.keep(b"late\n"));
        assert_eq!(to, b"kept\n");
    }

    #[test]
    fn lines_past_the_room_are_counted_in_the_log() {
        let lines = on();
        assert!(lines.keep(&vec![b'x'; ROOM]));
        assert!(lines.keep(b"too much\n"));
        let mut to = Vec::new();
        lines.write_once(&mut to);
        assert!(to[ROOM..].starts_with(b"log: 1 lines dropped"));
    }
}
