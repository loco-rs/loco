// belongs_to_associations_test.rb:1229 `belongs_to :special_author_address, dependent: :nullify` raises `ArgumentError` ("The :dependent option must be one of
// [:destroy, :delete, :destroy_async]"). The macro accepts `delete`, `delete_all` or `destroy_async` on a `belongs_to` and nothing else.

use loco_orm::prelude::*;

#[model(table_name = "author_addresses")]
pub struct AuthorAddress {
    pub id: Id<AuthorAddress>,
}

#[model(table_name = "authors")]
#[belongs_to(special_author_address: AuthorAddress, dependent = nullify)]
pub struct Author {
    pub id: Id<Author>,
    pub special_author_address_id: Option<Id<AuthorAddress>>,
}

fn main() {}
