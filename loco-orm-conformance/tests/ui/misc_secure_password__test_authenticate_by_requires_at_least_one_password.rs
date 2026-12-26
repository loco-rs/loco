// secure_password_test.rb:74 `User.authenticate_by(token: @user.token)` raises `ArgumentError`
// (a password is required). `authenticate_by` takes the passwords as an argument, so a call
// without one does not compile.

use loco_orm::prelude::*;

#[model(table_name = "users")]
pub struct User {
    pub id: Id<User>,
    pub token: String,
    #[column(secure_password(cost = 4))]
    pub password_digest: Option<String>,
}

async fn find(db: &Db) -> Result<Option<User>> {
    User::query()
        .authenticate_by(User::token.eq("token")).on(db)
        .await
}

fn main() {}
