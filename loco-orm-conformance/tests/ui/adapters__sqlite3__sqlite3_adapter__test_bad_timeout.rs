// sqlite3/sqlite3_adapter_test.rb:134 `SQLite3Adapter.new(timeout: "usa").connect!` raises. The
// timeout is SQLite's busy timeout, an `Option<Duration>` (`ConnectOptions::lock_timeout`): a string
// is not one.

use loco_orm::ConnectOptions;

fn main() {
    let _ = ConnectOptions::new("sqlite::memory:").lock_timeout(Some("usa"));
}
// probe-expects: E0308
