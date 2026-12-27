//! Unit MG (D458): models whose scope narrows the select list (`scope-select`).
//!
//! A default scope or a relation scope is a typed `fn(Query<M>) -> Query<M>`; `narrow_select`
//! gives it Rails' `select(..)`: the query keeps its type, reads no whole record, and
//! `count`, `select` and `reselect` act on the list as Rails does.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `PostWithDefaultSelect`: `default_scope { select(:author_id) }` over `posts`.
#[model(table_name = "posts", default_scope = only_author)]
pub struct PostWithDefaultSelect {
    pub id: Id<PostWithDefaultSelect>,
    pub author_id: Option<i64>,
    pub title: String,
}
fn only_author(q: Query<PostWithDefaultSelect>) -> Query<PostWithDefaultSelect> {
    q.narrow_select(PostWithDefaultSelect::author_id)
}
crate::ser_model!(PostWithDefaultSelect);

/// `DeveloperWithSelect`: `default_scope { select("name") }` over `developers`.
#[model(table_name = "developers", default_scope = only_name)]
pub struct DeveloperWithSelect {
    pub id: Id<DeveloperWithSelect>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
}
fn only_name(q: Query<DeveloperWithSelect>) -> Query<DeveloperWithSelect> {
    q.narrow_select(DeveloperWithSelect::name)
}
crate::ser_model!(DeveloperWithSelect);

/// `Firm`: `has_many :developers_with_select, -> { select("id, name, first_name") },
/// class_name: "Developer"`.
#[model(table_name = "companies")]
#[has_many(developers_with_select: MgDeveloper, foreign_key = firm_id,
    scope = |q| q.narrow_select((MgDeveloper::id, MgDeveloper::name, MgDeveloper::first_name)))]
pub struct MgFirm {
    pub id: Id<MgFirm>,
    pub name: Option<String>,
}
crate::ser_model!(MgFirm);

/// `Developer`, the target of `developers_with_select`.
#[model(table_name = "developers")]
pub struct MgDeveloper {
    pub id: Id<MgDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    pub firm_id: Option<Id<MgFirm>>,
}
crate::ser_model!(MgDeveloper);

/// `Club` of the membership family: `id`, `name`, `category_id`.
pub use crate::ar::na::Club as MgClub;

/// `SelectedMembership < Membership`: `default_scope { select("'1' as foo") }` and the STI
/// condition `type = 3`.
#[model(table_name = "memberships", default_scope = selected)]
#[belongs_to(club: MgClub, foreign_key = club_id)]
pub struct MgSelectedMembership {
    pub id: Id<MgSelectedMembership>,
    pub club_id: Option<Id<MgClub>>,
    pub member_id: Option<i64>,
    #[column(name = "type")]
    pub type_: Option<i32>,
}
fn selected(q: Query<MgSelectedMembership>) -> Query<MgSelectedMembership> {
    q.filter(MgSelectedMembership::type_.eq(3))
        .narrow_select(MgSelectedMembership::id)
}

/// `Member`: `has_one :selected_membership`, `has_one :selected_club, through:
/// :selected_membership, source: :club`.
#[model(table_name = "members")]
#[has_one(selected_membership: MgSelectedMembership, foreign_key = member_id)]
#[has_one(selected_club: MgClub, through = selected_membership, source = club)]
pub struct MgMember {
    pub id: Id<MgMember>,
    pub name: Option<String>,
}
crate::ser_model!(MgMember);
