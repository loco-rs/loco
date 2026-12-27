//! Writes the log lines of many threads to one place.
//!
//! `std::io::Stdout` is locked for as long as the write takes, so under load
//! every thread that answers a request waits for the lines of the others. Here
//! a line is added to those not written yet, and one thread writes all of them
//! in one call.
//!
//! While a server runs ([`Lines::batch`]) that is a thread of its own. It
//! writes a line at once when it has written nothing in the last ten
//! milliseconds, and what came in that time together, or 64 KiB as soon as they
//! are there. Before and after, the thread that logs
//! writes, with the lines others add meanwhile.
//!
//! A warning or an error is written before the event that logged it returns.
//! The other lines are lost only when the process is killed, aborts or calls
//! `std::process::exit` in the ten milliseconds before their turn; a panic, a signal
//! the server stops at and a program that returns write them first.

use std::{
    io::{self, Write},
    mem,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use tracing::{Level, Metadata};
use tracing_subscriber::fmt::MakeWriter;

/// Bytes that may wait: with more, a thread writes them itself, or waits for
/// room, as it would have for the lock. No line is dropped.
const MOST: usize = 256 * 1024;

/// Bytes for which the thread of a [`Batch`] does not rest any longer: more in
/// one write would hold up a request on the same core.
const ENOUGH: usize = 64 * 1024;

/// How long the thread of a [`Batch`] rests after a write. Each time it wakes it
/// interrupts requests, which costs them more than the write: a busy server is
/// interrupted a hundred times a second, not once for each line.
const PAUSE: Duration = Duration::from_millis(10);

/// The lines for `W`. An event is added in one call, so lines are never mixed.
pub struct Lines<W> {
    state: Mutex<State>,
    /// Lines were written.
    written: Condvar,
    /// There is a line for the thread of a [`Batch`], or [`ENOUGH`] of them, or
    /// it has to end.
    wake: Condvar,
    pause: Duration,
    out: Mutex<W>,
}

#[derive(Default)]
struct State {
    /// Lines to be written, in order.
    pending: Vec<u8>,
    /// The memory `pending` had before.
    spare: Vec<u8>,
    writing: bool,
    /// How many events were added, and how many of them were written.
    added: u64,
    done: u64,
    /// Threads waiting for `written`.
    waiting: usize,
    /// A [`Batch`] is there to write.
    batching: bool,
    /// Its thread waits for `wake`.
    idle: bool,
    /// Why its last write failed, for the next event to tell.
    failed: Option<io::Error>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<W: Write> Lines<W> {
    pub fn new(out: W) -> Self {
        Self {
            state: Mutex::default(),
            written: Condvar::new(),
            wake: Condvar::new(),
            pause: PAUSE,
            out: Mutex::new(out),
        }
    }

    /// Writes `line`, or leaves it to the thread that writes. `wait` returns
    /// only when it is written.
    pub fn add(&self, line: &[u8], wait: bool) -> io::Result<()> {
        let mut state = lock(&self.state);
        while state.writing && state.pending.len() >= MOST {
            state = self.wait(state);
        }
        let before = state.pending.len();
        state.pending.extend_from_slice(line);
        state.added += 1;
        if !wait && (state.writing || (state.batching && state.pending.len() < MOST)) {
            let enough = before < ENOUGH && state.pending.len() >= ENOUGH;
            let wake = mem::take(&mut state.idle) || enough;
            let failed = state.failed.take();
            drop(state);
            if wake {
                self.wake.notify_one();
            }
            return failed.map_or(Ok(()), Err);
        }
        let mine = state.added;
        self.write_up_to(state, mine)
    }

    /// Writes what was added before the call.
    pub fn flush(&self) -> io::Result<()> {
        let state = lock(&self.state);
        let last = state.added;
        self.write_up_to(state, last)
    }

    /// Returns when the first `mine` events are written, by any thread.
    fn write_up_to<'a>(&'a self, mut state: MutexGuard<'a, State>, mine: u64) -> io::Result<()> {
        let mut result = Ok(());
        // Whoever stops writing leaves nothing behind, unless another thread
        // takes over: one thread is not kept writing for all the others.
        while state.done < mine
            || (!state.writing
                && !state.pending.is_empty()
                && state.waiting == 0
                && !state.batching)
        {
            if state.writing {
                state = self.wait(state);
                continue;
            }
            let written;
            (state, written) = self.write(state);
            result = result.and(written);
        }
        drop(state);
        result
    }

    /// Writes all that is pending, when no other thread is writing.
    fn write<'a>(
        &'a self,
        mut state: MutexGuard<'a, State>,
    ) -> (MutexGuard<'a, State>, io::Result<()>) {
        state.writing = true;
        let spare = mem::take(&mut state.spare);
        let mut lines = mem::replace(&mut state.pending, spare);
        let upto = state.added;
        drop(state);
        let written = lock(&self.out).write_all(&lines);
        lines.clear();
        lines.shrink_to(MOST);
        let mut state = lock(&self.state);
        state.spare = lines;
        state.done = upto;
        state.writing = false;
        if state.waiting > 0 {
            self.written.notify_all();
        }
        (state, written)
    }

    fn wait<'a>(&self, mut state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        state.waiting += 1;
        let mut state = self
            .written
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner);
        state.waiting -= 1;
        state
    }

    /// What the thread of a [`Batch`] does.
    #[allow(
        clippy::significant_drop_tightening,
        reason = "each wait takes the guard and gives it back"
    )]
    fn write_batches(&self) {
        let mut state = lock(&self.state);
        while state.batching {
            if state.pending.is_empty() {
                state.idle = true;
                state = self
                    .wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
                state.idle = false;
            } else if state.writing {
                state = self.wait(state);
            } else {
                let written;
                (state, written) = self.write(state);
                if let Err(error) = written {
                    state.failed = Some(error);
                }
                (state, _) = self
                    .wake
                    .wait_timeout_while(state, self.pause, |state| {
                        state.batching && state.pending.len() < ENOUGH
                    })
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
    }
}

impl<W: Write + Send + 'static> Lines<W> {
    /// Leaves the writing to a thread until the [`Batch`] is dropped. `None`
    /// when there is one, or no thread can be started.
    pub fn batch(self: &Arc<Self>) -> Option<Batch<W>> {
        if mem::replace(&mut lock(&self.state).batching, true) {
            return None;
        }
        let lines = Arc::clone(self);
        let thread = thread::Builder::new()
            .name("log".to_string())
            .spawn(move || lines.write_batches());
        let batch = Batch {
            lines: Arc::clone(self),
            thread: thread.ok(),
        };
        batch.thread.is_some().then_some(batch)
    }
}

/// While it lives, a thread writes the lines.
pub struct Batch<W: Write> {
    lines: Arc<Lines<W>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl<W: Write> Drop for Batch<W> {
    fn drop(&mut self) {
        lock(&self.lines.state).batching = false;
        self.lines.wake.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = self.lines.flush();
    }
}

/// A [`MakeWriter`] for [`Lines`].
pub struct Shared<W>(pub Arc<Lines<W>>);

impl<'a, W: Write + 'a> MakeWriter<'a> for Shared<W> {
    type Writer = Line<'a, W>;

    fn make_writer(&'a self) -> Self::Writer {
        Line {
            lines: &self.0,
            wait: true,
        }
    }

    fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Self::Writer {
        Line {
            lines: &self.0,
            // What says why a process ends is out before it can end.
            wait: *meta.level() <= Level::WARN,
        }
    }
}

/// The writer of one event.
pub struct Line<'a, W> {
    lines: &'a Lines<W>,
    wait: bool,
}

impl<W: Write> Write for Line<'_, W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.write_all(data)?;
        Ok(data.len())
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        self.lines.add(data, self.wait)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::mpsc::{channel, Receiver, Sender},
        time::Instant,
    };

    use super::*;

    /// Tells what is written, and goes on when it is told to.
    struct Slow {
        written: Sender<String>,
        go: Receiver<()>,
    }

    impl Write for Slow {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.written
                .send(String::from_utf8(data.to_vec()).unwrap())
                .unwrap();
            // Not for ever: a test that fails would never end.
            let _ = self.go.recv_timeout(Duration::from_secs(10));
            Ok(data.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn slow() -> (Arc<Lines<Slow>>, Receiver<String>, Sender<()>) {
        let (written, seen) = channel();
        let (go, told) = channel();
        let lines = Lines::new(Slow { written, go: told });
        (Arc::new(lines), seen, go)
    }

    fn start(lines: &Arc<Lines<Slow>>, line: &str, wait: bool) -> thread::JoinHandle<()> {
        let (lines, line) = (Arc::clone(lines), line.to_string());
        thread::spawn(move || lines.add(line.as_bytes(), wait).unwrap())
    }

    #[test]
    fn lines_added_during_a_write_are_written_next_all_at_once() {
        let (lines, seen, go) = slow();
        let first = start(&lines, "a\n", false);
        assert_eq!(seen.recv().unwrap(), "a\n");
        // Neither waits for the write that is going on.
        lines.add(b"b\n", false).unwrap();
        lines.add(b"c\n", false).unwrap();
        go.send(()).unwrap();
        assert_eq!(seen.recv().unwrap(), "b\nc\n");
        go.send(()).unwrap();
        first.join().unwrap();
        assert!(lock(&lines.state).pending.is_empty());
    }

    #[test]
    fn a_line_that_waits_is_written_when_the_call_returns() {
        let (lines, seen, go) = slow();
        let first = start(&lines, "a\n", false);
        seen.recv().unwrap();
        let error = start(&lines, "error\n", true);
        while lock(&lines.state).waiting == 0 {
            thread::yield_now();
        }
        // Left behind for whoever writes next.
        lines.add(b"b\n", false).unwrap();
        go.send(()).unwrap();
        first.join().unwrap();
        assert_eq!(seen.recv().unwrap(), "error\nb\n");
        thread::sleep(Duration::from_millis(20));
        assert!(!error.is_finished());
        go.send(()).unwrap();
        error.join().unwrap();
    }

    #[test]
    fn a_thread_waits_for_room() {
        let (lines, seen, go) = slow();
        let first = start(&lines, "a\n", false);
        seen.recv().unwrap();
        let full = "x".repeat(MOST);
        lines.add(full.as_bytes(), false).unwrap();
        let waits = start(&lines, "b\n", false);
        while lock(&lines.state).waiting == 0 {
            thread::yield_now();
        }
        assert_eq!(lock(&lines.state).pending.len(), MOST);
        for _ in 0..2 {
            go.send(()).unwrap();
        }
        first.join().unwrap();
        waits.join().unwrap();
        let rest: String = seen.try_iter().collect();
        assert_eq!(rest, full + "b\n");
    }

    #[test]
    fn many_threads_lose_no_line_and_keep_their_own_order() {
        let lines = Lines::new(Vec::new());
        thread::scope(|scope| {
            for thread in 0..8 {
                let lines = &lines;
                scope.spawn(move || {
                    for n in 0..2000 {
                        let line = format!("{thread} {n}\n");
                        lines.add(line.as_bytes(), n % 7 == 0).unwrap();
                    }
                });
            }
        });
        let out = String::from_utf8(lines.out.into_inner().unwrap()).unwrap();
        for thread in 0..8 {
            let own: Vec<_> = out
                .lines()
                .filter_map(|line| line.strip_prefix(&format!("{thread} ")))
                .collect();
            let want: Vec<_> = (0..2000).map(|n| n.to_string()).collect();
            assert_eq!(own, want);
        }
        assert_eq!(out.lines().count(), 16_000);
    }

    #[test]
    fn a_batch_writes_a_lone_line_at_once_and_the_next_ones_together() {
        let (lines, seen, go) = slow();
        let batch = lines.batch().unwrap();
        assert!(lines.batch().is_none());
        for _ in 0..3 {
            while !lock(&lines.state).idle {
                thread::yield_now();
            }
            // Returns while the thread is in the middle of the write.
            lines.add(b"a\n", false).unwrap();
            assert_eq!(seen.recv().unwrap(), "a\n");
            lines.add(b"b\n", false).unwrap();
            lines.add(b"c\n", false).unwrap();
            go.send(()).unwrap();
            assert_eq!(seen.recv().unwrap(), "b\nc\n");
            go.send(()).unwrap();
        }
        drop(batch);
        assert!(lines.batch().is_some());
    }

    #[test]
    fn a_batch_rests_until_enough_lines_wait() {
        let (mut lines, seen, go) = slow();
        Arc::get_mut(&mut lines).unwrap().pause = Duration::from_secs(3600);
        let batch = lines.batch().unwrap();
        lines.add(b"a\n", false).unwrap();
        assert_eq!(seen.recv().unwrap(), "a\n");
        go.send(()).unwrap();
        lines.add(b"b\n", false).unwrap();
        assert!(seen.recv_timeout(Duration::from_millis(50)).is_err());
        let many = "x".repeat(ENOUGH);
        lines.add(many.as_bytes(), false).unwrap();
        let told = seen.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(told, format!("b\n{many}"));
        go.send(()).unwrap();
        // The end does not wait for the pause either.
        lines.add(b"c\n", false).unwrap();
        go.send(()).unwrap();
        drop(batch);
        assert_eq!(seen.recv().unwrap(), "c\n");
    }

    #[test]
    fn an_error_is_written_during_a_batch_when_the_call_returns() {
        let lines = Arc::new(Lines::new(Vec::new()));
        let batch = lines.batch().unwrap();
        for n in 1..200 {
            lines.add(b"info\n", false).unwrap();
            lines.add(b"error\n", true).unwrap();
            assert_eq!(lock(&lines.out).len(), n * 11);
        }
        drop(batch);
    }

    #[test]
    fn a_batch_that_ends_has_written_every_line() {
        for _ in 0..50 {
            let lines = Arc::new(Lines::new(Vec::new()));
            let batch = lines.batch().unwrap();
            thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(|| (0..100).for_each(|_| lines.add(b"x\n", false).unwrap()));
                }
            });
            drop(batch);
            assert_eq!(lock(&lines.out).len(), 800);
            lines.add(b"y\n", false).unwrap();
            assert_eq!(lock(&lines.out).len(), 802);
        }
    }

    #[test]
    fn a_full_batch_makes_a_thread_wait_and_drops_nothing() {
        let (lines, seen, go) = slow();
        let batch = lines.batch().unwrap();
        lines.add(b"a\n", false).unwrap();
        seen.recv().unwrap();
        let full = "x".repeat(MOST);
        lines.add(full.as_bytes(), false).unwrap();
        let waits = start(&lines, "b\n", false);
        while lock(&lines.state).waiting == 0 {
            thread::yield_now();
        }
        assert_eq!(lock(&lines.state).pending.len(), MOST);
        for _ in 0..3 {
            let _ = go.send(());
        }
        waits.join().unwrap();
        drop(batch);
        let rest: String = seen.try_iter().collect();
        assert_eq!(rest, full + "b\n");
    }

    #[test]
    fn a_failed_write_of_a_batch_is_told_by_the_next_event() {
        struct Closed;
        impl Write for Closed {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let lines = Arc::new(Lines::new(Closed));
        let _batch = lines.batch().unwrap();
        let since = Instant::now();
        while lines.add(b"x\n", false).is_ok() {
            assert!(since.elapsed() < Duration::from_secs(10));
            thread::yield_now();
        }
    }
}
