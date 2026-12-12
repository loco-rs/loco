// sqlite3/sqlite3_adapter_test.rb:134 `SQLite3Adapter.new(timeout: "usa").connect!` raises. The
// timeout is a `Duration` (`ConnectOptions::acquire_timeout`): a string is not one.

use loco_orm::ConnectOptions;

fn main() {
    let _ = ConnectOptions::new("sqlite::memory:").acquire_timeout("usa");
}
// probe-expects: E0308
