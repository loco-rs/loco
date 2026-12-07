// migration/change_table_test.rb:393 `test_remove_column_with_if_exists_raises_error`:
// Rails raises `ArgumentError` ("Option if_exists will be ignored") for
// `t.remove :name, if_exists: true` inside `change_table`. loco-orm's
// `TableBuilder::remove(name)` returns nothing to put an option on, so the call does
// not compile (`Schema::remove_column_if_exists` is the conditional form).

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.change_table("testings", |t| {
        t.remove("name").if_exists();
    });
}

// probe-expects: E0599
