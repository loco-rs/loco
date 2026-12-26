// enum_test.rb:1157 `enum :status, [:proposed, :written], instance_methods: false` then `instance.proposed?` and
// `instance.proposed!` raise `NoMethodError`: with `instance_methods = false` neither the predicate nor the setter
// is generated, so the calls do not compile (D3113).

use loco_orm::prelude::*;

#[db_enum(int, on(Book::status, instance_methods = false))]
pub enum Status {
    Proposed = 0,
    Written = 1,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(default)]
    pub status: Option<Status>,
}

fn probe(book: &Book) {
    let _ = book.is_proposed();
    let _ = book.set_proposed();
}

fn main() {}
// probe-expects: E0599
