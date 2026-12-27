//! Migrations and the model for the `errorsapi` corpus app: one `members` table, one rule per column.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateMembers;

impl Change for CreateMembers {
    fn change(&self, s: &mut Schema) {
        s.create_table("members", |t| {
            t.id();
            t.string("name").limit(32);
            t.string("email").limit(64);
            t.integer("age").null();
            t.string("role").limit(16);
            t.string("handle").limit(16);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_members", CreateMembers),
    )
    .up()
    .await
    .expect("migrate");
}

pub fn email_shape(s: &str) -> bool {
    let mut parts = s.split('@');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(a), Some(b), None) => {
            !a.is_empty() && !b.is_empty() && !s.chars().any(char::is_whitespace)
        }
        _ => false,
    }
}

fn no_spam(v: &Validator<Member>) {
    if v.get(Member::name).is_some_and(|n| n == "spam") {
        v.base("Spam is not welcome");
    }
}

#[model(table_name = "members", validate = no_spam)]
pub struct Member {
    pub id: Id<Member>,
    #[validate(presence, length(minimum = 3, maximum = 8))]
    pub name: String,
    #[validate(format = email_shape)]
    pub email: String,
    #[validate(numericality(greater_than = 17, less_than = 120, allow_nil))]
    pub age: Option<i32>,
    #[validate(inclusion = ["admin".to_string(), "user".to_string()])]
    pub role: String,
    #[validate(exclusion = ["root".to_string()])]
    pub handle: String,
}

/// The same table with the rules' own messages, `%{value}` and `%{count}` in them.
#[model(table_name = "members")]
pub struct Custom {
    pub id: Id<Custom>,
    #[validate(
        presence(message = "Give a name"),
        length(minimum = 3, message = "needs %{count} chars, not %{value}")
    )]
    pub name: String,
    pub email: String,
    pub age: Option<i32>,
    #[validate(inclusion(list = ["admin".to_string(), "user".to_string()], message = "%{value} is not a role"))]
    pub role: String,
    #[validate(format(with = email_shape, message = "%{attribute} is not an address"))]
    pub handle: String,
}
