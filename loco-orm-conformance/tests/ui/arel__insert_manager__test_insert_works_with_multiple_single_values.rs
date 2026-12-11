// arel/insert_manager_test.rb:61 `create_values_list([%w{david}, %w{kir}, [Arel.sql("DEFAULT")]])`: an SQL literal as an inserted value. A typed
// insert sets each column with a value of its type; `sql::raw_expr("DEFAULT")` is an expression, not
// a value, so rustc rejects it (D3512). A row that leaves a column out is not `DEFAULT` either:
// every row of a bulk insert names the same columns (Rails `InsertAll`, D1838).

use loco_orm::prelude::*;
use loco_orm::sql::raw_expr;

#[model(table = "users")]
pub struct User {
    pub id: Id<User>,
    pub name: Option<String>,
}

async fn bad(db: &Db) -> Result<u64> {
    User::insert_many([
        User::new().name("david"),
        User::new().name("kir"),
        User::new().name(raw_expr::<String>("DEFAULT")),
    ])
    .run(db)
    .await
}

fn main() {}
