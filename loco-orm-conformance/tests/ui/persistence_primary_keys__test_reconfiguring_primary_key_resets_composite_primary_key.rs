// primary_keys_test.rb:259 `klass.primary_key = :id` on a class over `cpk_books` turns its composite
// key into a single column at run time. A model's key is fixed by its declaration: there is no key
// setter.

use loco_orm::prelude::*;

#[model(table_name = "cpk_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
}

fn main() {
    Book::set_primary_key("id");
}
// probe-expects: E0599
