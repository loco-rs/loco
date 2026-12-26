use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub hidden: bool,
}

#[scopes]
impl Post {
    #[scope]
    pub fn visible(q: Query<Post>) -> Query<Post> {
        q.filter(Post::hidden.eq(false))
    }

    // `Post::visible().distinct()` would be `SELECT DISTINCT`, without this condition.
    #[scope]
    pub fn distinct(q: Query<Post>) -> Query<Post> {
        q.filter(Post::hidden.eq(true))
    }

    // One that takes an argument.
    #[scope]
    pub fn limit(q: Query<Post>, hidden: bool) -> Query<Post> {
        q.filter(Post::hidden.eq(hidden))
    }
}

fn main() {}
