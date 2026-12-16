// migration/compatibility_test.rb:571 `change_column_null :testings, :name, from: true, to:
// false` raises ("change_column_null expects a boolean value"). `Schema::change_column_null` takes a
// `bool`, so a from/to pair does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.change_column_null("testings", "name", (true, false));
}
