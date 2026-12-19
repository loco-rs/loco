use loco_orm::prelude::*;

#[model(table_name = "posts", default_load = [comments])]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

// `Post::query()` carries `comments`; `unscoped()` and `unscope_loads()` read the rows alone, so
// the accessor does not exist on what they return.
async fn read(db: &Db) -> Result<usize> {
    let posts = Post::unscoped().all().on(db).await?;
    Ok(posts[0].comments().len())
}

fn main() {}
// probe-expects: E0599
