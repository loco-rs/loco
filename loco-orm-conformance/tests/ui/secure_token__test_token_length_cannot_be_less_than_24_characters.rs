// secure_token_test.rb:83 `has_secure_token :t, length: 12` raises MinimumLengthError: the length is checked when the model is compiled.

use loco_orm::prelude::*;

#[model(table_name = "developers")]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: String,
}

#[model(table_name = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub credit_limit: Option<i32>,
}

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "users")]
pub struct User {
    pub id: Id<User>,
    #[column(secure_token(length = 12))]
    pub token: String,
}

fn main() {}
