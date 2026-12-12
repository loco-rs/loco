// A `join_table` builder is one operation: `.create` consumes it, so the same
// builder cannot also `.drop` (or create a second table).
use loco_orm::migrate::prelude::*;

fn change(s: &mut Schema) {
    let books_tags = s.join_table("books", "tags").table_name("taggings");
    books_tags.create(|_| {});
    books_tags.drop(|_| {});
}

fn main() {
    let _ = change;
}
