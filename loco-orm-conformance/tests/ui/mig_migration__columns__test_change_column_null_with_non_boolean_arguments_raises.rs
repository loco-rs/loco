// migration/columns_test.rb:341 `test_change_column_null_with_non_boolean_arguments_raises`:
// Rails raises `ArgumentError` for `change_column_null "first_name", from: true, to: false`.
// loco-orm's `Schema::change_column_null(table, name, nullable: bool)` takes a `bool`, so a
// from/to pair does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.change_column_null("test_models", "first_name", (true, false));
}
