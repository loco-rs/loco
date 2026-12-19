// migration_test.rb:210 `test_create_table_with_force_and_if_not_exists`:
// Rails raises `ArgumentError` for `create_table(:testings, force: true,
// if_not_exists: true)`. loco-orm's `Schema::create_table(name, f)` has no `force`
// or `if_not_exists` options, so the combination cannot be written.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.create_table("testings", |t| {
        t.force().if_not_exists();
    });
}
// probe-expects: E0599
