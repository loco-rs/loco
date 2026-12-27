// named_scoping_test.rb:337 `scope :create, -> { .. }` (and `new`, `all`, ..) raises `ArgumentError` ("You tried to define a scope named
// \"create\" on the model .., but Active Record already defined a class method with the same name"). A scope named like a method of `Query`
// (`create`, `all`) or a function of the model (`new`) is refused. The names Rails does not refuse compile (`find_by_title`, `open`).
// `relation`, `name` and `superclass` are methods of a Ruby class
// and no functions of a model here, and `public`, `protected` and `private` are plain names, so all six are free (D4941).
use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub approved: bool,
}

#[scopes]
impl Topic {
    #[scope]
    pub fn create(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::approved.eq(true))
    }

    #[scope]
    pub fn all(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::approved.eq(true))
    }

    #[scope]
    pub fn new(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::approved.eq(true))
    }

    #[scope]
    pub fn find_by_title(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::approved.eq(true))
    }

    #[scope]
    pub fn open(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::approved.eq(true))
    }
}

fn main() {}
