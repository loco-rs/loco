// Three levels of nested `includes(..)` read with `find` inside an async fn, with no
// `recursion_limit`: ordinary app code must not overflow the compiler's query depth.
use loco_orm::prelude::*;

#[model(table_name = "ui_ni_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "ui_ni_posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "ui_ni_comments")]
#[belongs_to(post: Post)]
#[has_many(votes: Vote, foreign_key = comment_id)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

#[model(table_name = "ui_ni_votes")]
#[belongs_to(comment: Comment)]
pub struct Vote {
    pub id: Id<Vote>,
    pub comment_id: Id<Comment>,
}

#[model(table_name = "ui_ni_addresses")]
#[belongs_to(author: Author)]
pub struct Address {
    pub id: Id<Address>,
    pub author_id: Id<Author>,
    pub city: String,
}

async fn three_levels(tx: &Transaction<'_>) -> Result<usize> {
    let address = Address::query()
        .includes(Address::author.includes(Author::posts.includes(Post::comments.includes(Comment::votes))))
        .find(1).on(tx)
        .await?;
    let posts = address.author().posts();
    Ok(posts.iter().map(|p| p.comments().iter().map(|c| c.votes().len()).sum::<usize>()).sum())
}

async fn on_db(db: &Db) -> Result<usize> {
    let tx = db.begin().await?;
    let n = three_levels(&tx).await?;
    tx.commit().await?;
    Ok(n)
}

fn assert_send<T: Send>(_: T) {}

fn main() {
    let _ = |db: &'static Db| assert_send(on_db(db));
}
