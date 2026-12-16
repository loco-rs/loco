// relations_test.rb:2292 `Topic.all.by_lifo` works, `Post.all.by_lifo` does not (`assert_not_respond_to`). A scope is a function of its own
// model; `Post::query()` has no `by_lifo`, so the call does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub author_name: Option<String>,
}

impl Topic {
    pub fn by_lifo() -> Query<Topic> {
        Topic::filter(Topic::author_name.eq("lifo"))
    }
}

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
}

fn leak() -> Query<Post> {
    Post::query().by_lifo()
}

fn main() {}
// probe-expects: E0599
