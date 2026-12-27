//! Unit BM (D255) models, batch d.
#![allow(unused_imports)]
use loco_orm::prelude::*;

// ---- cache_key_test: the two scratch tables, `create_table :cache_mes { |t| t.timestamps }` ------

/// `CacheMe`: `self.cache_versioning = false`; the Rails class lives in
/// `ActiveRecord::CacheKeyTest`, so its `model_name.cache_key` is namespaced.
#[model(
    table_name = "cache_mes",
    cache_key = "active_record/cache_key_test/cache_mes"
)]
pub struct CacheMe {
    pub id: Id<CacheMe>,
    #[timestamp(created)]
    pub created_at: Timestamp,
    #[timestamp(updated)]
    pub updated_at: Timestamp,
}
crate::ser_model!(CacheMe);

/// `CacheMeWithVersion`: `self.cache_versioning = true`.
#[model(
    table_name = "cache_me_with_versions",
    cache_versioning,
    cache_key = "active_record/cache_key_test/cache_me_with_versions"
)]
pub struct CacheMeWithVersion {
    pub id: Id<CacheMeWithVersion>,
    #[timestamp(created)]
    pub created_at: Timestamp,
    #[timestamp(updated)]
    pub updated_at: Timestamp,
}
crate::ser_model!(CacheMeWithVersion);

// ---- collection_cache_key_test, integration_test ---------------------------------------------

/// `Developer` (`developer.rb`): `updated_at` and `updated_on` are aliases of the `legacy_*`
/// columns (`TimestampAliases`); `has_and_belongs_to_many :projects`.
#[model(table_name = "developers", ignored_columns)]
#[has_and_belongs_to_many(projects: Project, join_table = "developers_projects")]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(Developer);

/// `Developer` with `self.cache_versioning = true` (`with_cache_versioning`).
#[model(
    table_name = "developers",
    ignored_columns,
    cache_versioning,
    cache_key = "developers"
)]
pub struct VersionedDeveloper {
    pub id: Id<VersionedDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(VersionedDeveloper);

/// `Developer` with `self.collection_cache_versioning = true` (`with_collection_cache_versioning`).
#[model(
    table_name = "developers",
    ignored_columns,
    collection_cache_versioning,
    cache_key = "developers"
)]
pub struct CollectionVersionedDeveloper {
    pub id: Id<CollectionVersionedDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(CollectionVersionedDeveloper);

/// `CachedDeveloper` (`self.cache_timestamp_format = :number`).
#[model(table_name = "developers", ignored_columns, cache_timestamp_format = number)]
pub struct CachedDeveloper {
    pub id: Id<CachedDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(CachedDeveloper);

/// `Project` (`project.rb`): `has_and_belongs_to_many :developers`.
#[model(table_name = "projects")]
#[has_and_belongs_to_many(developers: Developer, join_table = "developers_projects")]
pub struct Project {
    pub id: Id<Project>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
}
crate::ser_model!(Project);

/// `Post` (`post.rb`): the type column only.
#[model(table_name = "posts")]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(Post);

/// `Comment` (`comment.rb`): `belongs_to :post`; `updated_at` is the cache timestamp.
#[model(table_name = "comments")]
#[belongs_to(post: Post, foreign_key = post_id)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Comment);

/// `Topic` (`topic.rb`): `written_on` is the custom cache timestamp.
#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub author_email_address: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Topic);

/// `Owner` (`owner.rb`), keyed on `owner_id`.
#[model(table_name = "owners")]
pub struct Owner {
    #[primary_key]
    pub owner_id: Id<Owner>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Owner);

/// `Pet` (`pet.rb`): `belongs_to :owner, touch: true`.
#[model(table_name = "pets")]
#[belongs_to(owner: Owner, foreign_key = owner_id, touch)]
pub struct Pet {
    #[primary_key]
    pub pet_id: Id<Pet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<Owner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Pet);

/// `Firm` (`company.rb`, `to_param :name`) over `companies`.
#[model(table_name = "companies", to_param = name)]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: Option<String>,
}
crate::ser_model!(Firm);

/// `Client` (`company.rb`): no `to_param` attribute.
#[model(table_name = "companies")]
pub struct Client {
    pub id: Id<Client>,
    pub name: Option<String>,
}
crate::ser_model!(Client);

/// `Cpk::Order` (`self.primary_key = [:shop_id, :id]`).
#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
pub struct CpkOrder {
    pub shop_id: i32,
    pub id: i64,
}

/// `Cpk::Order` with `param_delimiter` stubbed to `","`.
#[model(table_name = "cpk_orders", primary_key = (shop_id, id), param_delimiter = ",")]
pub struct CpkOrderComma {
    pub shop_id: i32,
    pub id: i64,
}

/// `Cpk::Book` with `param_delimiter` stubbed to `";"`.
#[model(table_name = "cpk_books", primary_key = (author_id, id), param_delimiter = ";")]
pub struct CpkBookSemi {
    pub author_id: i32,
    pub id: i32,
}

// ---- secure_password_test -----------------------------------------------------------------------

/// `User` (`user.rb`): `has_secure_password`, `has_secure_password :recovery_password`,
/// `has_secure_token`, `has_secure_token :auth_token, length: 36`. The cost is Rails'
/// `ActiveModel::SecurePassword.min_cost`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "users")]
pub struct User {
    pub id: Id<User>,
    #[column(secure_token)]
    pub token: String,
    #[column(secure_token(length = 36))]
    pub auth_token: String,
    #[column(secure_password(cost = 4))]
    pub password_digest: Option<String>,
    #[column(secure_password(cost = 4))]
    pub recovery_password_digest: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(User);
