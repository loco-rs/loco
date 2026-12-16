// where_clause_test.rb:62 builds one WhereClause from `table["id"]` and `table2["id"]` and merges them. A query's conditions are
// conditions of its own model; a condition on another table's column is not one, so rustc rejects mixing them.

use loco_orm::prelude::*;

#[model(table_name = "table")]
pub struct Table {
    pub id: Id<Table>,
}

#[model(table_name = "table2")]
pub struct Table2 {
    pub id: Id<Table2>,
}

fn mixed() {
    let _ = Table::filter(Table::id.eq(Id::new(1))).filter(Table2::id.eq(Id::new(2)));
}

fn main() {}
