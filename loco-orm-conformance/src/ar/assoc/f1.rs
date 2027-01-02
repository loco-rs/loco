//! Unit F1: the Rails fixture models of the association tests (`models/{author,post,comment,category,categorization,tag,
//! tagging,person,reader,vertex,edge,company,ship,treasure,topic,reply}.rb`).
//!
//! Every model here is its own struct over a fixture table, with the associations of the Rails
//! model restricted to what a port reads. Rulings (D100):
//! - A relation's scope lambda (`-> { order(..) }`, `where(..)`, `includes`) is not declared
//!   (known gap `association-scope`); a port that needs it writes the `filter` / `order`.
//! - STI subclasses are the base table (R05). `Firm`, `DependentFirm`,
//!   `RestrictedWithExceptionFirm` and `ExclusivelyDependentFirm` are four structs over
//!   `companies`, one per class whose `dependent:` options a port exercises.
//! - `has_and_belongs_to_many` is not declared (known gap `relation-habtm`).
//! - `Tagging#taggable` closes over `Post`: the fixtures also hold `FakeModel` / `Item` / NULL
//!   rows, so `PostTagging` is read only through a relation that filters `taggable_type`.
#![allow(missing_docs)]

use loco_orm::prelude::*;

// ---- `Post#people_with_callbacks` log (post.rb `log(:added, :before, reader.first_name)`) ----

static PWC_LOG: std::sync::Mutex<Vec<(&'static str, &'static str, String)>> =
    std::sync::Mutex::new(Vec::new());

/// `Post.reset_log`.
pub fn reset_pwc_log() {
    PWC_LOG
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

/// `Post.log`.
pub fn pwc_log() -> Vec<(&'static str, &'static str, String)> {
    PWC_LOG
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

fn pwc(what: &'static str, when: &'static str, person: loco_orm::Member<'_, Person>) {
    let name = match person {
        loco_orm::Member::New(values) => values.get(Person::first_name),
        loco_orm::Member::Stored(row) => Some(row.first_name.clone()),
    };
    PWC_LOG
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((what, when, name.unwrap_or_default()));
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn pwc_before_add(_: loco_orm::Owner<'_, Post>, p: loco_orm::Member<'_, Person>) -> Result<()> {
    pwc("added", "before", p);
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn pwc_after_add(_: loco_orm::Owner<'_, Post>, p: loco_orm::Member<'_, Person>) -> Result<()> {
    pwc("added", "after", p);
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn pwc_before_remove(_: loco_orm::Owner<'_, Post>, p: loco_orm::Member<'_, Person>) -> Result<()> {
    pwc("removed", "before", p);
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn pwc_after_remove(_: loco_orm::Owner<'_, Post>, p: loco_orm::Member<'_, Person>) -> Result<()> {
    pwc("removed", "after", p);
    Ok(())
}

// ---- authors, posts, comments, categories --------------------------------------------

/// `Author` (`author.rb`): `posts`, `comments through posts`, `categorizations`,
/// `categories through categorizations`, `author_favorites`.
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(posts_with_comments: Post, foreign_key = author_id, scope = |q| q.includes(Post::comments))]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(categorizations: Categorization, foreign_key = author_id)]
#[has_many(categories: Category, through = categorizations, source = category)]
#[has_many(author_favorites: AuthorFavorite, foreign_key = author_id)]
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

/// `AuthorFavorite` (`author_favorite.rb`).
#[model(table_name = "author_favorites")]
#[belongs_to(author: Author)]
pub struct AuthorFavorite {
    pub id: Id<AuthorFavorite>,
    pub author_id: Option<Id<Author>>,
    pub favorite_author_id: Option<i32>,
}
crate::ser_model!(AuthorFavorite);

/// `Post` (`post.rb`): `belongs_to :author`, `has_many :comments`, `:categorizations`,
/// `:readers`, `:people through readers`, `:taggings, as: :taggable`, `:tags through taggings`.
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_many(categorizations: Categorization, foreign_key = post_id)]
#[has_many(readers: Reader, foreign_key = post_id)]
#[has_many(readers_with_person: Reader, foreign_key = post_id, scope = |q| q.includes(Reader::person))]
#[has_many(people: Person, through = readers, source = person)]
#[has_many(people_with_callbacks: Person, through = readers, source = person,
    before_add = pwc_before_add, after_add = pwc_after_add,
    before_remove = pwc_before_remove, after_remove = pwc_after_remove)]
#[has_many(single_people: Person, through = readers, source = person)]
#[has_many(taggings: PostTagging, as = taggable)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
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
crate::ser_model!(Post);

/// `Comment` (`comment.rb`): `belongs_to :post`.
#[model(table_name = "comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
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
crate::ser_model!(Comment);

/// `Category` (`category.rb`): `has_many :categorizations`, `:authors through categorizations`.
/// `categorizations_count` is the counter cache of `Categorization#category`.
#[model(table_name = "categories")]
#[has_many(categorizations: Categorization, foreign_key = category_id)]
#[has_many(authors: Author, through = categorizations, source = author)]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(Category);

/// `Categorization` (`categorization.rb`): `belongs_to :post`, `:category, counter_cache: true`,
/// `:author`.
#[model(table_name = "categorizations")]
#[belongs_to(category: Category, counter_cache = categorizations_count)]
#[belongs_to(author: Author)]
#[belongs_to(post: Post)]
pub struct Categorization {
    pub id: Id<Categorization>,
    pub category_id: Option<Id<Category>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<Id<Post>>,
    pub author_id: Option<Id<Author>>,
    pub special: Option<bool>,
}
crate::ser_model!(Categorization);

// ---- tags, taggings ----------------------------------------------------------------------

/// `Tag` (`tag.rb`): `has_many :taggings`, `has_one :tagging`. The taggings are plain rows:
/// `taggable_type` holds `FakeModel` and `Item` as well as `Post`.
#[model(table_name = "tags")]
#[has_many(taggings: Tagging, foreign_key = tag_id)]
#[has_one(tagging: Tagging, foreign_key = tag_id)]
#[has_many(post_taggings: PostTagging, foreign_key = tag_id)]
#[has_many(tagged_posts: Post, through = post_taggings, source = taggable, source_type = Post)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(Tag);

/// `Tagging` (`tagging.rb`) with `taggable` left as the two columns.
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Option<Id<Tag>>,
    pub super_tag_id: Option<i32>,
    pub taggable_type: Option<String>,
    pub taggable_id: Option<i32>,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(Tagging);

/// `Tagging` seen from a `Post`: `belongs_to :taggable, polymorphic: true` closed over `Post`.
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
pub struct PostTagging {
    pub id: Id<PostTagging>,
    pub tag_id: Option<Id<Tag>>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(Post)]
    pub taggable: PostTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(PostTagging);

// ---- people, readers --------------------------------------------------------------------

/// `Person` (`person.rb`): `readers`, `posts through readers`.
#[model(table_name = "people")]
#[has_many(readers: Reader, foreign_key = person_id)]
#[has_many(posts: Post, through = readers, source = post)]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
    pub primary_contact_id: Option<i64>,
    pub gender: Option<String>,
    pub number1_fan_id: Option<i64>,
    #[column(default)]
    pub lock_version: i32,
    pub comments: Option<String>,
    #[column(default)]
    pub followers_count: Option<i32>,
    #[column(default)]
    pub friends_too_count: Option<i32>,
    pub best_friend_id: Option<i64>,
    pub best_friend_of_id: Option<i64>,
    #[column(default)]
    pub insures: i32,
    pub born_at: Option<NaiveDateTime>,
    #[column(default)]
    pub cars_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Person);

/// `Reader` (`reader.rb`): `belongs_to :post`, `belongs_to :person`.
#[model(table_name = "readers")]
#[belongs_to(post: Post)]
#[belongs_to(person: Person)]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Id<Post>,
    pub person_id: Id<Person>,
    #[column(default)]
    pub skimmer: Option<bool>,
    pub first_post_id: Option<i32>,
}
crate::ser_model!(Reader);

// ---- the directed graph ---------------------------------------------------------------------

/// `Vertex` (`vertex.rb`): `has_many :sink_edges`, `:sinks through sink_edges`. The
/// `sources` habtm is not declared (known gap `relation-habtm`).
#[model(table_name = "vertices")]
#[has_many(sink_edges: Edge, foreign_key = source_id)]
#[has_many(sinks: Vertex, through = sink_edges, source = sink)]
#[has_many(sink_sink_edges: Edge, through = sinks, source = sink_edges)]
pub struct Vertex {
    pub id: Id<Vertex>,
    pub label: Option<String>,
}
crate::ser_model!(Vertex);

/// `Edge` (`edge.rb`): a join row with no key of its own.
#[model(table_name = "edges", primary_key = none)]
#[belongs_to(source: Vertex, foreign_key = source_id)]
#[belongs_to(sink: Vertex, foreign_key = sink_id)]
pub struct Edge {
    pub source_id: Id<Vertex>,
    pub sink_id: Id<Vertex>,
}
crate::ser_model!(Edge);
