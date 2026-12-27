// enum_test.rb:906 `enum :status, [:proposed, :written], scopes: false` then `klass.proposed` raises `NoMethodError`: with
// `on(Book::status, scopes = false)` the scope is not generated, so the call does not compile (D3113).

use loco_orm::prelude::*;

#[db_enum(int, on(Book::status, scopes = false))]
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

fn probe() {
    let _ = Book::proposed();
}

fn main() {}
// probe-expects: E0599
