// migration/invalid_options_test.rb:107 `test_change_column_with_invalid_options`:
// Rails raises `ArgumentError` ("Unknown key: :liimit") for `change_column "posts",
// "title", :text, liimit: true`. loco-orm's `ColumnBuilder` has no such option
// method, so the call does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.change_column("posts", "title", |c| {
        c.text().liimit(true);
    });
}
// probe-expects: E0599
