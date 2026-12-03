// migration/columns_test.rb:404 `test_add_column_without_column_name`:
// Rails raises `ArgumentError` ("Missing column name(s) for timestamp") for a bare
// `t.timestamp`. loco-orm's `TableBuilder::timestamp(name)` takes the name, so the
// call does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.create_table("my_table", |t| {
        t.timestamp();
    });
}
