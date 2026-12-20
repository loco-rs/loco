//! Unit IJ (D195): the models of `inner_join_association_test`, `left_outer_join_association_test`
//! and the `cascaded_eager_loading_test` remainder.
//!
//! Only what those three Rails files read: `Author` with the filtered `has_many`s
//! (`thinking_posts`, `welcome_posts`, ..), `Person` with its `agents`, `Friendship` with the two
//! `has_one .. through` jobs, `CategoryPost` with its `group`, `Firm`/`Account` for the
//! ping-pong preload, `Vertex` with the `sources` habtm, and a hooked family
//! (`HookedAuthor`, `HookedPost`, `HookedComment`) whose `after_initialize` records every row it
//! decodes (`reset_callbacks(Comment, :initialize) { Comment.after_initialize { .. } }`).
#![allow(missing_docs)]

use loco_orm::prelude::*;
use serde_json::{json, Value};
use std::sync::Mutex;

use crate::ar::assoc::t3::as_class;
use crate::ser::Ser;

// ---- authors, posts, comments -----------------------------------------------------------------

/// `Author`: the filtered `has_many :posts` of `author.rb`, `has_many :essays, primary_key: :name,
/// as: :writer` (the `writer_type` test is the relation's filter, as in T4), the `has_one`s of
/// the cascaded rows and the categorizations.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "authors")]
#[belongs_to(author_address: AuthorAddress, foreign_key = author_address_id)]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(thinking_posts: Post, foreign_key = author_id,
    scope = |q| q.filter(Post::title.eq("So I was thinking")))]
#[has_many(welcome_posts: Post, foreign_key = author_id,
    scope = |q| q.filter(Post::title.eq("Welcome to the weblog")))]
#[has_many(welcome_posts_with_one_comment: Post, foreign_key = author_id,
    scope = |q| q.filter(Post::title.eq("Welcome to the weblog")).filter(Post::legacy_comments_count.eq(1)))]
#[has_many(welcome_posts_with_comments: Post, foreign_key = author_id,
    scope = |q| q.filter(Post::title.eq("Welcome to the weblog")).filter(Post::legacy_comments_count.gt(0)))]
#[has_many(essays: Essay, foreign_key = writer_id, primary_key = name,
    scope = |q| q.filter(Essay::writer_type.eq("Author")))]
#[has_many(comments: Comment, through = posts, source = comments)]
// `author.rb` L218-220: scopes that read the owner (`posts_mentioning_author`, and through it).
#[has_many(posts_mentioning_author: Post, foreign_key = author_id,
    scope_with = |q, author| q.filter(Post::body.ilike(format!("%{}%", author.name.to_lowercase()))))]
#[has_many(comments_mentioning_author: Comment, through = posts, source = comments,
    scope_with = |q, author| q.filter(Comment::body.ilike(format!("%{}%", author.name.to_lowercase()))))]
#[has_many(comments_on_posts_mentioning_author: Comment, through = posts_mentioning_author, source = comments)]
#[has_many(first_posts: FirstPost, foreign_key = author_id)]
#[has_one(post_about_thinking: Post, foreign_key = author_id,
    scope = |q| q.filter(Post::title.contains("thinking")))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub author_address_id: Option<Id<AuthorAddress>>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(Author);

/// An `author_addresses` row.
#[model(table_name = "author_addresses")]
pub struct AuthorAddress {
    pub id: Id<AuthorAddress>,
}
crate::ser_model!(AuthorAddress);

/// `Post` over `posts` (no STI: the rows here never read the `type` column).
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
// `has_many :comments_with_extending, extend: ..`: the same statement as `comments` (the
// extension module is not part of it).
#[has_many(comments_with_extending: Comment, foreign_key = post_id)]
#[has_many(nonexistent_comments: Comment, foreign_key = post_id,
    scope = |q| q.filter(Comment::id.lt(Id::<Comment>::new(0))))]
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

/// `FirstPost` (`post.rb`): `default_scope { where(id: 1) }`.
#[model(table_name = "posts", default_scope = only_first)]
pub struct FirstPost {
    pub id: Id<FirstPost>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(FirstPost);

fn only_first(q: Query<FirstPost>) -> Query<FirstPost> {
    q.filter(FirstPost::id.eq(Id::<FirstPost>::new(1)))
}

loco_orm::alias!(
    /// Rails' `welcome_posts_authors`: the second read of `posts` in
    /// `Author.joins(:thinking_posts, :welcome_posts)`.
    pub WelcomePostsAuthors = Post as "welcome_posts_authors"
);

/// `Comment`: `belongs_to :post`.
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
    pub updated_at: Option<chrono::NaiveDateTime>,
    pub deleted_at: Option<chrono::NaiveDateTime>,
    pub comments: Option<i32>,
    pub company: Option<i32>,
}
crate::ser_model!(Comment);

/// An `essays` row.
#[model(table_name = "essays")]
pub struct Essay {
    pub id: Id<Essay>,
    pub name: Option<String>,
    pub writer_id: Option<String>,
    pub writer_type: Option<String>,
}
crate::ser_model!(Essay);

// ---- tagged posts: `has_many :tags, through: :taggings` and the filtered `misc_tags` ----------------

/// `Post` with `has_many :taggings, as: :taggable`, `has_many :tags, through: :taggings` and
/// `has_many :misc_tags, -> { where tags: { name: "Misc" } }, through: :taggings, source: :tag`.
#[model(table_name = "posts")]
#[has_many(taggings: Tagging, as = taggable)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(misc_tags: Tag, through = taggings, source = tag, scope = |q| q.filter(Tag::name.eq("Misc")))]
pub struct TaggedPost {
    pub id: Id<TaggedPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(TaggedPost);

/// A `tags` row.
#[model(table_name = "tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: Option<String>,
}
crate::ser_model!(Tag);

/// `Tagging`: `belongs_to :tag`, `belongs_to :taggable, polymorphic: true`.
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Option<Id<Tag>>,
    #[polymorphic(TaggedPost = "Post")]
    pub taggable: TaggingTaggable,
}
crate::ser_model!(Tagging);

// ---- categories_posts and the reserved word `group` ----------------------------------------------

/// A `categories` row, read through the alias `group`.
#[model(table_name = "categories")]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
}
crate::ser_model!(Category);

loco_orm::alias!(
    /// `belongs_to :group, class_name: "Category"` joins `categories` as `group`, a reserved word.
    pub Group = Category as "group"
);

/// `Post::CategoryPost`: `belongs_to :group, foreign_key: :category_id, class_name: "Category"`.
#[model(table_name = "categories_posts")]
#[belongs_to(group: Category, foreign_key = category_id)]
pub struct CategoryPost {
    pub id: Id<CategoryPost>,
    pub category_id: Id<Category>,
    pub post_id: Id<Post>,
}
impl Ser for CategoryPost {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["__record"] = json!("Post::CategoryPost");
        v
    }
}

// ---- people: agents, friendships, favorite references -------------------------------------------

/// `Person`: `belongs_to :primary_contact`, `has_many :agents`, the favorite reference and its job.
#[model(table_name = "people")]
#[belongs_to(primary_contact: Person, foreign_key = primary_contact_id)]
#[has_many(agents: Person, foreign_key = primary_contact_id)]
#[has_one(favorite_reference: Reference, foreign_key = person_id, scope = |q| q.filter(Reference::favorite.eq(true)))]
#[has_one(favorite_reference_job: Job, through = favorite_reference, source = job)]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
    pub primary_contact_id: Option<Id<Person>>,
    #[column(max_len = 1)]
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

loco_orm::alias!(pub AgentsPeople = Person as "agents_people");
loco_orm::alias!(pub AgentsPeople2 = Person as "agents_people_2");
loco_orm::alias!(pub AgentsPeople3 = Person as "agents_people_3");
loco_orm::alias!(pub PrimaryContactsPeople = Person as "primary_contacts_people");
loco_orm::alias!(pub AgentsPeople4 = Person as "agents_people_4");

/// `Reference`: `belongs_to :person`, `belongs_to :job`.
#[model(table_name = "references")]
#[belongs_to(person: Person, foreign_key = person_id)]
#[belongs_to(job: Job, foreign_key = job_id)]
pub struct Reference {
    pub id: Id<Reference>,
    pub person_id: Option<Id<Person>>,
    pub job_id: Option<Id<Job>>,
    pub favorite: Option<bool>,
}
crate::ser_model!(Reference);

/// A `jobs` row.
#[model(table_name = "jobs")]
pub struct Job {
    pub id: Id<Job>,
}
crate::ser_model!(Job);

/// `Friendship`: `belongs_to :friend`, `:follower`, and a `has_one .. through` job for each.
#[model(table_name = "friendships")]
#[belongs_to(friend: Person, foreign_key = friend_id)]
#[belongs_to(follower: Person, foreign_key = follower_id)]
#[has_one(friend_favorite_reference_job: Job, through = friend, source = favorite_reference_job)]
#[has_one(follower_favorite_reference_job: Job, through = follower, source = favorite_reference_job)]
pub struct Friendship {
    pub id: Id<Friendship>,
    pub friend_id: Option<Id<Person>>,
    pub follower_id: Option<Id<Person>>,
}
crate::ser_model!(Friendship);

// ---- companies and accounts: the ping-pong preload ------------------------------------------------

/// `Firm < Company`: `has_one :account`.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichFirm::Firm]))]
#[has_one(account: Account, foreign_key = firm_id)]
pub struct Firm {
    pub id: Id<Firm>,
    #[column(name = "type")]
    pub type_: WhichFirm,
    pub name: Option<String>,
}
crate::ser_model!(Firm);

/// The class names `Firm` reads from `companies.type`.
#[db_enum]
pub enum WhichFirm {
    #[stored("Firm")]
    Firm,
}

/// `Account`: `belongs_to :firm`.
#[model(table_name = "accounts")]
#[belongs_to(firm: Firm, foreign_key = firm_id)]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<Id<Firm>>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}

/// The table's long-named column (64 letters on SQLite, cut to 63 by PostgreSQL) is never read
/// here; Rails' record shows it, always NULL.
impl Ser for Account {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        let width = match crate::oracle::Dialect::current() {
            crate::oracle::Dialect::Sqlite => 64,
            crate::oracle::Dialect::Postgres => 63,
        };
        v["attributes"]
            .as_object_mut()
            .map(|attrs| attrs.insert("a".repeat(width), Value::Null));
        v
    }
}

// ---- the directed graph ---------------------------------------------------------------------------

/// `Vertex`: `has_and_belongs_to_many :sources, class_name: "Vertex", join_table: "edges",
/// foreign_key: "sink_id", association_foreign_key: "source_id"`.
#[model(table_name = "vertices")]
#[has_and_belongs_to_many(sources: Vertex, join_table = "edges", foreign_key = "sink_id", association_foreign_key = "source_id")]
pub struct Vertex {
    pub id: Id<Vertex>,
    pub label: Option<String>,
}
crate::ser_model!(Vertex);

// ---- the hooked family: after_initialize records what a preload decodes -------------------------

static COMMENTS: Mutex<Vec<Value>> = Mutex::new(Vec::new());
static AUTHORS: Mutex<Vec<Value>> = Mutex::new(Vec::new());

/// Start recording (`reset_callbacks(.., :initialize) { .. }`): forget what was recorded.
pub fn reset_recorded() {
    AUTHORS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    COMMENTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

/// The authors `Author.after_initialize` saw, in order, as records.
pub fn recorded_authors() -> Vec<Value> {
    AUTHORS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// The comments `Comment.after_initialize` saw, in order, as records.
pub fn recorded_comments() -> Vec<Value> {
    COMMENTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// `Author` with `has_one :recent_post, -> { order(id: :desc) }`.
#[model(table_name = "authors", callbacks)]
#[has_one(recent_post: HookedPost, foreign_key = author_id, scope = |q| q.order(HookedPost::id.desc()))]
#[has_one(recent_response: HookedComment, through = recent_post, source = comments)]
pub struct HookedAuthor {
    pub id: Id<HookedAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}

impl Ser for HookedAuthor {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["__record"] = json!("Author");
        v
    }
}

/// `Post` of the hooked family.
#[model(table_name = "posts")]
#[has_many(comments: HookedComment, foreign_key = post_id)]
pub struct HookedPost {
    pub id: Id<HookedPost>,
    pub author_id: Option<Id<HookedAuthor>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(HookedPost);

/// `Comment` with `after_initialize` and `belongs_to :author, polymorphic: true`.
#[model(table_name = "comments", callbacks)]
pub struct HookedComment {
    pub id: Id<HookedComment>,
    pub post_id: Id<HookedPost>,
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
    #[polymorphic(HookedAuthor = "Author")]
    pub author: HookedCommentAuthor,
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

/// `enum :label, [:default, :child]`: Rails reads the name.
impl Ser for HookedComment {
    fn ser(&self) -> Value {
        let mut v = as_class(self);
        v["__record"] = json!("Comment");
        v["attributes"]["label"] = match v["attributes"]["label"].as_i64() {
            Some(0) => json!("default"),
            Some(1) => json!("child"),
            // `ser::record` already prints an integer enum by name.
            _ => v["attributes"]["label"].clone(),
        };
        v
    }
}

impl Callbacks for HookedAuthor {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_initialize(|a| {
            AUTHORS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(a.ser());
        });
    }
}

impl Callbacks for HookedComment {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_initialize(|c| {
            COMMENTS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(c.ser());
        });
    }
}

loco_orm::alias!(
    /// Rails' `unread_listing`: the second read of `books` in
    /// `Author.joins(:reading_listing).where.missing(:unread_listing)`.
    pub UnreadListing = crate::ar::assoc::r3::RBook as "unread_listing"
);
