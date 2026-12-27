//! Unit XD models for the preload-grouping rows of `associations_test.rb`
//! (`test_preload_can_group_multi_level_ping_pong_through`): `Author#similar_posts`
//! (`-> { distinct }, through: :tags, source: :tagged_posts`), `Author#favorite_authors`
//! (`-> { order("name") }, through: :author_favorites`) and `Tagging.belongs_to :tag,
//! -> { includes(:tagging) }`, a relation scope that preloads.
#![allow(missing_docs)]

use super::f1::Comment;
use loco_orm::prelude::*;

#[model(table_name = "authors")]
#[belongs_to(author_address: XdAuthorAddress)]
#[has_many(posts: XdPost, foreign_key = author_id)]
#[has_many(posts_by_id: XdPost, foreign_key = author_id, scope = |q| q.order(XdPost::id))]
#[has_many(tags: XdTag, through = posts, source = tags)]
#[has_many(similar_posts: XdPost, through = tags, source = tagged_posts, scope = loco_orm::Query::distinct)]
#[has_many(author_favorites: XdAuthorFavorite, foreign_key = author_id)]
#[has_many(
    favorite_authors: XdAuthor,
    through = author_favorites,
    source = favorite_author,
    scope = |q| q.order(XdAuthor::name)
)]
pub struct XdAuthor {
    pub id: Id<XdAuthor>,
    pub name: String,
    pub author_address_id: Option<Id<XdAuthorAddress>>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(XdAuthor);

/// `AuthorFavorite`: `belongs_to :author`, `belongs_to :favorite_author`.
#[model(table_name = "author_favorites")]
#[belongs_to(author: XdAuthor)]
#[belongs_to(favorite_author: XdAuthor, foreign_key = favorite_author_id)]
pub struct XdAuthorFavorite {
    pub id: Id<XdAuthorFavorite>,
    pub author_id: Option<Id<XdAuthor>>,
    pub favorite_author_id: Option<Id<XdAuthor>>,
}
crate::ser_model!(XdAuthorFavorite);

/// `Post`: `has_many :comments`, `:taggings, as: :taggable`, `:tags, through: :taggings`.
#[model(table_name = "posts")]
#[belongs_to(author: XdAuthor)]
#[belongs_to(author_with_address: XdAuthor, foreign_key = author_id, scope = |q| q.includes(XdAuthor::author_address))]
#[belongs_to(author_with_the_letter_a: XdAuthor, foreign_key = author_id, scope = |q| q.filter(XdAuthor::name.contains("a")))]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_many(taggings: XdPostTagging, as = taggable)]
#[has_many(tags: XdTag, through = taggings, source = tag)]
#[has_many(funky_tags: XdTag, through = taggings, source = tag)]
pub struct XdPost {
    pub id: Id<XdPost>,
    pub author_id: Option<Id<XdAuthor>>,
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
crate::ser_model!(XdPost);

/// `Tag`: `has_many :taggings`, `has_one :tagging`, `has_many :tagged_posts, through: :taggings`.
/// `plain_tagging` is `tagging` over the open `taggable_type`: the fixtures hold types with no model.
#[model(table_name = "tags")]
#[has_many(taggings: XdPostTagging, foreign_key = tag_id)]
#[has_one(tagging: XdPostTagging, foreign_key = tag_id)]
#[has_one(plain_tagging: XdPlainTagging, foreign_key = tag_id)]
#[has_many(tagged_posts: XdPost, through = taggings, source = taggable, source_type = XdPost)]
pub struct XdTag {
    pub id: Id<XdTag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(XdTag);

/// `Tagging`: `belongs_to :tag, -> { includes(:tagging) }`, `belongs_to :taggable, polymorphic: true`.
#[model(table_name = "taggings")]
#[belongs_to(tag: XdTag, scope = |q| q.includes(XdTag::tagging))]
pub struct XdPostTagging {
    pub id: Id<XdPostTagging>,
    pub tag_id: Option<Id<XdTag>>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(XdPost = "Post")]
    pub taggable: XdTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XdPostTagging);

/// `Tagging` with `taggable_type` as text: any type the fixtures hold.
#[model(table_name = "taggings")]
pub struct XdPlainTagging {
    pub id: Id<XdPlainTagging>,
    pub tag_id: Option<Id<XdTag>>,
    pub taggable_type: Option<String>,
}
crate::ser_model!(XdPlainTagging);

/// `AuthorAddress`.
#[model(table_name = "author_addresses")]
pub struct XdAuthorAddress {
    pub id: Id<XdAuthorAddress>,
}
crate::ser_model!(XdAuthorAddress);

/// `Postesque` (`postesques`): `author_id` is a `string` column that `belongs_to :author_with_address`
/// and `:author_with_the_letter_a` read as the author's integer id.
#[model(table_name = "postesques")]
#[belongs_to(author_with_address: XdAuthor, foreign_key = author_id)]
#[belongs_to(author_with_the_letter_a: XdAuthor, foreign_key = author_id)]
pub struct XdPostesque {
    pub id: Id<XdPostesque>,
    pub author_name: Option<String>,
    pub author_id: Option<String>,
}
crate::ser_model!(XdPostesque);

// ---- the same models with the inverse declared (`with_automatic_scope_inversing(tag_reflection,
// taggings_reflection)`, associations_test.rb:1204): `Tagging.tag` names `Tag.tagging` as its
// inverse, so the rows read for `tag` already hold what its scope preloads.

#[model(table_name = "authors")]
#[has_many(posts: XdPostI, foreign_key = author_id)]
#[has_many(tags: XdTagI, through = posts, source = tags)]
#[has_many(similar_posts: XdPostI, through = tags, source = tagged_posts, scope = loco_orm::Query::distinct)]
#[has_many(author_favorites: XdAuthorFavoriteI, foreign_key = author_id)]
#[has_many(
    favorite_authors: XdAuthorI,
    through = author_favorites,
    source = favorite_author,
    scope = |q| q.order(XdAuthorI::name)
)]
pub struct XdAuthorI {
    pub id: Id<XdAuthorI>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(XdAuthorI);

/// `AuthorFavorite`: `belongs_to :author`, `belongs_to :favorite_author`.
#[model(table_name = "author_favorites")]
#[belongs_to(author: XdAuthorI)]
#[belongs_to(favorite_author: XdAuthorI, foreign_key = favorite_author_id)]
pub struct XdAuthorFavoriteI {
    pub id: Id<XdAuthorFavoriteI>,
    pub author_id: Option<Id<XdAuthorI>>,
    pub favorite_author_id: Option<Id<XdAuthorI>>,
}
crate::ser_model!(XdAuthorFavoriteI);

/// `Post`: `has_many :comments`, `:taggings, as: :taggable`, `:tags, through: :taggings`.
#[model(table_name = "posts")]
#[belongs_to(author: XdAuthorI)]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_many(taggings: XdPostTaggingI, as = taggable)]
#[has_many(tags: XdTagI, through = taggings, source = tag)]
pub struct XdPostI {
    pub id: Id<XdPostI>,
    pub author_id: Option<Id<XdAuthorI>>,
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
crate::ser_model!(XdPostI);

/// `Tag`: `has_many :taggings`, `has_one :tagging`, `has_many :tagged_posts, through: :taggings`.
#[model(table_name = "tags")]
#[has_many(taggings: XdPostTaggingI, foreign_key = tag_id)]
#[has_one(tagging: XdPostTaggingI, foreign_key = tag_id)]
#[has_many(tagged_posts: XdPostI, through = taggings, source = taggable, source_type = XdPostI)]
pub struct XdTagI {
    pub id: Id<XdTagI>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(XdTagI);

/// `Tagging`: `belongs_to :tag, -> { includes(:tagging) }`, `belongs_to :taggable, polymorphic: true`.
#[model(table_name = "taggings")]
#[belongs_to(tag: XdTagI, scope = |q| q.includes(XdTagI::tagging), inverse_of = tagging)]
pub struct XdPostTaggingI {
    pub id: Id<XdPostTaggingI>,
    pub tag_id: Option<Id<XdTagI>>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(XdPostI = "Post")]
    pub taggable: XdTaggableI,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XdPostTaggingI);

// ---- `counter_cache_updates_in_memory_after_update_with_inverse_of_enabled` (has_many_associations_test.rb:1424)

/// `Category`: `has_many :categorizations, counter_cache: true` over `categories.categorizations_count`.
#[model(table_name = "categories")]
#[has_many(categorizations: XdCategorization, foreign_key = category_id, counter_cache = categorizations_count)]
pub struct XdCategory {
    pub id: Id<XdCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(XdCategory);

/// `Categorization`: `belongs_to :category`.
#[model(table_name = "categorizations")]
#[belongs_to(category: XdCategory, counter_cache = categorizations_count)]
pub struct XdCategorization {
    pub id: Id<XdCategorization>,
    pub category_id: Option<Id<XdCategory>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i64>,
    pub author_id: Option<i64>,
    pub special: Option<bool>,
}
crate::ser_model!(XdCategorization);

// ---- belongs_to with `select(:id)` (belongs_to_associations_test.rb:597, 602) -------------------

/// `Author` read through `select(:id)`: a model of the one column.
#[model(table_name = "authors")]
pub struct XdAuthorOnlyId {
    pub id: Id<XdAuthorOnlyId>,
}
crate::ser_model!(XdAuthorOnlyId);

/// `Post`: `belongs_to :author_with_select, -> { select(:id) }, class_name: "Author"`.
#[model(table_name = "posts")]
#[belongs_to(author_with_select: XdAuthorOnlyId, foreign_key = author_id)]
pub struct XdPostWithSelect {
    pub id: Id<XdPostWithSelect>,
    pub author_id: Option<Id<XdAuthorOnlyId>>,
}
crate::ser_model!(XdPostWithSelect);

/// `Firm` read through `select("id")`: the key and the single-table-inheritance `type`.
#[model(table_name = "companies")]
pub struct XdFirmOnlyId {
    pub id: Id<XdFirmOnlyId>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XdFirmOnlyId);

/// `Client`: `belongs_to :firm_with_select, -> { select("id") }, class_name: "Firm", foreign_key: "firm_id"`.
#[model(table_name = "companies")]
#[belongs_to(firm_with_select: XdFirmOnlyId, foreign_key = firm_id)]
pub struct XdClientWithSelect {
    pub id: Id<XdClientWithSelect>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<XdFirmOnlyId>>,
}
crate::ser_model!(XdClientWithSelect);

// ---- `taking_with_inverse_of` (has_many_associations_test.rb:724) ---------------------------------

/// `Zine`: `has_many :interests, inverse_of: :zine`.
#[model(table_name = "zines")]
#[has_many(interests: XdInterest, foreign_key = zine_id, inverse_of = zine)]
pub struct XdZine {
    pub id: Id<XdZine>,
    pub title: Option<String>,
}
crate::ser_model!(XdZine);

/// `Interest`: `belongs_to :zine, inverse_of: :interests`.
#[model(table_name = "interests")]
#[belongs_to(zine: XdZine, foreign_key = zine_id)]
pub struct XdInterest {
    pub id: Id<XdInterest>,
    pub topic: Option<String>,
    pub human_id: Option<i32>,
    pub polymorphic_human_id: Option<i32>,
    pub polymorphic_human_type: Option<String>,
    pub zine_id: Option<Id<XdZine>>,
}
crate::ser_model!(XdInterest);

// ---- `counter_cache_updates_in_memory_after_create_with_overlapping_counter_cache_columns` (has_many_associations_test.rb:1407)

/// `UserCommentsCount`: `has_many :comments, as: :commentable, class_name: "CommentOverlappingCounterCache"`.
#[model(table_name = "user_comments_counts")]
#[has_many(comments: XdOverlap, as = commentable)]
pub struct XdUserCount {
    pub id: Id<XdUserCount>,
    #[column(default)]
    pub comments_count: Option<i32>,
}
crate::ser_model!(XdUserCount);

/// `PostCommentsCount`: `has_many :comments, class_name: "CommentOverlappingCounterCache"`.
#[model(table_name = "post_comments_counts")]
#[has_many(comments: XdOverlap, foreign_key = post_comments_count_id)]
pub struct XdPostCount {
    pub id: Id<XdPostCount>,
    #[column(default)]
    pub comments_count: Option<i32>,
}
crate::ser_model!(XdPostCount);

/// `CommentOverlappingCounterCache`: two `belongs_to` over one counter column name, one of them polymorphic.
#[model(table_name = "comment_overlapping_counter_caches")]
#[belongs_to(user_comments_count: XdUserCount, foreign_key = user_comments_count_id, counter_cache = comments_count)]
#[belongs_to(post_comments_count: XdPostCount, foreign_key = post_comments_count_id)]
pub struct XdOverlap {
    pub id: Id<XdOverlap>,
    pub user_comments_count_id: Option<Id<XdUserCount>>,
    pub post_comments_count_id: Option<Id<XdPostCount>>,
    #[polymorphic(XdUserCount = "UserCommentsCount", counter_cache = comments_count)]
    pub commentable: Option<XdCommentableOverlap>,
}
crate::ser_model!(XdOverlap);

// ---- in-memory replacement (has_many_associations_test.rb:2973) -----------------------------------

/// `Car`: `has_many :bulbs`.
#[model(table_name = "cars")]
#[has_many(bulbs: XdBulb, foreign_key = car_id)]
pub struct XdCar {
    pub id: Id<XdCar>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    pub bulbs_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(XdCar);

/// `Bulb` (`bulb.rb`, `default_scope { where(name: "defaulty") }`): `belongs_to :car`.
#[model(table_name = "bulbs")]
#[belongs_to(car: XdCar)]
pub struct XdBulb {
    #[column(name = "ID")]
    pub id: Id<XdBulb>,
    pub car_id: Option<Id<XdCar>>,
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
crate::ser_model!(XdBulb);

/// `Car` with `has_many :bulbs, after_add: proc { raise if raise_after_add }`.
#[model(table_name = "cars")]
#[has_many(bulbs: XdAddedBulb, foreign_key = car_id, after_add = raise_after_add)]
pub struct XdAddingCar {
    pub id: Id<XdAddingCar>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

/// `Bulb`, under [`XdAddingCar`].
#[model(table_name = "bulbs")]
#[belongs_to(car: XdAddingCar)]
pub struct XdAddedBulb {
    #[column(name = "ID")]
    pub id: Id<XdAddedBulb>,
    pub car_id: Option<Id<XdAddingCar>>,
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
crate::ser_model!(XdAddedBulb);

/// `raise_after_add`: whether [`XdAddingCar`]'s `after_add` fails.
pub static RAISE_AFTER_ADD: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn raise_after_add(
    _: loco_orm::write::Owner<'_, XdAddingCar>,
    _: loco_orm::write::Member<'_, XdAddedBulb>,
) -> Result<()> {
    if RAISE_AFTER_ADD.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(Error::Configuration("raise_after_add".into()));
    }
    Ok(())
}

// ---- `find_should_append_to_association_order` (has_many_associations_test.rb:673) -------------------

/// `Firm`: `has_many :clients_sorted_desc, -> { order("id DESC") }, class_name: "Client"`.
#[model(table_name = "companies")]
#[has_many(clients_sorted_desc: XdClient, foreign_key = client_of, scope = |q| q.order(XdClient::id.desc()))]
pub struct XdFirm {
    pub id: Id<XdFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(XdFirm);

/// `Client` (`companies`).
#[model(table_name = "companies")]
pub struct XdClient {
    pub id: Id<XdClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub client_of: Option<Id<XdFirm>>,
    pub name: Option<String>,
}
crate::ser_model!(XdClient);

// ---- `reset_counter_works_with_select_declared_on_association` (counter_cache_test.rb:285) -----------

/// `SpecialTopic < Topic`: `has_many :lightweight_special_replies, -> { select("topics.id, topics.title") },
/// class_name: "SpecialReply", counter_cache: "replies_count"`.
#[model(table_name = "topics")]
#[has_many(
    lightweight_special_replies: XdLightReply,
    foreign_key = parent_id,
    counter_cache = replies_count
)]
pub struct XdSpecialTopic {
    pub id: Id<XdSpecialTopic>,
    pub title: Option<String>,
    #[column(default)]
    pub replies_count: Option<i32>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XdSpecialTopic);

/// The replies read through the `select` of that relation: the key, the title and the parent.
#[model(table_name = "topics")]
#[belongs_to(topic: XdSpecialTopic, foreign_key = parent_id)]
pub struct XdLightReply {
    pub id: Id<XdLightReply>,
    pub title: Option<String>,
    pub parent_id: Option<Id<XdSpecialTopic>>,
}
crate::ser_model!(XdLightReply);

// ---- custom STI type (inheritance_test.rb:644, 664): the discriminator is stored as `omg_<path>` ------

/// The kinds of `Company` in `InheritanceAttributeMappingTest`, as the `OmgStiType` column writes them.
#[db_enum]
pub enum XdOmgKind {
    #[stored("omg_inheritance_attribute_mapping_test/startup")]
    Startup,
    #[stored("omg_inheritance_attribute_mapping_test/empire")]
    Empire,
}

/// `Company` with `attribute :type, :omg_sti`.
#[model(table_name = "companies", sti(column = type_))]
pub struct XdOmgCompany {
    pub id: Id<XdOmgCompany>,
    #[column(name = "type")]
    pub type_: Option<XdOmgKind>,
    pub name: Option<String>,
}
crate::ser_model!(XdOmgCompany);

/// `Startup < Company`.
#[model(table_name = "companies", sti(column = type_, kinds = [XdOmgKind::Startup], within = [XdOmgCompany]))]
pub struct XdStartup {
    pub id: Id<XdStartup>,
    #[column(name = "type")]
    pub type_: XdOmgKind,
    pub name: Option<String>,
}
crate::ser_model!(XdStartup);

/// `Empire < Company`.
#[model(table_name = "companies", sti(column = type_, kinds = [XdOmgKind::Empire], within = [XdOmgCompany]))]
pub struct XdEmpire {
    pub id: Id<XdEmpire>,
    #[column(name = "type")]
    pub type_: XdOmgKind,
    pub name: Option<String>,
}
crate::ser_model!(XdEmpire);

/// `Sponsor` with `attribute :sponsorable_type, :omg_sti` and `belongs_to :sponsorable, polymorphic: true`:
/// the polymorphic name of a `Startup` is its base class's.
#[model(table_name = "sponsors")]
pub struct XdOmgSponsor {
    pub id: Id<XdOmgSponsor>,
    #[polymorphic(XdStartup = "omg_inheritance_attribute_mapping_test/company", no_from)]
    pub sponsorable: Option<XdOmgSponsorable>,
}
crate::ser_model!(XdOmgSponsor);

// ---- `adding_array_and_collection` (has_many_associations_test.rb:2067) ---------------------------

/// `Firm`: `has_many :clients, -> { order "id" }` (the key is `firm_id`).
#[model(table_name = "companies")]
#[has_many(clients: crate::ar::assoc::c1::CClient, foreign_key = firm_id, scope = |q| q.filter(crate::ar::assoc::c1::CClient::type_.in_list(["Client", "SpecialClient", "VerySpecialClient"])).order(crate::ar::assoc::c1::CClient::id))]
pub struct XdFirmClients {
    pub id: Id<XdFirmClients>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(XdFirmClients);
