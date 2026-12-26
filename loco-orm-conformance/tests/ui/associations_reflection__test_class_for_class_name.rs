// reflection_test.rb:534 `has_many :clients, class_name: Client` raises `ArgumentError` ("A class was
// passed to `:class_name` but we are expecting a string."). A relation names its target as a type,
// and the macro takes no `class_name` option at all.

use loco_orm::prelude::*;

#[model(table_name = "firms")]
#[has_many(clients: Client, class_name = Client)]
pub struct Firm {
    pub id: Id<Firm>,
}

#[model(table_name = "clients")]
pub struct Client {
    pub id: Id<Client>,
}

fn main() {}
