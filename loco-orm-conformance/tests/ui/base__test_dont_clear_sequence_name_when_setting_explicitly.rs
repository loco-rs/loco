// base_test.rb:1317 `k.sequence_name = "black_jokes_seq"` names a sequence of its own: a model has no such setting. The sequence
// is the one the database made for the key.

use loco_orm::prelude::*;

#[model(table_name = "funny_jokes", sequence_name = "black_jokes_seq")]
pub struct Joke {
    pub id: Id<Joke>,
    pub name: Option<String>,
}

fn main() {}
