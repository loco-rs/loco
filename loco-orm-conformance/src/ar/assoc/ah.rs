//! Unit AH (D393): models of the polymorphic-reference rows that name their own columns.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Member` (`members`).
#[model(table_name = "members")]
pub struct AhMember {
    pub id: Id<AhMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(AhMember);

/// `Sponsor` (`sponsors`): `belongs_to :thing, polymorphic: true, foreign_type: :sponsorable_type,
/// foreign_key: :sponsorable_id`, closed over `Member`.
#[model(table_name = "sponsors")]
pub struct AhSponsor {
    pub id: Id<AhSponsor>,
    pub club_id: Option<i32>,
    #[polymorphic(AhMember = "Member", foreign_type = sponsorable_type, foreign_key = sponsorable_id)]
    pub thing: Option<AhThing>,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(AhSponsor);

/// `Tagging` (`tagging.rb`) with `belongs_to :taggable, polymorphic: true, counter_cache:
/// :tags_count` left optional: `tags(:misc).taggings.create` stores a row with no taggable yet,
/// and a later `<<` / `tagging=` fills the pair. A `SpecialPost` is stored as `Post`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "taggings")]
pub struct AhOptTagging {
    pub id: Id<AhOptTagging>,
    pub tag_id: Option<i32>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(crate::ar::assoc::t3::Post, crate::ar::assoc::t3::SpecialPost = "Post", counter_cache = tags_count)]
    pub taggable: Option<AhOptTaggable>,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(AhOptTagging);

impl crate::ser::Ser for AhOptTaggableRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::Post(p) => p.ser(),
            Self::SpecialPost(p) => p.ser(),
        }
    }
}

// ---- has_one_associations_test.rb: a polymorphic has_one that nullifies both columns ---------

/// `DrinkDesignerWithPolymorphicDependentNullifyChef` (`drink_designers`): `has_one :chef, as:
/// :employable, dependent: :nullify`.
#[model(table_name = "drink_designers")]
#[has_one(chef: AhNullChef, as = employable, dependent = nullify)]
pub struct AhNullDesigner {
    pub id: Id<AhNullDesigner>,
    pub name: Option<String>,
}
crate::ser_model!(AhNullDesigner);

/// `Chef` (`chefs`) with `belongs_to :employable, polymorphic: true` left optional, so a
/// `nullify` can clear the pair.
#[model(table_name = "chefs")]
pub struct AhNullChef {
    pub id: Id<AhNullChef>,
    #[polymorphic(AhNullDesigner = "DrinkDesignerWithPolymorphicDependentNullifyChef")]
    pub employable: Option<AhNullEmployable>,
    pub department_id: Option<Id<crate::ar::assoc::n1::Department>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(AhNullChef);

/// `HasOneStaleTypeOwner` (`humans`): `has_one :stale_type_child, as: :poly_human_without_inverse`.
#[model(table_name = "humans")]
#[has_one(stale_type_child: AhStaleChild, as = poly_human_without_inverse)]
pub struct AhStaleOwner {
    pub id: Id<AhStaleOwner>,
    pub name: Option<String>,
}
crate::ser_model!(AhStaleOwner);

/// `HasOneStaleTypeChild` (`faces`): `belongs_to :poly_human_without_inverse, polymorphic: true`.
#[model(table_name = "faces")]
pub struct AhStaleChild {
    pub id: Id<AhStaleChild>,
    pub description: Option<String>,
    pub human_id: Option<i32>,
    #[polymorphic(AhStaleOwner = "HasOneStaleTypeOwner")]
    pub poly_human_without_inverse: Option<AhStaleRef>,
}
crate::ser_model!(AhStaleChild);

// ---- nested_through_associations_test.rb: `has_many :through` over an STI link ---------------

/// The class names stored in `comments.type`.
#[db_enum]
pub enum StiAhCommentKind {
    #[stored("Comment")]
    Comment,
    #[stored("SpecialComment")]
    SpecialComment,
    #[stored("SubSpecialComment")]
    SubSpecialComment,
}

fn live_special(q: Query<AhSpecialComment>) -> Query<AhSpecialComment> {
    q.filter(AhSpecialComment::deleted_at.is_null())
}

/// `Post`: `has_many :special_comments`, `:special_comments_ratings` (through them, source
/// `:ratings`) and `:special_comments_ratings_taggings` (through those, source `:taggings`).
#[model(table_name = "posts")]
#[has_many(special_comments: AhSpecialComment, foreign_key = post_id)]
#[has_many(special_comments_ratings: AhRating, through = special_comments, source = ratings)]
#[has_many(special_comments_ratings_taggings: AhTagging, through = special_comments_ratings, source = taggings)]
pub struct AhPost {
    pub id: Id<AhPost>,
    pub author_id: Option<i64>,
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
crate::ser_model!(AhPost);

/// `Comment`: the STI base of `SpecialComment`.
#[model(table_name = "comments", sti(column = type_))]
pub struct AhComment {
    pub id: Id<AhComment>,
    pub post_id: Id<AhPost>,
    #[column(name = "type")]
    pub type_: Option<StiAhCommentKind>,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(AhComment);

/// `SpecialComment < Comment`: `default_scope { where(deleted_at: nil) }`, `has_many :ratings`;
/// `SubSpecialComment < SpecialComment` is a descendant.
#[model(
    table_name = "comments",
    default_scope = live_special,
    sti(column = type_, kinds = [StiAhCommentKind::SpecialComment, StiAhCommentKind::SubSpecialComment], within = [AhComment])
)]
#[has_many(ratings: AhRating, foreign_key = comment_id)]
pub struct AhSpecialComment {
    pub id: Id<AhSpecialComment>,
    pub post_id: Id<AhPost>,
    #[column(name = "type")]
    pub type_: StiAhCommentKind,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(AhSpecialComment);

/// `Rating`: `has_many :taggings, as: :taggable`.
#[model(table_name = "ratings")]
#[has_many(taggings: AhTagging, as = taggable)]
pub struct AhRating {
    pub id: Id<AhRating>,
    pub comment_id: Option<i32>,
    pub value: Option<i32>,
}
crate::ser_model!(AhRating);

/// `Tagging`: `belongs_to :taggable, polymorphic: true`, closed over the two classes the fixtures
/// tag.
#[model(table_name = "taggings")]
pub struct AhTagging {
    pub id: Id<AhTagging>,
    pub tag_id: Option<i32>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(AhPost = "Post", AhRating = "Rating")]
    pub taggable: AhTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(AhTagging);

// ---- belongs_to_associations_test.rb: a polymorphic reference whose key column is a string ----

/// `Comment` (`comments`): `belongs_to :author, polymorphic: true` over an integer key and
/// `belongs_to :resource, polymorphic: true` over `t.string :resource_id` (D415 `id_text`).
#[model(table_name = "comments")]
pub struct AhStrComment {
    pub id: Id<AhStrComment>,
    #[polymorphic(crate::ar::assoc::Author, no_from)]
    pub author: Option<AhStrCommentAuthor>,
    #[polymorphic(AhMember = "Member", id_text, no_from)]
    pub resource: Option<AhStrCommentResource>,
}
crate::ser_model!(AhStrComment);

impl From<Id<crate::ar::assoc::Author>> for AhStrCommentAuthor {
    fn from(id: Id<crate::ar::assoc::Author>) -> Self {
        Self::Author(id)
    }
}

impl From<Id<AhMember>> for AhStrCommentResource {
    fn from(id: Id<AhMember>) -> Self {
        Self::AhMember(id)
    }
}

impl crate::ser::Ser for AhStrCommentAuthorRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::Author(a) => a.ser(),
        }
    }
}

impl crate::ser::Ser for AhStrCommentResourceRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::AhMember(m) => m.ser(),
        }
    }
}

/// The same `comments` row with its two key columns as they are stored.
#[model(table_name = "comments")]
pub struct AhStrCommentRaw {
    pub id: Id<AhStrCommentRaw>,
    pub author_id: Option<i64>,
    pub resource_id: Option<String>,
    pub resource_type: Option<String>,
}
crate::ser_model!(AhStrCommentRaw);

// ---- belongs_to_associations_test.rb: a polymorphic reference by a column (D415 `primary_key`) ----

/// `Essay` (`essays`): `belongs_to :writer, primary_key: :name, polymorphic: true`; the key
/// column `writer_id` holds the author's `name`.
#[model(table_name = "essays")]
pub struct AhEssay {
    pub id: Id<AhEssay>,
    #[polymorphic(crate::ar::assoc::Author = "Author", primary_key = name)]
    pub writer: Option<AhEssayWriter>,
}
crate::ser_model!(AhEssay);

impl crate::ser::Ser for AhEssayWriterRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::Author(a) => a.ser(),
        }
    }
}

/// The same `essays` row with its two reference columns as they are stored.
#[model(table_name = "essays")]
pub struct AhEssayRaw {
    pub id: Id<AhEssayRaw>,
    pub writer_id: Option<String>,
    pub writer_type: Option<String>,
}
crate::ser_model!(AhEssayRaw);

// ---- eager_test.rb L1472: preloading the polymorphic `writer` of an author's essays (SR) --------

/// `Author` with `has_many :essays, primary_key: :name, as: :writer`.
#[model(table_name = "authors")]
#[has_many(essays: SrEssay, as = writer, primary_key = name)]
pub struct SrAuthor {
    pub id: Id<SrAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(SrAuthor);

/// `Owner` (`owners`, keyed on `owner_id`), read by the essay's name.
#[model(table_name = "owners")]
pub struct SrOwner {
    #[primary_key]
    pub owner_id: Id<SrOwner>,
    pub name: Option<String>,
    pub essay_id: Option<String>,
}
crate::ser_model!(SrOwner);

/// `Essay`: `belongs_to :writer, primary_key: :name, polymorphic: true`, `has_one :owner,
/// primary_key: :name`.
#[model(table_name = "essays")]
#[has_one(owner: SrOwner, foreign_key = essay_id, primary_key = name)]
pub struct SrEssay {
    pub id: Id<SrEssay>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
    #[polymorphic(SrAuthor = "Author", primary_key = name)]
    pub writer: Option<SrEssayWriter>,
    pub category_id: Option<String>,
    pub author_id: Option<String>,
    pub book_id: Option<i64>,
}
crate::ser_model!(SrEssay);

impl crate::ser::Ser for SrEssayWriterRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::SrAuthor(a) => a.ser(),
        }
    }
}

// ---- join_model_test.rb: a stored tagging adopted by a new post (D436) -----------------------

/// `Post` with `has_one :tagging, as: :taggable` (`join_model_test.rb:145`); `title` and `body`
/// are the two NOT NULL columns the test sets on `Post.new`.
#[model(table_name = "posts")]
#[has_one(tagging: AhOneTagging, as = taggable)]
pub struct AhOnePost {
    pub id: Id<AhOnePost>,
    pub title: String,
    pub body: String,
    #[column(default)]
    pub tags_count: Option<i32>,
}
crate::ser_model!(AhOnePost);

/// `Tagging` whose taggable is optional (`tags(:misc).taggings.create` stores no taggable yet)
/// and closed over [`AhOnePost`], stored as `Post`.
#[model(table_name = "taggings")]
pub struct AhOneTagging {
    pub id: Id<AhOneTagging>,
    pub tag_id: Option<i32>,
    #[polymorphic(AhOnePost = "Post", counter_cache = tags_count)]
    pub taggable: Option<AhOneTaggable>,
}
crate::ser_model!(AhOneTagging);

// ---- nested_through_associations_test.rb L642: a through over a string key with `as: :writer` (SR) ----

/// `Post`: `has_and_belongs_to_many :categories`, `has_many :essays, through: :categories`,
/// `has_many :authors_of_essays_named_bob, -> { where(name: "Bob") }, through: :essays,
/// source: :writer, source_type: "Author"`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "posts")]
#[has_and_belongs_to_many(categories: SrNCategory, join_table = "categories_posts", foreign_key = "post_id", association_foreign_key = "category_id")]
#[has_many(essays: SrNEssay, through = categories, source = essays)]
#[has_many(authors_of_essays_named_bob: SrAuthor, through = essays, source = writer, scope = |q| q.filter(SrAuthor::name.eq("Bob")))]
pub struct SrNPost {
    pub id: Id<SrNPost>,
    pub title: String,
    pub body: String,
    #[column(default)]
    pub tags_count: Option<i32>,
}
crate::ser_model!(SrNPost);

/// `Category#essays`: `has_many :essays, primary_key: :name`, the `Author`-written ones (the
/// `writer_type` test of the `source_type` is the link's filter, as for `HmCategory`).
#[model(table_name = "categories")]
#[has_many(essays: SrNEssay, foreign_key = category_id, primary_key = name, scope = |q| q.filter(SrNEssay::writer_type.eq("Author")))]
pub struct SrNCategory {
    pub id: Id<SrNCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(SrNCategory);

/// `Essay#writer` over `authors.name`, read as a plain `belongs_to`.
#[model(table_name = "essays")]
#[belongs_to(writer: SrAuthor, foreign_key = writer_id, primary_key = name)]
pub struct SrNEssay {
    pub id: Id<SrNEssay>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
    pub writer_id: Option<String>,
    pub writer_type: Option<String>,
    pub category_id: Option<String>,
    pub author_id: Option<String>,
    pub book_id: Option<i64>,
}
crate::ser_model!(SrNEssay);

/// `Post::CategoryPost` (`categories_posts`).
#[model(table_name = "categories_posts")]
pub struct SrNCategoryPost {
    pub id: Id<SrNCategoryPost>,
    pub category_id: Id<SrNCategory>,
    pub post_id: Id<SrNPost>,
}
crate::ser_model!(SrNCategoryPost);
