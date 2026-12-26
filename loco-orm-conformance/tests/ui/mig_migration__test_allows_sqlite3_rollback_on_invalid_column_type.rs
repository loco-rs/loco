// migration_test.rb:951 `test_allows_sqlite3_rollback_on_invalid_column_type`:
// Rails creates a column of the unknown type `:bar` (`t.column :foo, :bar`) and then
// removes it. loco-orm's column types are a closed set of builder methods, so the
// unknown type does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.create_table("something", |t| {
        t.bar("foo");
    });
}
// probe-expects: E0599
