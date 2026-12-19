// eager_test.rb:663 `assert_no_queries { author_comments.first.post.title }` after `includes(:comments_with_include)`. The nested `post` accessor exists only when the include carries `.includes(Comment::post)`; without it the read does not compile.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
#[has_many(comments: Comment)]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

#[model(table_name = "comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

#[model(table_name = "authors")]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
}

async fn probe(db: &Db) -> Result<()> {
    let a = Author::query().includes(Author::posts).first().on(db).await?.unwrap();
    let c = a.posts().first().unwrap();
    let _ = c.comments().first().unwrap().post();
    Ok(())
}

fn main() {}

// probe-expects: E0599 (an accessor exists only on a row read with its relation: the guarantee is the missing method)
