// `change_default` takes both the old and the new default (D76.2): Rails' two-argument
// `change_column_default(table, column, value)` is irreversible, so Loco has no such
// spelling, in `Schema` or in `change_table`.

use loco_orm::migrate::prelude::*;

fn change(s: &mut Schema) {
    s.change_column_default("posts", "votes", 1);
    s.change_table("posts", |t| {
        t.change_default("votes", 1);
    });
}

fn main() {
    let mut s = Schema::new();
    change(&mut s);
}
