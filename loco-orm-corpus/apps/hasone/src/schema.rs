//! Migrations and models for the hasone app, written from the guide.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTables;
impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("name").limit(32);
        });
        for (table, col) in [
            ("profiles", "bio"),
            ("badges", "label"),
            ("notes", "text"),
            ("guards", "text"),
        ] {
            s.create_table(table, |t| {
                t.id();
                t.references("account_id", "accounts")
                    .null()
                    .on_delete(OnDelete::SetNull);
                t.string(col).limit(32);
            });
        }
        s.create_table("avatars", |t| {
            t.id();
            t.references("profile_id", "profiles");
            t.string("url").limit(32);
        });
    }
}

pub async fn migrate(db: &Db) {
    let all = Migrations::new().add(20260101000001, "create_tables", CreateTables);
    Migrator::new(db, all).up().await.expect("migrate");
}

#[model]
#[has_one(profile: Profile, dependent = nullify)]
#[has_one(badge: Badge, dependent = delete)]
#[has_one(note: Note, dependent = delete_all)]
#[has_one(guard: Guard, dependent = restrict_with_error)]
#[has_one(avatar: Avatar, through = profile)]
pub struct Account {
    pub id: Id<Account>,
    pub name: String,
}

#[model]
#[belongs_to(account: Account)]
#[has_one(avatar: Avatar)]
pub struct Profile {
    pub id: Id<Profile>,
    pub account_id: Option<Id<Account>>,
    pub bio: String,
}

#[model]
#[belongs_to(account: Account, required)]
pub struct Badge {
    pub id: Id<Badge>,
    pub account_id: Option<Id<Account>>,
    pub label: String,
}

#[model]
#[belongs_to(account: Account)]
pub struct Note {
    pub id: Id<Note>,
    pub account_id: Option<Id<Account>>,
    pub text: String,
}

#[model]
#[belongs_to(account: Account)]
pub struct Guard {
    pub id: Id<Guard>,
    pub account_id: Option<Id<Account>>,
    pub text: String,
}

#[model]
#[belongs_to(profile: Profile)]
pub struct Avatar {
    pub id: Id<Avatar>,
    pub url: String,
}
