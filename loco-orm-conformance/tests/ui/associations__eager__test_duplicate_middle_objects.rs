// eager_test.rb:264 `assert_no_queries { comment.post.author.name }` over `includes: [post: :author]`. A loaded accessor is a sync method that exists only on a row read with the relation: `post().author()` on a row read with `with(Comment::post)` alone has no `author`, so there is no hidden query to forbid.

use loco_orm::prelude::*;

#[model(table = "posts")]
#[has_many(comments: Comment)]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

#[model(table = "comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

#[model(table = "authors")]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
}

async fn probe(db: &Db) -> Result<()> {
    let c = Comment::query().with(Comment::post).first(db).await?.unwrap();
    let _ = c.post().author();
    Ok(())
}

fn main() {}

// probe-expects: E0599 (an accessor exists only on a row read with its relation: the guarantee is the missing method)
