// has_many_through_associations_test.rb:502 `posts(:welcome).people.destroy(posts(:thinking))` raises `AssociationTypeMismatch`. `destroy` takes a `&Person`, so a post does not
// type-check.

use loco_orm::prelude::*;

#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
}

#[model(table_name = "readers")]
#[belongs_to(post: Post)]
#[belongs_to(person: Person)]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Id<Post>,
    pub person_id: Id<Person>,
}

#[model(table_name = "posts")]
#[has_many(readers: Reader)]
#[has_many(people: Person, through = readers, source = person)]
pub struct Post {
    pub id: Id<Post>,
}

async fn destroy(welcome: Post, thinking: Post, db: &Db) -> Result<u64> {
    welcome.assoc(Post::people).destroy(&thinking).on(db).await
}

fn main() {}
