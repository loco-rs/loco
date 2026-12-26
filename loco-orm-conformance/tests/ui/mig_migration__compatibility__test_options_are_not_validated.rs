// migration/compatibility_test.rb:754 `test_options_are_not_validated`: a `Migration[5.2]`
// column takes an unknown option (`t.string :name, bogus: true`) without raising. The typed
// column builder has no unknown options, so naming one does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.create_table("testings", |t| {
        t.string("name").bogus(true);
    });
}
// probe-expects: E0599
