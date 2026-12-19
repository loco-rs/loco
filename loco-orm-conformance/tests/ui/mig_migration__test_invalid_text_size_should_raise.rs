// migration_test.rb:1018 `test_invalid_text_size_should_raise`:
// Rails (MySQL) raises `ArgumentError` for `t.text :bigtext, size: 0xfffffffff`.
// loco-orm's `text` column has no `size` option (PostgreSQL and SQLite have one
// text type), so the call does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.create_table("test_text_sizes", |t| {
        t.text("bigtext").size(0xf_ffff_ffff_u64);
    });
}
// probe-expects: E0599
