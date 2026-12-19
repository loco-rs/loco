// A comment change names both sides: Rails' `change_column_comment :t, :c, "comment"`, which
// cannot be reversed, has no counterpart.
use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.change_column_comment("table", "column", "comment");
}
