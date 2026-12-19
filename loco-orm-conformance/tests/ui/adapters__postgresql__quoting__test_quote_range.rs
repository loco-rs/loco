// quoting_test.rb:44 (PostgreSQL) a range whose bounds are strings (`"1,2]'; SELECT * FROM users; --".."a"`) over an
// integer range type. Range bounds are typed: a `PgRange<i64>` takes integers, so the injected text never reaches `quote`.

use loco_orm::pg::PgRange;

fn main() {
    let _range: PgRange<i64> = PgRange::from("1,2]'; SELECT * FROM users; --".."a");
}
