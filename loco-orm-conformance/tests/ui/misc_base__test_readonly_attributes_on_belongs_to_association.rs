// base_test.rb:842 `post.update(author: author2)` raises ReadonlyAttributeError for
// `attr_readonly :author_id` on a `belongs_to :author`. The readonly foreign key has no setter on
// the changeset, so re-pointing the association does not compile.

use loco_orm_conformance::models::Author;
use loco_orm_conformance::prelude::*;

#[model(table_name = "posts")]
pub struct ReadonlyAuthorPost {
    pub id: Id<ReadonlyAuthorPost>,
    #[column(readonly)]
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}

async fn write(tx: &Transaction<'_>, post: ReadonlyAuthorPost, author2: Author) {
    let _ = post.change().set(ReadonlyAuthorPost::author_id, author2.id.get()).update().on(tx).await;
}

fn main() {}
// probe-expects: E0599
