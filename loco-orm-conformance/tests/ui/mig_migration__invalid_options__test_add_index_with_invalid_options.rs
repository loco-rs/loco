// migration/invalid_options_test.rb:95 `test_add_index_with_invalid_options`:
// Rails raises `ArgumentError` ("Unknown key: :nema") for `add_index ..., nema:
// "my_index"`. loco-orm's `IndexBuilder` has no such option method, so the call does
// not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.add_index("test_models", "first_name").nema("my_index");
}
// probe-expects: E0599
