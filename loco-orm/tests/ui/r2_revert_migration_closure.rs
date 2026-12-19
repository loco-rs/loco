// `revert_migration` takes a migration (`impl Change`), whose `up` and `down` it
// needs; a closure is a body without a `down`: use `revert(|s| ..)` for that.
use loco_orm::migrate::prelude::*;

fn change(s: &mut Schema) {
    s.revert_migration(&|s: &mut Schema| s.drop_table("horses"));
}

fn main() {
    let _ = change;
}
