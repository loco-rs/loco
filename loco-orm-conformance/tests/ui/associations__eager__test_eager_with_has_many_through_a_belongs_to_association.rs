// eager_test.rb:611 `assert_no_queries { posts.first.author_favorites.first.author_id }` after `includes(:author_favorites)`. The accessor exists only on a row read with that relation; reading it from a row read with another relation does not compile, so the loaded read cannot query.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

#[model(table_name = "authors")]
#[has_many(posts: Post)]
#[has_many(author_favorites: AuthorFavorite)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "author_favorites")]
#[belongs_to(author: Author)]
pub struct AuthorFavorite {
    pub id: Id<AuthorFavorite>,
    pub author_id: Id<Author>,
}

async fn probe(db: &Db) -> Result<()> {
    let a = Author::query().includes(Author::posts).first().on(db).await?.unwrap();
    let _ = a.author_favorites();
    Ok(())
}

fn main() {}
