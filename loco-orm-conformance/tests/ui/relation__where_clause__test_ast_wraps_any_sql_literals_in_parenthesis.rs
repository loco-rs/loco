// where_clause_test.rb:191 puts `Object.new` among the predicates of a WhereClause. A condition is a `Cond`, a SQL literal or a
// column comparison; an arbitrary value is none of them, so rustc rejects it.

use loco_orm::prelude::*;

#[model(table_name = "table")]
pub struct Table {
    pub id: Id<Table>,
}

struct RandomObject;

fn random() {
    let _ = Table::filter(RandomObject);
}

fn main() {}
