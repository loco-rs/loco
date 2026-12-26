use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub hidden: bool,
}

#[scopes]
impl Post {
    #[scope]
    pub fn stream(q: Query<Post>) -> Query<Post> {
        q.filter(Post::hidden.eq(false))
    }
}

fn main() {}
