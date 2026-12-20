//! Unit HT (D202): the models of the `has_many_through_associations_test` remainder.
#![allow(missing_docs)]

use crate::ar::assoc::t3;
use loco_orm::prelude::*;

/// `Author`: `has_many :posts`, `has_many :comments, through: :posts` (the STI `Post` and
/// `Comment` of `t3`), `has_many :essays_2, primary_key: :name, class_name: "Essay",
/// foreign_key: :author_id` and the categories through it.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "authors")]
#[has_many(posts: t3::Post, foreign_key = author_id)]
#[has_many(comments: t3::Comment, through = posts, source = comments)]
#[belongs_to(author_address: HtAuthorAddress, foreign_key = author_address_id)]
#[belongs_to(author_address_extra: HtAuthorAddress, foreign_key = author_address_extra_id)]
#[has_many(categorizations: HtCategorization, foreign_key = author_id)]
#[has_many(special_categorizations: HtCategorization, foreign_key = author_id, scope = |q| q.filter(HtCategorization::special.eq(true)))]
#[has_many(nonspecial_categorizations: HtCategorization, foreign_key = author_id, scope = |q| q.filter(HtCategorization::special.eq(false)))]
#[has_many(special_categories_with_condition: HtCategory, through = special_categorizations, source = category)]
#[has_many(nonspecial_categories_with_condition: HtCategory, through = nonspecial_categorizations, source = category)]
#[has_many(essays_2: HtEssay, foreign_key = author_id, primary_key = name)]
#[has_many(essay_categories_2: HtCategory, through = essays_2, source = category)]
#[has_many(comments_for_first_author: t3::Comment, through = posts, source = comments,
    scope = |q| q.joins(t3::Comment::post).filter(t3::Post::author_id.eq(Id::<t3::Author>::new(1))))]
#[has_many(posts_sorted_by_id_limited: t3::Post, foreign_key = author_id,
    scope = |q| q.order(t3::Post::id).limit(1))]
#[has_many(unordered_comments: t3::Comment, through = posts_sorted_by_id_limited, source = comments,
    scope = |q| q.unscope(loco_orm::Clause::Order).distinct())]
#[has_many(posts_with_where_default_scope: HtPostWd, foreign_key = author_id)]
#[has_many(comments_on_posts_with_where_default_scope: HtCommentWd, through = posts_with_where_default_scope, source = comments)]
pub struct HtAuthor {
    pub id: Id<HtAuthor>,
    pub name: String,
    pub author_address_id: Option<Id<HtAuthorAddress>>,
    pub author_address_extra_id: Option<Id<HtAuthorAddress>>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(HtAuthor);

// ---- tags and taggings: the counters of a polymorphic `taggable` --------------------------------

/// The class names stored in `taggings.type` (`Tagging` itself is stored as NULL).
#[db_enum]
pub enum WhichTagging {
    #[stored("IndestructibleTagging")]
    IndestructibleTagging,
}

/// `Post`: the taggings (`has_many :taggings, as: :taggable, counter_cache: :tags_count`), the
/// indestructible ones (`counter_cache: :indestructible_tags_count`) and the tags through them.
#[model(table_name = "posts")]
#[has_many(taggings: HtTagging, as = taggable, counter_cache = tags_count)]
#[has_many(tags: HtTag, through = taggings, source = tag)]
#[has_many(tags_with_destroy: HtTag, through = taggings, source = tag, dependent = delete, counter_cache = tags_with_destroy_count)]
#[has_many(tags_with_nullify: HtTag, through = taggings, source = tag, dependent = nullify, counter_cache = tags_with_nullify_count)]
#[has_many(indestructible_taggings: HtIndestructibleTagging, as = taggable, counter_cache = indestructible_tags_count)]
#[has_many(indestructible_tags: HtTag, through = indestructible_taggings, source = tag)]
#[has_many(categorizations: HtCategorization, foreign_key = post_id)]
#[has_many(named_categories: HtCategory, through = categorizations, source = named_category)]
#[belongs_to(author: HtAuthor)]
#[has_many(author_addresses: HtAuthorAddress, through = author, source = author_address)]
#[belongs_to(author_with_address: HtAuthor, foreign_key = author_id)]
#[has_many(author_address_extra_with_address: HtAuthorAddress, through = author_with_address, source = author_address_extra)]
#[has_many(readers: HtReader, foreign_key = post_id)]
#[has_many(people: HtPerson, through = readers, source = person)]
#[has_many(lazy_readers: HtLazyReader, foreign_key = post_id)]
#[has_many(lazy_people: HtPerson, through = lazy_readers, source = person)]
#[has_many(lazy_readers_unscope_skimmers: HtLazyReader, foreign_key = post_id, scope = |q| q.unscope(HtLazyReader::skimmer))]
#[has_many(lazy_people_unscope_skimmers: HtPerson, through = lazy_readers_unscope_skimmers, source = person)]
pub struct HtPost {
    pub id: Id<HtPost>,
    pub author_id: Option<Id<HtAuthor>>,
    pub title: String,
    pub body: String,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub indestructible_tags_count: Option<i32>,
    #[column(default)]
    pub tags_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_with_nullify_count: Option<i32>,
}
crate::ser_model!(HtPost);

/// A `tags` row.
#[model(table_name = "tags")]
#[has_many(taggings: HtTagging, foreign_key = tag_id)]
#[has_many(tagged_posts: HtPost, through = taggings, source = taggable, source_type = HtPost)]
pub struct HtTag {
    pub id: Id<HtTag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(HtTag);

/// `Tagging`: `belongs_to :tag`, `belongs_to :taggable, polymorphic: true, counter_cache:
/// :tags_count`.
#[model(table_name = "taggings", sti(column = type_))]
#[belongs_to(tag: HtTag)]
pub struct HtTagging {
    pub id: Id<HtTagging>,
    pub tag_id: Option<Id<HtTag>>,
    #[polymorphic(HtPost = "Post", counter_cache = tags_count)]
    pub taggable: HtTaggingTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<WhichTagging>,
}
crate::ser_model!(HtTagging);

/// `IndestructibleTagging < Tagging`: `before_destroy { throw :abort }`.
#[model(table_name = "taggings", callbacks, sti(column = type_, kinds = [WhichTagging::IndestructibleTagging], within = [HtTagging]))]
#[belongs_to(tag: HtTag)]
pub struct HtIndestructibleTagging {
    pub id: Id<HtIndestructibleTagging>,
    pub tag_id: Option<Id<HtTag>>,
    #[polymorphic(HtPost = "Post", counter_cache = tags_count)]
    pub taggable: HtIndestructibleTaggingTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: WhichTagging,
}
crate::ser_model!(HtIndestructibleTagging);

impl Callbacks for HtIndestructibleTagging {
    fn before_destroy(&self) -> Result<()> {
        Err(Error::aborted::<Self>(Op::Delete))
    }
}

// ---- categories named by `name` ----------------------------------------------------------------

/// A `categories` row.
#[model(table_name = "categories")]
pub struct HtCategory {
    pub id: Id<HtCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(HtCategory);

/// `Essay`: `belongs_to :category, primary_key: :name` and the string `author_id`.
#[model(table_name = "essays")]
#[belongs_to(category: HtCategory, foreign_key = category_id, primary_key = name)]
pub struct HtEssay {
    pub id: Id<HtEssay>,
    pub name: Option<String>,
    pub category_id: Option<String>,
    pub writer_id: Option<String>,
    pub writer_type: Option<String>,
    pub author_id: Option<String>,
}
crate::ser_model!(HtEssay);

/// `Categorization`: `belongs_to :named_category, class_name: "Category", primary_key: :name,
/// foreign_key: :named_category_name`.
#[model(table_name = "categorizations")]
#[belongs_to(category: HtCategory)]
#[belongs_to(named_category: HtCategory, foreign_key = named_category_name, primary_key = name)]
pub struct HtCategorization {
    pub id: Id<HtCategorization>,
    pub category_id: Option<Id<HtCategory>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i64>,
    pub author_id: Option<Id<HtAuthor>>,
    pub special: Option<bool>,
}
crate::ser_model!(HtCategorization);

// ---- readers, lazy readers and the people who read -------------------------------------------------

/// A `people` row.
#[model(table_name = "people")]
pub struct HtPerson {
    pub id: Id<HtPerson>,
    pub first_name: String,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(HtPerson);

/// `Reader`: `belongs_to :post`, `belongs_to :person`.
#[model(table_name = "readers")]
#[belongs_to(person: HtPerson)]
pub struct HtReader {
    pub id: Id<HtReader>,
    pub post_id: Id<HtPost>,
    pub person_id: Id<HtPerson>,
    #[column(default)]
    pub skimmer: Option<bool>,
}
crate::ser_model!(HtReader);

/// `LazyReader`: `default_scope -> { where(skimmer: true) }`, `belongs_to :person`.
#[model(table_name = "readers", default_scope = skimmers_only)]
#[belongs_to(person: HtPerson)]
pub struct HtLazyReader {
    pub id: Id<HtLazyReader>,
    pub post_id: Id<HtPost>,
    pub person_id: Id<HtPerson>,
    #[column(default)]
    pub skimmer: Option<bool>,
}
crate::ser_model!(HtLazyReader);

fn skimmers_only(q: Query<HtLazyReader>) -> Query<HtLazyReader> {
    q.filter(HtLazyReader::skimmer.eq(true))
}

// ---- a default scope on the join model and on the target ---------------------------------------------

/// `PostWithWhereDefaultScope`: `default_scope { where(deleted_at: nil) }`, `has_many :comments,
/// -> { unscope(where: :deleted_at) }`.
#[model(table_name = "posts", default_scope = live_post)]
#[has_many(comments: HtCommentWd, foreign_key = post_id, scope = |q| q.unscope(HtCommentWd::deleted_at))]
pub struct HtPostWd {
    pub id: Id<HtPostWd>,
    pub author_id: Option<Id<HtAuthor>>,
    pub title: String,
    pub body: String,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(HtPostWd);

fn live_post(q: Query<HtPostWd>) -> Query<HtPostWd> {
    q.filter(HtPostWd::deleted_at.is_null())
}

/// `CommentOnPostWithWhereDefaultScope`: `default_scope { where(deleted_at: nil) }`.
///
/// A subclass of `Comment`, so it reads the rows stored as its own class.
#[model(table_name = "comments", default_scope = live_comment)]
pub struct HtCommentWd {
    pub id: Id<HtCommentWd>,
    pub post_id: Id<HtPostWd>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(HtCommentWd);

fn live_comment(q: Query<HtCommentWd>) -> Query<HtCommentWd> {
    q.filter(HtCommentWd::type_.eq("CommentOnPostWithWhereDefaultScope"))
        .filter(HtCommentWd::deleted_at.is_null())
}

// ---- users and families: a scoped link read twice ----------------------------------------------------

/// `User`: `has_one :family_tree, -> { where(token: nil) }, foreign_key: "member_id"`, `has_one
/// :family, through: :family_tree`, `has_many :family_members, through: :family, source: :members`.
#[model(table_name = "users")]
#[has_one(family_tree: HtFamilyTree, foreign_key = member_id, scope = |q| q.filter(HtFamilyTree::token.is_null()))]
#[has_one(family: HtFamily, through = family_tree, source = family)]
#[has_many(family_members: HtUser, through = family, source = members)]
pub struct HtUser {
    pub id: Id<HtUser>,
    pub token: Option<String>,
}
crate::ser_model!(HtUser);

/// `Family`: `has_many :family_trees, -> { where(token: nil) }`, `has_many :members, through:
/// :family_trees`.
#[model(table_name = "families")]
#[has_many(family_trees: HtFamilyTree, foreign_key = family_id, scope = |q| q.filter(HtFamilyTree::token.is_null()))]
#[has_many(members: HtUser, through = family_trees, source = member)]
pub struct HtFamily {
    pub id: Id<HtFamily>,
}
crate::ser_model!(HtFamily);

/// `FamilyTree`: `belongs_to :member, class_name: "User"`, `belongs_to :family`.
#[model(table_name = "family_trees")]
#[belongs_to(member: HtUser, foreign_key = member_id)]
#[belongs_to(family: HtFamily)]
pub struct HtFamilyTree {
    pub id: Id<HtFamilyTree>,
    pub family_id: Option<Id<HtFamily>>,
    pub member_id: Option<Id<HtUser>>,
    pub token: Option<String>,
}
crate::ser_model!(HtFamilyTree);

/// An `author_addresses` row.
#[model(table_name = "author_addresses")]
pub struct HtAuthorAddress {
    pub id: Id<HtAuthorAddress>,
}
crate::ser_model!(HtAuthorAddress);

// ---- a zine whose interests point at a polymorphic human -----------------------------------------------

/// `Human` (`humans`).
#[model(table_name = "humans")]
pub struct HtHuman {
    pub id: Id<HtHuman>,
    pub name: Option<String>,
}
crate::ser_model!(HtHuman);

/// `Zine`: `has_many :interests`, `has_many :polymorphic_humans, through: :interests, source_type:
/// "Human"`.
#[model(table_name = "zines")]
#[has_many(interests: HtInterest, foreign_key = zine_id)]
#[has_many(polymorphic_humans: HtHuman, through = interests, source = polymorphic_human, source_type = HtHuman)]
pub struct HtZine {
    pub id: Id<HtZine>,
    pub title: Option<String>,
}
crate::ser_model!(HtZine);

/// `Interest`: `belongs_to :polymorphic_human, polymorphic: true`, `belongs_to :zine`.
#[model(table_name = "interests")]
pub struct HtInterest {
    pub id: Id<HtInterest>,
    pub topic: Option<String>,
    pub human_id: Option<i32>,
    #[polymorphic(HtHuman = "Human")]
    pub polymorphic_human: HtInterestPolymorphicHuman,
    pub zine_id: Option<i32>,
}
crate::ser_model!(HtInterest);

// ---- a default scope that reads the current member ----------------------------------------------------

thread_local! {
    static CURRENT_MEMBER: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}

/// `TenantMembership.current_member = member` (a `cattr_accessor`, so thread-local state).
pub fn set_current_member(member: Option<i64>) {
    CURRENT_MEMBER.with(|current| current.set(member));
}

/// `Member`: `has_many :tenant_memberships`, `has_many :tenant_clubs, through:
/// :tenant_memberships, source: :club`.
#[model(table_name = "members")]
#[has_many(tenant_memberships: HtTenantMembership, foreign_key = member_id)]
#[has_many(tenant_clubs: HtClub, through = tenant_memberships, source = club)]
pub struct HtMember {
    pub id: Id<HtMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(HtMember);

/// A `clubs` row.
#[model(table_name = "clubs")]
#[has_many(distinct_memberships: HtMembership, foreign_key = club_id, scope = loco_orm::Query::distinct)]
#[has_many(special_favorites: HtMember, through = distinct_memberships, source = member)]
pub struct HtClub {
    pub id: Id<HtClub>,
    pub name: Option<String>,
    pub category_id: Option<i32>,
}
crate::ser_model!(HtClub);

/// `TenantMembership < Membership` (`type` 4): `default_scope -> { current_member ? where(member:
/// current_member) : all }`.
#[model(table_name = "memberships", default_scope = tenant_scope)]
#[belongs_to(member: HtMember)]
#[belongs_to(club: HtClub)]
pub struct HtTenantMembership {
    pub id: Id<HtTenantMembership>,
    pub club_id: Option<Id<HtClub>>,
    pub member_id: Option<Id<HtMember>>,
    #[column(name = "type")]
    pub type_: Option<i32>,
}
crate::ser_model!(HtTenantMembership);

fn tenant_scope(q: Query<HtTenantMembership>) -> Query<HtTenantMembership> {
    let q = q.filter(HtTenantMembership::type_.eq(4));
    match CURRENT_MEMBER.with(std::cell::Cell::get) {
        Some(member) => q.filter(HtTenantMembership::member_id.eq(Id::<HtMember>::new(member))),
        None => q,
    }
}

// ---- an owner's toys through its pets ------------------------------------------------------------------

/// `Owner`: `has_many :pets, -> { order "pets.name desc" }`, `has_many :toys, through: :pets`.
#[model(table_name = "owners")]
#[has_many(pets: HtPet, foreign_key = owner_id, scope = |q| q.order(HtPet::name.desc()))]
#[has_many(toys: HtToy, through = pets, source = toys)]
pub struct HtOwner {
    #[primary_key]
    pub owner_id: Id<HtOwner>,
    pub name: Option<String>,
}
crate::ser_model!(HtOwner);

/// `Pet`: `has_many :toys`.
#[model(table_name = "pets")]
#[has_many(toys: HtToy, foreign_key = pet_id)]
pub struct HtPet {
    #[primary_key]
    pub pet_id: Id<HtPet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<HtOwner>>,
    #[column(name = "integer")]
    pub integer_: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(HtPet);

/// `Toy`: `belongs_to :pet`, `scope :with_pet, -> { joins(:pet) }`.
#[model(table_name = "toys")]
#[belongs_to(pet: HtPet)]
pub struct HtToy {
    #[primary_key]
    pub toy_id: Id<HtToy>,
    pub name: Option<String>,
    pub pet_id: Option<Id<HtPet>>,
    #[column(name = "integer")]
    pub integer_: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(HtToy);

/// `Membership`: `belongs_to :member`.
#[model(table_name = "memberships")]
#[belongs_to(member: HtMember)]
pub struct HtMembership {
    pub id: Id<HtMembership>,
    pub club_id: Option<Id<HtClub>>,
    pub member_id: Option<Id<HtMember>>,
}
crate::ser_model!(HtMembership);
