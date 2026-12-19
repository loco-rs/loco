// sanitize_test.rb:123 `Binary.disallow_raw_sql!(["field(id, ?)"])` raises `UnknownAttributeReference`: a SQL string is not an order term;
// raw text is opted into with `sql::raw_expr` (the `Arel.sql` of the next row).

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

fn order() -> Query<Post> {
    Post::query().order("field(id, ?)")
}

fn main() {}
