// date_time_test.rb:10 `ActiveRecord.default_timezone = "UTC"` raises `ArgumentError` (only `:utc` and `:local` are allowed).
// `ConnectOptions::default_timezone` takes a `DefaultTimezone`, so a string is a type error; `DefaultTimezone::Local` / `::Utc` are the two values Rails accepts.

use loco_orm::exec::ConnectOptions;

fn main() {
    let _ = ConnectOptions::new("sqlite::memory:").default_timezone("UTC");
}
