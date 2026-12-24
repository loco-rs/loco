//! Backtraces for `logger.pretty_backtrace`.
//!
//! The setting is known only once the config is read, when the runtime's
//! threads are already running. Setting `RUST_BACKTRACE` then is not safe
//! (another thread may be reading the environment), so it is a flag here.

use std::{
    backtrace::Backtrace,
    sync::{
        atomic::{AtomicBool, Ordering},
        Once,
    },
};

static PRETTY: AtomicBool = AtomicBool::new(false);

/// Captures backtraces from now on, and prints one when a thread panics, as
/// `RUST_BACKTRACE=1` would.
pub fn enable() {
    static HOOK: Once = Once::new();
    PRETTY.store(true, Ordering::Relaxed);
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            previous(info);
            // With the variable set, the standard hook has printed it.
            if std::env::var_os("RUST_BACKTRACE").is_none_or(|value| value == "0") {
                crate::say::say_err!("stack backtrace:\n{}", Backtrace::force_capture());
            }
        }));
    });
}

/// A backtrace when `logger.pretty_backtrace` or `RUST_BACKTRACE` asks for
/// one, else a disabled one that costs nothing.
pub fn capture() -> Backtrace {
    if PRETTY.load(Ordering::Relaxed) {
        Backtrace::force_capture()
    } else {
        Backtrace::capture()
    }
}
