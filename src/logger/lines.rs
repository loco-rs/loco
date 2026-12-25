//! Writes the log lines of many threads to one place.
//!
//! `std::io::Stdout` is locked for as long as the write takes, so under load
//! every thread that answers a request waits for the lines of the others. Here
//! a line is added to those not written yet, and the thread that is writing
//! writes them next, all at once. With no other thread writing, a line is out
//! before the event that logged it returns, and a warning or an error always is.
//! Only `std::process::exit` can lose the others, when a thread is writing at
//! that moment: a program that ends by returning waits for it.

use std::{
    io::{self, Write},
    mem,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
};

use tracing::{Level, Metadata};
use tracing_subscriber::fmt::MakeWriter;

/// Bytes that may wait: with more, a thread waits for room, as it would have
/// for the lock.
const MOST: usize = 64 * 1024;

/// A [`MakeWriter`] for `W`. An event is written in one call, so lines are
/// never mixed.
pub struct Lines<W> {
    state: Mutex<State>,
    /// Lines were written.
    written: Condvar,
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
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<W: Write> Lines<W> {
    pub fn new(out: W) -> Self {
        Self {
            state: Mutex::default(),
            written: Condvar::new(),
            out: Mutex::new(out),
        }
    }

    /// Writes `line`, or leaves it to the thread that is writing. `wait`
    /// returns only when it is written.
    fn add(&self, line: &[u8], wait: bool) -> io::Result<()> {
        let mut state = lock(&self.state);
        while state.writing && state.pending.len() >= MOST {
            state = self.wait(state);
        }
        state.pending.extend_from_slice(line);
        state.added += 1;
        let mine = state.added;
        if state.writing && !wait {
            return Ok(());
        }
        let mut result = Ok(());
        // Whoever stops writing leaves nothing behind, unless a thread that
        // waits takes over: one thread is not kept writing for all the others.
        while state.done < mine
            || (!state.writing && !state.pending.is_empty() && state.waiting == 0)
        {
            if state.writing {
                state = self.wait(state);
                continue;
            }
            state.writing = true;
            let spare = mem::take(&mut state.spare);
            let mut lines = mem::replace(&mut state.pending, spare);
            let upto = state.added;
            drop(state);
            let written = lock(&self.out).write_all(&lines);
            result = result.and(written);
            lines.clear();
            lines.shrink_to(MOST);
            state = lock(&self.state);
            state.spare = lines;
            state.done = upto;
            state.writing = false;
            if state.waiting > 0 {
                self.written.notify_all();
            }
        }
        drop(state);
        result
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
}

impl<'a, W: Write + 'a> MakeWriter<'a> for Lines<W> {
    type Writer = Line<'a, W>;

    fn make_writer(&'a self) -> Self::Writer {
        Line {
            lines: self,
            wait: true,
        }
    }

    fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Self::Writer {
        Line {
            lines: self,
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
        sync::{
            mpsc::{channel, Receiver, Sender},
            Arc,
        },
        thread,
        time::Duration,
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
            self.go.recv().unwrap();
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
}
