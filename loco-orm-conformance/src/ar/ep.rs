//! Unit EP (D248): models of the eager/preload rows.
//!
//! - `EpAuthor` / `EpPost`: `Author#posts_with_signature` and `#posts_mentioning_author`, the
//!   instance-dependent scopes (`->(record) { where(..) }`) a preload reads once per owner.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author` (`authors`) with its two owner-dependent relations.
#[model(table_name = "authors")]
#[has_many(posts_with_signature: EpPost, foreign_key = author_id,
    scope_with = |q, author| q.filter(EpPost::title.ilike(format!("%by {}%", author.name.to_lowercase()))))]
#[has_many(posts_mentioning_author: EpPost, foreign_key = author_id,
    scope_with = |q, author| q.filter(EpPost::body.ilike(format!("%{}%", author.name.to_lowercase()))))]
#[has_many(posts_with_extension: EpPost, foreign_key = author_id, scope = |q| q.order(EpPost::title))]
pub struct EpAuthor {
    pub id: Id<EpAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(EpAuthor);

/// `Post` (`posts`).
#[model(table_name = "posts")]
#[belongs_to(author: EpAuthor)]
#[has_many(comments: EpComment, foreign_key = post_id)]
pub struct EpPost {
    pub id: Id<EpPost>,
    pub author_id: Option<Id<EpAuthor>>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
    #[column(default)]
    pub taggings_with_delete_all_count: Option<i32>,
    #[column(default)]
    pub taggings_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub indestructible_tags_count: Option<i32>,
    #[column(default)]
    pub tags_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_with_nullify_count: Option<i32>,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(EpPost);

/// `Comment` (`comments`).
#[model(table_name = "comments")]
#[belongs_to(post: EpPost)]
#[has_many(ratings: EpRating, foreign_key = comment_id)]
pub struct EpComment {
    pub id: Id<EpComment>,
    pub post_id: Id<EpPost>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub author_type: Option<String>,
    pub author_id: Option<i64>,
    pub resource_id: Option<String>,
    pub resource_type: Option<String>,
    pub origin_id: Option<i32>,
    pub origin_type: Option<String>,
    pub developer_id: Option<i32>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
    pub comments: Option<i32>,
    pub company: Option<i32>,
}
crate::ser_model!(EpComment);

/// `Club` (`clubs`): `has_many :memberships`, `has_one :membership`.
#[model(table_name = "clubs")]
#[has_many(memberships: EpMembership, foreign_key = club_id)]
#[has_one(membership: EpMembership, foreign_key = club_id)]
pub struct EpClub {
    pub id: Id<EpClub>,
    pub name: Option<String>,
    pub category_id: Option<i64>,
}
crate::ser_model!(EpClub);

/// `Membership` (`memberships`).
#[model(table_name = "memberships")]
#[belongs_to(club: EpClub, foreign_key = club_id)]
pub struct EpMembership {
    pub id: Id<EpMembership>,
    pub joined_on: Option<NaiveDateTime>,
    pub club_id: Option<Id<EpClub>>,
    pub member_id: Option<i64>,
    #[column(default)]
    pub favorite: Option<bool>,
    #[column(name = "type")]
    pub type_: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(EpMembership);

loco_orm::alias!(
    /// Rails' `posts_comments`: the second read of `posts` in `joins(comments: :post)`.
    pub EpPostsComments = EpPost as "posts_comments"
);

/// `Postesque` (`postesques`): `belongs_to :author, foreign_key: :author_name, primary_key: :name`.
#[model(table_name = "postesques")]
#[belongs_to(author: EpAuthor, foreign_key = author_name, primary_key = name)]
pub struct EpPostesque {
    pub id: Id<EpPostesque>,
    pub author_name: Option<String>,
    pub author_id: Option<String>,
}
crate::ser_model!(EpPostesque);

/// `Category` (`categories`): `has_and_belongs_to_many :posts`.
#[model(table_name = "categories")]
#[has_and_belongs_to_many(posts: EpPost, join_table = "categories_posts", foreign_key = "category_id", association_foreign_key = "post_id")]
pub struct EpCategory {
    pub id: Id<EpCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(EpCategory);

/// `Rating` (`ratings`).
#[model(table_name = "ratings")]
#[belongs_to(comment: EpComment)]
pub struct EpRating {
    pub id: Id<EpRating>,
    pub comment_id: Option<Id<EpComment>>,
    pub value: Option<i32>,
}
crate::ser_model!(EpRating);

// ---- `test_eager_load_multiple_associations_with_references` (L1382): a tree that reads
// `developers` and `contracts` twice, through `mentor` and directly through the habtm ----------

/// `Mentor` (`mentors`): `has_many :developers`.
#[model(table_name = "mentors")]
#[has_many(developers: EpDeveloper, foreign_key = mentor_id)]
pub struct EpMentor {
    pub id: Id<EpMentor>,
    pub name: Option<String>,
}
crate::ser_model!(EpMentor);

/// `Developer` (`developers`): `belongs_to :mentor`, `has_many :contracts`.
#[model(table_name = "developers")]
#[belongs_to(mentor: EpMentor, foreign_key = mentor_id)]
#[has_many(contracts: EpContract, foreign_key = developer_id)]
pub struct EpDeveloper {
    pub id: Id<EpDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<Id<EpMentor>>,
    #[timestamp(none)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(EpDeveloper);

/// `Project` (`projects`): `belongs_to :mentor`, `has_and_belongs_to_many :developers`.
#[model(table_name = "projects")]
#[belongs_to(mentor: EpMentor, foreign_key = mentor_id)]
#[has_and_belongs_to_many(developers: EpDeveloper, join_table = "developers_projects",
    foreign_key = "project_id", association_foreign_key = "developer_id")]
pub struct EpProject {
    pub id: Id<EpProject>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<Id<EpMentor>>,
}
crate::ser_model!(EpProject);

/// `Contract` (`contracts`): `belongs_to :developer`, `attribute :metadata, :json` and
/// `before_save :update_metadata` (`{ code:, company_id:, developer_id: }`). The column holds
/// the JSON text; `Ser` reads it back as the object Rails' attribute is.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "contracts", callbacks)]
#[belongs_to(developer: EpDeveloper, foreign_key = developer_id)]
pub struct EpContract {
    pub id: Id<EpContract>,
    pub developer_id: Option<Id<EpDeveloper>>,
    pub company_id: Option<i64>,
    pub metadata: Option<String>,
    #[column(name = "count")]
    pub count_: Option<i32>,
}

impl crate::ser::Ser for EpContract {
    fn ser(&self) -> ::serde_json::Value {
        let mut v = crate::ser::record(self);
        if let Some(text) = &self.metadata {
            v["attributes"]["metadata"] =
                ::serde_json::from_str(text).unwrap_or(::serde_json::Value::Null);
        }
        v
    }
}

impl Callbacks for EpContract {
    fn callbacks(chain: &mut loco_orm::write::callbacks::Chain<Self>) {
        chain.before_save(|draft| {
            let company = draft.get(Self::company_id);
            let developer = draft.get(Self::developer_id).map(|id| *id.get());
            let code = company.map(|id| format!("{id:08x}"));
            draft.set(
                Self::metadata,
                serde_json::json!({
                    "code": code,
                    "company_id": company,
                    "developer_id": developer,
                })
                .to_string(),
            );
            Ok(())
        });
    }
}

/// `def extension_method; end`, the block of `has_many :posts_with_extension` (`author.rb` L225-227): an
/// extension is a trait on the association's query.
pub trait PostsExtension {
    fn extension_method(&self) {}
}
impl PostsExtension for loco_orm::Query<EpPost, EpPost, ()> {}

/// `Developer` (`developer.rb`): `has_and_belongs_to_many :projects`, as a join model that a
/// condition can name, and `after_find :track_instance_count`.
#[model(table_name = "developers", callbacks)]
#[has_many(developers_projects: EpCountedJoin, foreign_key = developer_id)]
pub struct EpCountedDeveloper {
    pub id: Id<EpCountedDeveloper>,
    pub name: Option<String>,
}
crate::ser_model!(EpCountedDeveloper);

/// `Project` (`project.rb`).
#[model(table_name = "projects")]
pub struct EpCountedProject {
    pub id: Id<EpCountedProject>,
    pub name: Option<String>,
}
crate::ser_model!(EpCountedProject);

/// The `developers_projects` join table.
#[model(table_name = "developers_projects", primary_key = none)]
#[belongs_to(project: EpCountedProject)]
pub struct EpCountedJoin {
    pub developer_id: Id<EpCountedDeveloper>,
    pub project_id: Id<EpCountedProject>,
    pub access_level: Option<i32>,
}

thread_local! {
    static INSTANCES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Callbacks for EpCountedDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_find(|_| INSTANCES.with(|n| n.set(n.get() + 1)));
    }
}

/// `Developer.instance_count`, set to 0 by the read.
#[must_use]
pub fn take_instance_count() -> usize {
    INSTANCES.with(|n| n.replace(0))
}
