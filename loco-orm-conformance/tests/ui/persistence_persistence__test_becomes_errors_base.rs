// persistence_test.rb:478 `admin.errors.add :token, :invalid; admin.becomes(child_class).errors.add :foo, :invalid`: a record owns a mutable `errors` object that follows `becomes`.
// A model is a plain value of its columns: validation errors are the `Err` a write returns, and there is no `errors` field to add to or to carry across `becomes`.

use loco_orm::prelude::*;

#[model(table_name = "users")]
pub struct User {
    pub id: Id<User>,
    pub token: Option<String>,
}

fn add(mut user: User) {
    user.errors.add("token", "invalid");
}

fn main() {}
// probe-expects: E0609
