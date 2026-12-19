// reflection_test.rb:541 `has_many :tagged_posts, through: :taggings, source_type: Post` raises `ArgumentError` ("A class was
// passed to `:source_type` but we are expecting a string."). A relation names its target as a type,
// and the macro takes no `source_type` option at all.

use loco_orm::prelude::*;

#[model(table_name = "firms")]
#[has_many(clients: Client, source_type = Client)]
pub struct Firm {
    pub id: Id<Firm>,
}

#[model(table_name = "clients")]
pub struct Client {
    pub id: Id<Client>,
}

fn main() {}
