// arel/select_manager_test.rb:1002 `manager.compile_update(Nodes::SqlLiteral.new("foo = bar"), ..)`: `UPDATE "users" SET foo = bar`. A typed update
// sets a column by its setter (`change().name(..)`, Rails `update_all("name = ..")`), and `foo`
// is no column of users, so its setter does not exist (the D3506 non-field rule, D3513).

use loco_orm::prelude::*;
use loco_orm::sql::raw_expr;

#[model(table = "users")]
pub struct User {
    pub id: Id<User>,
    pub name: Option<String>,
}

async fn bad(db: &Db) -> Result<u64> {
    User::query()
        .all_rows()
        .change()
        .foo(raw_expr::<i64>("bar"))
        .update_all(db)
        .await
}

fn main() {}
// probe-expects: E0599
