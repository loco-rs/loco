// migration/invalid_options_test.rb:71 `test_add_column_with_invalid_options`:
// Rails raises `ArgumentError` ("Unknown key: :preccision") for `add_column ...,
// preccision: true`, and for `index: { nema: "test" }`. loco-orm's column and index
// builders have no such option methods, so neither call compiles.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.add_column("test_models", "first_name", |c| {
        c.string().preccision(true);
    });
    s.create_table("my_table", |t| {
        t.string("first_name").index().nema("test");
    });
}
// probe-expects: E0599
