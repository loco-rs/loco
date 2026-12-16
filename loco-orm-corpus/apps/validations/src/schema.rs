//! Validations (XF, D1850): users with every kind of rule, orgs, members (required org), teams and players.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateValidations;

impl Change for CreateValidations {
    fn change(&self, s: &mut Schema) {
        s.create_table("orgs", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("users", |t| {
            t.id();
            t.string("email").limit(60);
            t.integer("org_id");
            t.string("handle").limit(30);
            t.string("nick").limit(30);
            t.string("code").limit(10).null();
            t.string("slug").limit(20).null();
            t.integer("age").null();
            t.string("kind").limit(10);
            t.string("role").limit(10);
            t.string("bio").limit(80).null();
            t.string("password").limit(20).null();
            t.string("note").limit(40).null();
            t.string("source").limit(20).null();
            t.string("status").limit(10).default("active");
        });
        s.create_table("members", |t| {
            t.id();
            t.big_integer("org_id").null();
            t.string("name").limit(20);
        });
        s.create_table("teams", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("players", |t| {
            t.id();
            t.big_integer("team_id");
            t.string("name").limit(20);
            t.foreign_key("team_id", "teams", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000006, "create_validations", CreateValidations),
    )
    .up()
    .await
    .expect("migrate");
}

fn email_shape(s: &str) -> bool {
    let mut parts = s.split('@');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(a), Some(b), None) => {
            !a.is_empty() && !b.is_empty() && !s.chars().any(char::is_whitespace)
        }
        _ => false,
    }
}

fn not_reserved(handle: &String) -> std::result::Result<(), String> {
    if handle == "admin" || handle == "root" {
        Err("is reserved".to_owned())
    } else {
        Ok(())
    }
}

fn active_only(_: &Draft<User>) -> Cond<User> {
    User::status.eq("active")
}

#[model]
pub struct User {
    pub id: Id<User>,
    #[validate(presence, format = email_shape, uniqueness)]
    pub email: String,
    pub org_id: i32,
    #[validate(presence, length(minimum = 3, maximum = 12), uniqueness(scope = org_id), custom = not_reserved)]
    pub handle: String,
    #[validate(uniqueness(case_insensitive))]
    pub nick: String,
    #[validate(uniqueness)]
    pub code: Option<String>,
    #[validate(uniqueness(conditions = active_only))]
    pub slug: Option<String>,
    #[validate(numericality(greater_than = 17, less_than = 120, allow_nil))]
    pub age: Option<i32>,
    #[validate(inclusion = ["admin".to_string(), "guest".to_string(), "user".to_string()])]
    pub kind: String,
    #[validate(exclusion = ["root".to_string()])]
    pub role: String,
    #[validate(length(maximum = 20))]
    pub bio: Option<String>,
    #[validate(presence, on = create)]
    pub password: Option<String>,
    #[validate(presence, on = update)]
    pub note: Option<String>,
    #[validate(presence, on = import)]
    pub source: Option<String>,
    pub status: String,
}

#[model]
pub struct Org {
    pub id: Id<Org>,
    pub name: String,
}

#[model]
#[belongs_to(org: Org, required)]
pub struct Member {
    pub id: Id<Member>,
    pub org_id: Option<Id<Org>>,
    pub name: String,
}

#[model]
#[has_many(players: Player, presence)]
pub struct Team {
    pub id: Id<Team>,
    pub name: String,
}

#[model]
#[belongs_to(team: Team)]
pub struct Player {
    pub id: Id<Player>,
    pub team_id: Id<Team>,
    pub name: String,
}
