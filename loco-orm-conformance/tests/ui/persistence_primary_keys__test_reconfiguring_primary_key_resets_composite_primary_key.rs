// primary_keys_test.rb:259 `klass.primary_key = :id` on a class over `cpk_books` makes a composite key a single one. A model's
// key is a constant of its type.
use loco_orm::model::Keyed;
use loco_orm::prelude::*;

#[model(table_name = "cpk_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
}

fn main() {
    <Book as Keyed>::KEY_COLUMNS = &["id"];
}
