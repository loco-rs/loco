//! Unit PK models (D190): the tables of `primary_keys_test.rb` that the generated skeleton
//! leaves out or declares without the columns the ports read.
#![allow(missing_docs)]

use super::assoc::f1::{Post, Tag};
use super::assoc::n1::{Category, Post as NestedPost};
use loco_orm::prelude::*;

/// `Subscriber` (`self.primary_key = "nick"`): the table also has a plain `id` column
/// that is not the key, and the counters.
#[model(table_name = "subscribers")]
pub struct PkSubscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
    #[column(name = "id")]
    pub plain_id: Option<i32>,
    #[column(default)]
    pub books_count: i32,
    #[column(default)]
    pub update_count: i32,
}
crate::ser_model!(PkSubscriber);

/// `PrimaryKeyWithAutoIncrementTest::AutoIncrement`, over a table the test creates.
#[model(table_name = "auto_increments")]
pub struct AutoIncrement {
    pub id: Id<AutoIncrement>,
}
crate::ser_model!(AutoIncrement);

/// `PrimaryKeyIntegerTest::Widget`, over a table the test creates.
#[model(table_name = "widgets")]
pub struct Widget {
    pub id: Id<Widget>,
}
crate::ser_model!(Widget);

/// `Author` for the `through` rows that visit one table twice (`nested_through_associations_test.rb`):
/// `similar_posts` (`-> { distinct }, through: :tags, source: :tagged_posts`) and `ordered_posts`
/// (the same over `ordered_tags`; a join ignores the order a scope puts on the link).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "authors")]
#[has_many(posts: NestedPost, foreign_key = author_id)]
#[has_many(tags: Tag, through = posts, source = tags)]
#[has_many(similar_posts: Post, through = tags, source = tagged_posts, scope = loco_orm::Query::distinct)]
#[has_many(ordered_posts: Post, through = tags, source = tagged_posts, scope = loco_orm::Query::distinct)]
pub struct PkAuthor {
    pub id: Id<PkAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(PkAuthor);

/// `Member` for `club_category` (`has_one :club_category, through: :club, source: :category`):
/// `current_membership` is the `CurrentMembership` subtype of `memberships`, whose integer `type`
/// is `1` (a `Membership` enum); the link carries it as its scope.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "members")]
#[has_one(current_membership: PkMembership, foreign_key = member_id, scope = |q| q.filter(PkMembership::type_.eq(1)))]
#[has_one(club: PkClub, through = current_membership, source = club)]
#[has_one(club_category: Category, through = club, source = category)]
pub struct PkMember {
    pub id: Id<PkMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(PkMember);

/// `Membership`.
#[model(table_name = "memberships")]
#[belongs_to(club: PkClub)]
pub struct PkMembership {
    pub id: Id<PkMembership>,
    pub joined_on: Option<NaiveDateTime>,
    pub club_id: Option<Id<PkClub>>,
    pub member_id: Option<Id<PkMember>>,
    #[column(default)]
    pub favorite: Option<bool>,
    #[column(name = "type")]
    pub type_: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(PkMembership);

/// `Club`: `belongs_to :category`.
#[model(table_name = "clubs")]
#[belongs_to(category: Category, foreign_key = category_id)]
pub struct PkClub {
    pub id: Id<PkClub>,
    pub name: Option<String>,
    pub category_id: Option<Id<Category>>,
}
crate::ser_model!(PkClub);
