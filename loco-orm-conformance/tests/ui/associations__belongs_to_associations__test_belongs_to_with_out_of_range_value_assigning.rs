// belongs_to_associations_test.rb:1586 `author.author_address_id = 9223372036854775808` is out of the `bigint` range. An id is an `i64`; the literal is one
// past its range and is rejected by rustc.

use loco_orm::prelude::*;

#[model(table_name = "author_addresses")]
pub struct AuthorAddress {
    pub id: Id<AuthorAddress>,
}

fn out_of_range() -> Id<AuthorAddress> {
    Id::new(9223372036854775808)
}

fn main() {}
