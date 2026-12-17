// relation/where_test.rb:437 `Binary.where(data: ["🥦", "🍦"])` casts the strings to binary. A condition on a binary column takes bytes: a string
// does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

#[model(table_name = "binaries")]
pub struct Binary {
    pub id: Id<Binary>,
    pub data: Option<Vec<u8>>,
}

fn by_data() -> Query<Binary> {
    Binary::filter(Binary::data.in_list(["🥦", "🍦"]))
}

fn main() {}
