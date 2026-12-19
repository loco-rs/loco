// secure_password_test.rb:80 `User.authenticate_by(password: @user.password)` raises
// `ArgumentError` (an attribute to find the record by is required). `authenticate_by` takes
// the conditions as an argument, so a call without them does not compile.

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
        .authenticate_by(password(User::password_digest, "abc123")).on(db)
        .await
}

fn main() {}
