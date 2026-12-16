// autosave_association_test.rb:882 `c = person.new(catch_phrase: "boring"); c.children << c`: a record is its own child, and the save must
// still stop at the invalid record instead of looping. A graph owns its nodes: a node cannot be attached to itself, since attaching
// it moves it, so the cycle does not compile.

use loco_orm::prelude::*;

#[model(table_name = "readers")]
#[has_many(children: Reader, foreign_key = person_id, autosave)]
pub struct Reader {
    pub id: Id<Reader>,
    pub person_id: Option<i64>,
}

fn cycle() {
    let c = Graph::create(Reader::new());
    let _cycle = c.has_many(Reader::children, c);
}

fn main() {}
// probe-expects: E0382
