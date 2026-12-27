// index_test.rb:201 `test_valid_index_options`: Rails raises `ArgumentError`
// ("Unknown key: :unqiue") for `add_index :testings, :foo, unqiue: true`. An
// index option is a builder method, so a misspelt one does not compile
// (SPEC §10.3).
use loco_orm::migrate::Schema;

fn up(s: &mut Schema) {
    s.add_index("testings", "foo").unqiue();
}

fn main() {
    let _ = up;
}
// probe-expects: E0599
