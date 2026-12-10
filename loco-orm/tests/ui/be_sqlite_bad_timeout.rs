use loco_orm::ConnectOptions;

// Rails `test_bad_timeout`: `timeout: "usa"` raises TypeError at connect. The lock timeout is an
// `Option<Duration>`, so a string does not compile.
fn main() {
    let _ = ConnectOptions::new("sqlite::memory:").lock_timeout("usa");
}
