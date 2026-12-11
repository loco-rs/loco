// eager_test.rb:389 `Post.includes(author: :non_existing_association).find(..)` does not raise: Rails
// ignores the name that is no association. A preload names relation constants, and `non_existing_association`
// is none of `Author`'s: the nested name does not compile.

use loco_orm::prelude::*;

#[model(table = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table = "posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
}

async fn load(db: &Db) -> Result<Post> {
    Post::query()
        .with(Post::author.with(Author::non_existing_association))
        .find(Id::new(1), db)
        .await
}

fn main() {}
// probe-expects: E0599
