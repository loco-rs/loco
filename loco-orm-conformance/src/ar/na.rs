//! Unit NA (D194): the `has_one_through_associations_test` and `nested_attributes_test`
//! remainders.
//!
//! `Member` reads its `memberships` the way Rails' `has_one :current_membership` does: the
//! relation is a scope on the integer `type` column (`enum :type, %i(Membership
//! CurrentMembership SuperMembership SelectedMembership TenantMembership)`, so
//! `CurrentMembership` is 1), and `Member#club` goes through it.
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use crate::ar::assoc::t4::{Category, Essay, Owner};
use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::{json, Value};

/// `memberships.type` of `CurrentMembership` (the enum's second name).
pub const CURRENT_MEMBERSHIP: i32 = 1;

/// `Member` (`member.rb`): `has_one :current_membership`, `has_one :membership`,
/// `has_one :club, through: :current_membership`, the favourite and hairy clubs and
/// `general_club`.
///
/// `has_one :favorite_club, -> { where "memberships.favorite = ?", true }, through:
/// :membership` filters on a column of the join table; a relation scope reads only its
/// target, so the condition sits on the first link (`favorite_membership`), which reaches
/// the same rows. `membership` is read in key order explicitly: Rails leaves it unordered and a
/// preload takes the first row, so the order is stated for the reversed-select run.
#[model(table_name = "members")]
#[has_one(current_membership: Membership, foreign_key = member_id,
    scope = |q| q.filter(Membership::type_.eq(CURRENT_MEMBERSHIP)))]
#[has_one(membership: Membership, foreign_key = member_id, scope = |q| q.order(Membership::id.asc()))]
#[has_one(favorite_membership: Membership, foreign_key = member_id,
    scope = |q| q.filter(Membership::favorite.eq(true)))]
#[has_one(club: Club, through = current_membership, source = club)]
#[has_one(favorite_club: Club, through = favorite_membership, source = club)]
#[has_one(hairy_club: Club, through = membership, source = club,
    scope = |q| q.filter(Club::name.eq("Moustache and Eyebrow Fancier Club")))]
#[has_one(general_club: Club, through = current_membership, source = club,
    scope = |q| q.left_joins(Club::category).filter(Category::name.eq("General")))]
pub struct Member {
    pub id: Id<Member>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(Member);

/// `Club` (`club.rb`): `belongs_to :category`.
#[model(table_name = "clubs")]
#[belongs_to(category: Category, foreign_key = category_id)]
pub struct Club {
    pub id: Id<Club>,
    pub name: Option<String>,
    pub category_id: Option<Id<Category>>,
}
crate::ser_model!(Club);

/// `Membership` (`membership.rb`): the join row, with `type` as the enum's integer.
#[model(table_name = "memberships")]
#[belongs_to(member: Member, foreign_key = member_id)]
#[belongs_to(club: Club, foreign_key = club_id)]
pub struct Membership {
    pub id: Id<Membership>,
    pub joined_on: Option<NaiveDateTime>,
    pub club_id: Option<Id<Club>>,
    pub member_id: Option<Id<Member>>,
    #[column(default)]
    pub favorite: Option<bool>,
    #[column(name = "type")]
    pub type_: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}

/// A record with `type` read as the enum's name, as Rails serialises it.
impl Ser for Membership {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["type"] = match self.type_ {
            Some(0) => json!("Membership"),
            Some(1) => json!("CurrentMembership"),
            Some(2) => json!("SuperMembership"),
            Some(3) => json!("SelectedMembership"),
            Some(4) => json!("TenantMembership"),
            _ => Value::Null,
        };
        v
    }
}

/// `Author` (`author.rb`): the `essay` links with `primary_key: :name`. `as: :writer` is the
/// `writer_type` condition on the first link, as in T4.
#[model(table_name = "authors")]
#[has_one(essay: Essay, foreign_key = writer_id, primary_key = name,
    scope = |q| q.filter(Essay::writer_type.eq("Author")))]
#[has_one(essay_category: Category, through = essay, source = category)]
#[has_one(essay_owner: Owner, through = essay, source = owner)]
#[has_one(essay_2: Essay, foreign_key = author_id, primary_key = name)]
#[has_one(essay_category_2: Category, through = essay_2, source = category)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(Author);

// ---- nested_attributes_test.rb ---------------------------------------------------------------

/// `Human`: `has_many :interests, inverse_of: :human`, `accepts_nested_attributes_for :interests`
/// (and the `reject_if: proc { true }, allow_destroy: true` variant of
/// `test_destroy_works_independent_of_reject_if`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "humans", params)]
#[has_many(interests: Interest, foreign_key = human_id, inverse_of = human, nested)]
#[has_many(interests_rejected_destroy: Interest, foreign_key = human_id,
    nested(reject_if = crate::ar::assoc::n2::always, allow_destroy))]
pub struct Human {
    pub id: Id<Human>,
    pub name: Option<String>,
}
crate::ser_model!(Human);

/// `Interest`: `belongs_to :human, inverse_of: :interests`, with the
/// `validates_presence_of(:human)` the test adds; every column of `interests`.
#[model(table_name = "interests", params)]
#[belongs_to(human: Human, foreign_key = human_id, inverse_of = interests)]
pub struct Interest {
    pub id: Id<Interest>,
    pub topic: Option<String>,
    #[validate(presence)]
    pub human_id: Option<Id<Human>>,
    pub polymorphic_human_id: Option<i32>,
    pub polymorphic_human_type: Option<String>,
    pub zine_id: Option<i32>,
}
crate::ser_model!(Interest);

/// `reject_if: lambda { |attrs| attrs[:pitch]&.odd? }`.
#[must_use]
pub fn odd_pitch(peg: &TuningPegParams) -> bool {
    peg.pitch
        .as_ref()
        .and_then(|p| *p)
        .is_some_and(|p| p.rem_euclid(2.0) >= 1.0)
}

/// `Guitar` (the test's anonymous class): `has_many :tuning_pegs, index_errors:
/// :nested_attributes_order` with `accepts_nested_attributes_for :tuning_pegs, reject_if: ..`.
#[model(table_name = "guitars", params)]
#[has_many(tuning_pegs: TuningPeg, foreign_key = guitar_id, nested(index_errors, reject_if = odd_pitch))]
pub struct Guitar {
    pub id: Id<Guitar>,
    pub color: Option<String>,
}
crate::ser_model!(Guitar);

/// `TuningPeg`: `validates_numericality_of :pitch`; a missing pitch is the failure the test
/// provokes, so the port states it as a required value.
#[model(table_name = "tuning_pegs", params)]
pub struct TuningPeg {
    pub id: Id<TuningPeg>,
    pub guitar_id: Option<Id<Guitar>>,
    #[validate(presence)]
    pub pitch: Option<f64>,
}
crate::ser_model!(TuningPeg);
