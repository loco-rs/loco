// token_for_test.rb:53 `User.find_by_token_for(:bad, token)` raises: no `generates_token_for :bad`.
// A purpose is a type that implements `TokenFor<User>`: one that was never declared is not one.

use loco_orm::prelude::*;

#[model(table_name = "users")]
pub struct User {
    pub id: Id<User>,
    pub token: Option<String>,
}

pub struct Bad;

async fn find(db: &Db) -> Result<Option<User>> {
    User::find_by_token_for::<Bad, _>("token", db).await
}

fn main() {}
