// relations_test.rb:418 `Topic.order(:name, "id DESC", id: :asfsdf)` raises `ArgumentError` ("Direction \"asfsdf\" is invalid"). An order term is a column with a
// direction (`asc()` / `desc()`), never a string.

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

fn order() -> Query<Topic> {
    Topic::query().order((Topic::id, "asfsdf"))
}

fn main() {}
