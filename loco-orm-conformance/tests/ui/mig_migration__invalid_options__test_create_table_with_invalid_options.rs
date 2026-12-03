// migration/invalid_options_test.rb:119 `test_create_table_with_invalid_options`:
// Rails raises `ArgumentError` ("Unknown key: :idd") for `create_table "my_table",
// idd: false`. loco-orm's `Schema::create_table(name, f)` takes no options, so the
// extra argument does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.create_table("my_table", false, |_t| {});
}
