// has_many_through_associations_test.rb:762 `Post.new.people.create(first_name: "mew")` raises `RecordNotSaved` ("You cannot call create unless the parent is saved"). A collection
// writer is reached from a stored record: a `NewPost` builder has no `assoc`.

use loco_orm::prelude::*;

#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: Option<String>,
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

async fn create(db: &Db) -> Result<Person> {
    Post::new().assoc(Post::people).create(Person::new().set(Person::first_name, "mew"), db).await
}

fn main() {}
// probe-expects: E0599
