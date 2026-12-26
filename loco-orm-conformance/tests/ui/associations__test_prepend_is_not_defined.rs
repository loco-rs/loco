// associations_test.rb:555 `josh.posts.prepend Post.new` raises `NoMethodError`. The collection writer has `push`, `create`, `delete`...; it has no `prepend`.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
}

async fn prepend(josh: Author, post: Post, db: &Db) -> Result<Post> {
    josh.assoc(Author::posts).prepend(&post, db).await
}

fn main() {}
// probe-expects: E0599
