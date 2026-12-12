// references_foreign_key_test.rb:126 `test_foreign_keys_cannot_be_added_to_polymorphic_relations_when_creating_the_table`:
// Rails raises `ArgumentError` for `t.references :testing_parent, polymorphic:
// true, foreign_key: true`. `TableBuilder::morph` returns `()` and has no
// foreign key option, so the request does not compile (SPEC §10.3).
use loco_orm::migrate::Schema;

fn up(s: &mut Schema) {
    s.create_table("testings", |t| {
        t.morph("testing_parent").foreign_key(true);
    });
}

fn main() {
    let _ = up;
}
// probe-expects: E0599
