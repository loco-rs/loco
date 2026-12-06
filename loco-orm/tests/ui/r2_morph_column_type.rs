// A polymorphic key is `bigint`, `uuid` or `string`: `add_morph`'s builder has no
// other column types, so a `text` key does not compile.
use loco_orm::migrate::prelude::*;

fn change(s: &mut Schema) {
    s.add_morph("comments", "commentable", |m| {
        m.text();
    });
}

fn main() {
    let _ = change;
}
// probe-expects: E0599
