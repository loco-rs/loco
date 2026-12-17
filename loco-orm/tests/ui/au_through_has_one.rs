// A `has_one … through` holds one row; `Graph::through` attaches to a collection.
use loco_orm::prelude::*;
use loco_orm::Graph;

#[model(table_name = "au_posts")]
#[has_many(readers: Reader, foreign_key = post_id)]
#[has_one(first_person: Person, through = readers, source = person)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "au_people")]
pub struct Person {
    pub id: Id<Person>,
}

#[model(table_name = "au_readers")]
#[belongs_to(person: Person, foreign_key = person_id)]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Option<Id<Post>>,
    pub person_id: Option<Id<Person>>,
}

fn main() {
    let _ = Graph::create(Post::new()).through(Post::first_person, Person::new());
}
