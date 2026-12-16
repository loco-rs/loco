// `disable_joins` is a flag, not a value.
use loco_orm::prelude::*;

#[model(table_name = "dj_posts")]
#[has_many(readers: Reader, foreign_key = post_id)]
#[has_many(people: Person, through = readers, source = person, disable_joins = "yes")]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "dj_people")]
pub struct Person {
    pub id: Id<Person>,
}

#[model(table_name = "dj_readers")]
#[belongs_to(person: Person)]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Option<Id<Post>>,
    pub person_id: Id<Person>,
}

fn main() {}
