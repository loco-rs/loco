// The same relation, `authors(:mary).comments = [..]` (the writer is `replace`).

use loco_orm::prelude::*;

#[model(table_name = "sa_authors")]
#[has_many(posts: Post)]
#[has_many(comments: Comment, through = posts, source = comments)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "sa_posts")]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

#[model(table_name = "sa_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

#[allow(dead_code)]
async fn case(db: &Db, author: &Author, comments: &[Comment]) {
    let _ = author.assoc(Author::comments).replace(comments, db).await;
}

fn main() {}
