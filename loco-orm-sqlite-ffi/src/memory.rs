//! SQLite's count of the memory it has allocated, turned off.
//!
//! SQLite counts every allocation of the process under one mutex, so connections on several
//! threads wait for each other. The count only serves `sqlite3_memory_used`, `sqlite3_status` and
//! the soft and hard heap limits. SQLite recommends turning it off:
//! <https://www.sqlite.org/compile.html#recommended_compile_time_options>.

use std::sync::OnceLock;

use libsqlite3_sys::{sqlite3_config, SQLITE_CONFIG_MEMSTATUS, SQLITE_OK};

/// Turn the count off for the process, and say whether it is off.
///
/// Call it before anything else of SQLite: SQLite refuses the setting once it is initialized (its
/// first connection does that), and the count then stays on. It asks once per process; later
/// calls return the first call's result.
pub fn turn_off_statistics() -> bool {
    static OFF: OnceLock<bool> = OnceLock::new();
    *OFF.get_or_init(|| {
        // SAFETY: `SQLITE_CONFIG_MEMSTATUS` takes one `c_int` (0 = off), as passed here. The call
        // stores that flag in SQLite's process-wide settings, and only while SQLite is not
        // initialized: afterwards it changes nothing and returns `SQLITE_MISUSE`. loco-orm calls
        // this before its own first use of SQLite, and `OnceLock` lets one thread in. Other code
        // that initializes SQLite at this very moment reads the flag as on or off, both of which
        // it supports, since nothing has been allocated under either yet.
        unsafe { sqlite3_config(SQLITE_CONFIG_MEMSTATUS, 0) == SQLITE_OK }
    })
}
