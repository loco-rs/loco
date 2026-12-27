// migration_test.rb:210 `create_table(:testings, force: true, if_not_exists: true)` raises `ArgumentError` (the two cannot be used
// together). Each is a method that makes the table, `create_table_force` and `create_table_if_not_exists`; none answers a
// builder that takes the other.
use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.create_table_if_not_exists("testings", |_| {});
    s.create_table_force("testings", |_| {}).if_not_exists();
}
