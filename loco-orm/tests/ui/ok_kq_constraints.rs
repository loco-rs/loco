use loco_orm::prelude::*;

#[model(table_name = "ok_comments", query_constraints = (blog_id, id))]
pub struct Comment {
    pub id: Id<Comment>,
    pub blog_id: Option<i32>,
    pub body: Option<String>,
}

#[model(table_name = "ok_posts", primary_key = (blog_id, id))]
pub struct Post {
    pub blog_id: Option<i32>,
    pub id: i64,
}

async fn run(db: &Db) -> Result<()> {
    let comment = Comment::find(Id::new(1)).on(db).await?;
    let _: Option<&'static [&'static str]> = Comment::query_constraints_list();
    comment.reload().on(db).await?;
    let post = Post::find((None, 1)).on(db).await?;
    let _: CompositeKey<(Option<i32>, i64)> = post.key();
    Ok(())
}

fn main() {}
