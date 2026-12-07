// relation/where_test.rb:432 `Binary.where(data: 0)` casts the value to binary and finds nothing. A condition on a binary column takes bytes: an
// integer does not type-check.

use loco_orm::prelude::*;

#[model(table = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

#[model(table = "binaries")]
pub struct Binary {
    pub id: Id<Binary>,
    pub data: Option<Vec<u8>>,
}

fn by_data() -> Query<Binary> {
    Binary::filter(Binary::data.eq(0))
}

fn main() {}
