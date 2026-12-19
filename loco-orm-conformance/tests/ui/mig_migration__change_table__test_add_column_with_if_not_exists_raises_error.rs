// migration/change_table_test.rb:401 `test_add_column_with_if_not_exists_raises_error`:
// Rails raises `ArgumentError` ("Option if_not_exists will be ignored") for
// `t.string :nickname, if_not_exists: true` inside `change_table`. loco-orm's
// `ColumnBuilder` has no `if_not_exists`, so the call does not compile
// (`Schema::add_column_if_not_exists` is the conditional form).

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.change_table("testings", |t| {
        t.string("nickname").if_not_exists();
    });
}

// probe-expects: E0599
