// relations_test.rb:2292 `Topic.all.by_lifo` works and `Post.all.by_lifo` does not (`assert_not_respond_to`). A `#[scope]` of `Topic`
// is a method of `Topic`'s queries only.
use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub author_name: Option<String>,
}

#[scopes]
impl Topic {
    #[scope]
    pub fn by_lifo(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::author_name.eq("lifo"))
    }
}

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
}

fn own() -> Query<Topic> {
    Topic::query().by_lifo()
}

fn leak() -> Query<Post> {
    Post::query().by_lifo()
}

fn main() {}
