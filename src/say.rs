//! The lines the framework prints for a person: the boot banner, tables and
//! progress. Built without the `cli` feature too, since boot prints as well;
//! `crate::cli::output` has the public functions.

use std::{
    fmt,
    io::Write as _,
    sync::atomic::{AtomicBool, Ordering},
};

/// Every line [`say!`] printed, for the `output` field of a `--json` reply.
#[cfg(feature = "cli")]
static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The lines `say!` has printed so far.
#[cfg(feature = "cli")]
#[must_use]
pub fn said() -> Vec<String> {
    SAID.lock().map(|s| s.clone()).unwrap_or_default()
}

static JSON_MODE: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "cli")]
pub fn set_json_mode(json: bool) {
    JSON_MODE.store(json, Ordering::Relaxed);
}

/// Whether the command runs under `--json`.
#[must_use]
pub fn json_mode() -> bool {
    JSON_MODE.load(Ordering::Relaxed)
}

/// Human-readable progress or tables a command prints while it works:
/// stdout normally, stderr under `--json`. Use it instead of `println!` in
/// anything a CLI command calls.
pub fn say_args(args: fmt::Arguments<'_>) {
    #[cfg(feature = "cli")]
    if let Ok(mut said) = SAID.lock()
        && said.len() < 10_000
    {
        said.push(args.to_string());
    }
    // A closed pipe (`| head`) is not a reason to fail, or to panic.
    if json_mode() {
        let _ = writeln!(std::io::stderr().lock(), "{args}");
    } else {
        let _ = writeln!(std::io::stdout().lock(), "{args}");
    }
}

/// `eprintln!` for a line whose reader may have gone away (`2>&1 | head`).
macro_rules! say_err {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr().lock(), $($arg)*);
    }};
}
pub(crate) use say_err;

/// `println!` for output that must not reach stdout under `--json`.
macro_rules! say {
    () => { $crate::say::say_args(format_args!("")) };
    ($($arg:tt)*) => { $crate::say::say_args(format_args!($($arg)*)) };
}
pub(crate) use say;
