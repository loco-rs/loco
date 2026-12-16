//! Validatesx3 (D2805): validators across nil and blank, a validator class, custom contexts, strict failures, `validates_associated`.
use loco_orm::error::ErrorKind;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::validate::Validator;

pub struct CreateMembers;

impl Change for CreateMembers {
    fn change(&self, s: &mut Schema) {
        s.create_table("teams", |t| {
            t.id();
            t.string("name").limit(20).null();
        });
        s.create_table("members", |t| {
            t.id();
            t.string("name").limit(20).null();
            t.string("nick").limit(20).null();
            t.string("email").limit(40).null();
            t.integer("age").null();
            t.string("role").limit(10).null();
            t.string("bio").limit(40).null();
            t.big_integer("team_id").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000110, "create_members", CreateMembers),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(members: Member)]
pub struct Team {
    pub id: Id<Team>,
    #[validate(presence)]
    pub name: Option<String>,
}

/// `validates_with RoleGuard, forbidden: "root"`.
fn role_guard(v: &Validator<'_, Member>) {
    if v.get(Member::role).as_deref() == Some("root") {
        v.error_kind(Member::role, ErrorKind::Exclusion);
        v.base("the root role is reserved");
    }
}

/// `validate :ctx_rule, on: :ctx`.
fn ctx_rule(v: &Validator<'_, Member>) {
    if v.get(Member::name).is_none() {
        v.error(Member::name, "must be set in ctx");
    }
}

/// `validate :other_rule, on: [:other, :ctx]`.
fn other_rule(v: &Validator<'_, Member>) {
    v.base("other-or-ctx");
}

fn email_shape(s: &str) -> bool {
    let mut parts = s.split('@');
    matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None) if !a.is_empty() && !b.is_empty() && !s.contains(char::is_whitespace))
}

#[model(validate = role_guard, validate(with = ctx_rule, on = ctx), validate(with = other_rule, on = [other, ctx]))]
#[belongs_to(team: Team, optional)]
pub struct Member {
    pub id: Id<Member>,
    #[validate(length(minimum = 3), allow_nil)]
    pub name: Option<String>,
    #[validate(length(minimum = 3), allow_blank)]
    pub nick: Option<String>,
    #[validate(format = email_shape, allow_blank)]
    pub email: Option<String>,
    #[validate(numericality(greater_than = 0), allow_nil)]
    pub age: Option<i32>,
    #[validate(inclusion = ["admin", "user"], allow_nil)]
    pub role: Option<String>,
    pub bio: Option<String>,
    pub team_id: Option<Id<Team>>,
}

/// `class Strict < ActiveRecord::Base; self.table_name = "members"; validates :name, presence: true, strict: true; ..`.
#[model(table_name = "members")]
pub struct Strict {
    pub id: Id<Strict>,
    #[validate(presence, strict)]
    pub name: Option<String>,
    #[validate(length(maximum = 5), strict)]
    pub bio: Option<String>,
}

fn named(d: &Draft<'_, Unique>) -> bool {
    d.current(Unique::name).is_some()
}
fn nameless(d: &Draft<'_, Unique>) -> bool {
    d.current(Unique::name).is_none()
}

/// `allow_blank` with uniqueness, a condition and a message.
#[model(table_name = "members")]
pub struct Unique {
    pub id: Id<Unique>,
    pub name: Option<String>,
    #[validate(uniqueness, allow_blank)]
    pub email: Option<String>,
    #[validate(length(minimum = 3, message = "needs %{count}+"), allow_blank, when = named)]
    pub bio: Option<String>,
    #[validate(exclusion = ["root"], allow_nil, unless = nameless)]
    pub role: Option<String>,
}
