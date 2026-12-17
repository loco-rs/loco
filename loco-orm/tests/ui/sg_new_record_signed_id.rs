// Rails' "Cannot get a signed_id for a new record": a builder has no `signed_id`, only a stored
// record does.
use loco_orm::prelude::*;

#[model(table_name = "sg_users")]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

fn sign(db: &Db) -> Result<String> {
    User::new().set(User::name, "ada").signed_id(db)
}

fn main() {}

// probe-expects: E0599
