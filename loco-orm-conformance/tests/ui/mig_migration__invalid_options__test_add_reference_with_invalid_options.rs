// migration/invalid_options_test.rb:47 `test_add_reference_with_invalid_options`:
// Rails raises `ArgumentError` ("Unknown key: :boring_key") for `t.references
// :some_table, boring_key: true` and for `add_reference :some_table, :some_column,
// boring_key: true`. loco-orm's `ReferenceBuilder` has no such option
// method, so the call does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.create_table("my_table", |t| {
        t.references("some_table", "some_tables").boring_key(true);
    });
    s.add_reference("some_table", "some_column", "some_columns").boring_key(true);
}
// probe-expects: E0599
