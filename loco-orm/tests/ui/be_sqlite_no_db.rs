use loco_orm::ConnectOptions;

// Rails `test_connection_no_db`: `SQLite3Adapter.new({})` raises ArgumentError. A `ConnectOptions`
// cannot be built without a URL, so the missing database does not compile.
fn main() {
    let _ = ConnectOptions::new();
}
