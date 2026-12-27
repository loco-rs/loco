//! Unit H4 (D176): the `has_many` remainder models (`has_many_associations_test.rb`): the
//! `Author` / `Post` / `Person` family with the associations the rows read (`thinking_posts`,
//! `readers_with_person`, `references`) and `Reference`. Each is a whole row so a record can be
//! compared with Rails' (`AsRails`).
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `HAuthor` (`author.rb`): `posts`, `comments through posts`, `categorizations`,
/// `categories through categorizations`, `author_favorites`.
#[model(table_name = "authors")]
#[has_many(posts: HPost, foreign_key = author_id)]
#[has_many(thinking_posts: HPost, foreign_key = author_id, dependent = delete_all, scope = |q| q.filter(HPost::title.eq("So I was thinking")))]
#[has_many(comments: HComment, through = posts, source = comments)]
pub struct HAuthor {
    pub id: Id<HAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(HAuthor);

/// `HPost` (`post.rb`): `belongs_to :author`, `has_many :comments`, `:categorizations`,
/// `:readers`, `:people through readers`, `:taggings, as: :taggable`, `:tags through taggings`.
#[model(table_name = "posts")]
#[belongs_to(author: HAuthor)]
#[has_many(comments: HComment, foreign_key = post_id)]
#[has_many(readers: HReader, foreign_key = post_id)]
#[has_many(people: HPerson, through = readers, source = person)]
pub struct HPost {
    pub id: Id<HPost>,
    pub author_id: Option<Id<HAuthor>>,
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
crate::ser_model!(HPost);

/// `HComment` (`comment.rb`): `belongs_to :post`.
#[model(table_name = "comments")]
#[belongs_to(post: HPost)]
pub struct HComment {
    pub id: Id<HComment>,
    pub post_id: Id<HPost>,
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
crate::ser_model!(HComment);

/// `HPerson` (`person.rb`): `readers`, `posts through readers`.
#[model(table_name = "people")]
#[has_many(readers: HReader, foreign_key = person_id)]
#[has_many(posts: HPost, through = readers, source = post)]
#[has_many(references: HReference, foreign_key = person_id)]
#[has_many(essays: crate::schema::e::Essay, foreign_key = writer_id, primary_key = first_name)]
pub struct HPerson {
    pub id: Id<HPerson>,
    pub first_name: String,
    pub primary_contact_id: Option<i64>,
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
crate::ser_model!(HPerson);

/// `HReader` (`reader.rb`): `belongs_to :post`, `belongs_to :person`.
#[model(table_name = "readers")]
#[belongs_to(post: HPost)]
#[belongs_to(person: HPerson)]
pub struct HReader {
    pub id: Id<HReader>,
    pub post_id: Id<HPost>,
    pub person_id: Id<HPerson>,
    #[column(default)]
    pub skimmer: Option<bool>,
    pub first_post_id: Option<i32>,
}
crate::ser_model!(HReader);

/// `Reference` (`reference.rb`): `belongs_to :person`.
#[model(table_name = "references")]
#[belongs_to(person: HPerson)]
#[has_many(ideal_jobs: HJob, foreign_key = ideal_reference_id)]
pub struct HReference {
    pub id: Id<HReference>,
    pub person_id: Option<Id<HPerson>>,
    pub job_id: Option<i64>,
    pub favorite: Option<bool>,
    #[column(default)]
    pub lock_version: Option<i32>,
}
crate::ser_model!(HReference);

// ---- depends_and_nullify (`companies(:rails_core)`) ------------------------------------------

/// `DependentFirm`: `has_one :account, dependent: :nullify`, `has_many :companies, foreign_key:
/// "client_of", dependent: :nullify`.
#[model(table_name = "companies")]
#[has_one(account: HCoreAccount, foreign_key = firm_id, dependent = nullify)]
#[has_many(companies: HCoreCompany, foreign_key = client_of, dependent = nullify)]
pub struct HCore {
    pub id: Id<HCore>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(HCore);

/// A whole `Account` row (compare it through `AsRails`).
#[model(table_name = "accounts")]
pub struct HCoreAccount {
    pub id: Id<HCoreAccount>,
    pub firm_id: Option<Id<HCore>>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(HCoreAccount);

/// A whole `companies` row, the child of `HCore#companies` (compare it through `AsRails`).
#[model(table_name = "companies")]
pub struct HCoreCompany {
    pub id: Id<HCoreCompany>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<HCore>>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i64>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(HCoreCompany);

/// `Job` (`job.rb`): the `ideal_jobs` of a `Reference` read `jobs.ideal_reference_id`.
#[model(table_name = "jobs")]
pub struct HJob {
    pub id: Id<HJob>,
    pub ideal_reference_id: Option<Id<HReference>>,
}
crate::ser_model!(HJob);

// ---- Firm: dependent clients and account (`dependence`, `dependence_on_account`) -------------

/// `Firm`: `has_many :clients, dependent: :destroy`, `has_one :account, dependent: :destroy`,
/// `has_many :comments, foreign_key: "company"`.
#[model(table_name = "companies")]
#[has_many(clients: HFirmClient, foreign_key = firm_id, dependent = delete, scope = |q| q.filter(HFirmClient::type_.eq("Client")).order(HFirmClient::id))]
#[has_one(account: HFirmAccount, foreign_key = firm_id, dependent = delete)]
#[has_many(accounts: HFirmAccount, foreign_key = firm_id)]
#[has_many(comments: HFirmComment, foreign_key = company)]
pub struct HFirm {
    pub id: Id<HFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(HFirm);

/// A client of `HFirm#clients` (`firm_id`).
#[model(table_name = "companies")]
pub struct HFirmClient {
    pub id: Id<HFirmClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<HFirm>>,
    pub name: Option<String>,
}
crate::ser_model!(HFirmClient);

/// `Account` of `HFirm#account`.
#[model(table_name = "accounts")]
pub struct HFirmAccount {
    pub id: Id<HFirmAccount>,
    pub firm_id: Option<Id<HFirm>>,
    pub credit_limit: Option<i32>,
}
crate::ser_model!(HFirmAccount);

/// `Comment` read through `Firm#comments` (`comments.company`).
#[model(table_name = "comments")]
pub struct HFirmComment {
    pub id: Id<HFirmComment>,
    pub company: Option<Id<HFirm>>,
}
crate::ser_model!(HFirmComment);

// ---- AuthorWithErrorDestroyingAssociation ------------------------------------------------------

/// `AuthorWithErrorDestroyingAssociation`: `has_many :posts, class_name: "PostWithErrorDestroying",
/// dependent: :destroy`.
#[model(table_name = "authors")]
#[has_many(posts: PostWithErrorDestroying, foreign_key = author_id, dependent = delete)]
pub struct AuthorWithErrorDestroyingAssociation {
    pub id: Id<AuthorWithErrorDestroyingAssociation>,
    pub name: String,
}
crate::ser_model!(AuthorWithErrorDestroyingAssociation);

/// `PostWithErrorDestroying`: a destroy that adds an error and aborts.
#[model(table_name = "posts", callbacks)]
pub struct PostWithErrorDestroying {
    pub id: Id<PostWithErrorDestroying>,
    pub author_id: Option<Id<AuthorWithErrorDestroyingAssociation>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithErrorDestroying);

impl Callbacks for PostWithErrorDestroying {
    fn before_destroy(&self) -> Result<()> {
        Err(Error::aborted::<Self>(Op::Delete))
    }
}

// ---- Firm#clients_using_primary_key (`primary_key: "name", foreign_key: "firm_name"`) --------------

/// `Firm`: `has_many :clients_using_primary_key` and the `delete_all` flavour, over the firm's
/// `name` and the client's `firm_name`.
#[model(table_name = "companies")]
#[has_many(clients_using_primary_key: HPkClient, foreign_key = firm_name, primary_key = name)]
#[has_many(clients_using_primary_key_with_delete_all: HPkClient, foreign_key = firm_name, primary_key = name, dependent = delete_all)]
#[has_many(clients: HPkClient, foreign_key = firm_id, scope = |q| q.filter(HPkClient::type_.eq("Client")))]
pub struct HPkFirm {
    pub id: Id<HPkFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(HPkFirm);

/// A `Client` row of `HPkFirm`.
#[model(table_name = "companies")]
pub struct HPkClient {
    pub id: Id<HPkClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<HPkFirm>>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(HPkClient);

// ---- Car / Bulb: a default scope on the associated model (`Bulb`'s `where(name: "defaulty")`) ---

/// `Bulb.default_scope { where(name: "defaulty") }`: its equality is also the default of a new row.
fn defaulty(query: Query<HBulb>) -> Query<HBulb> {
    query.filter(HBulb::name.eq("defaulty"))
}

/// `Car`: `bulbs` and `awesome_bulbs` of `car.rb`.
#[model(table_name = "cars")]
#[has_many(bulbs: HBulb, foreign_key = car_id)]
#[has_many(loading_bulbs: HLoadingBulb, foreign_key = car_id)]
#[has_many(awesome_bulbs: HBulb, foreign_key = car_id, scope = |q| q.filter(HBulb::frickinawesome.eq(true)))]
pub struct HCar {
    pub id: Id<HCar>,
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
crate::ser_model!(HCar);

/// `Bulb`: `belongs_to :car`, with the default scope above.
#[model(table_name = "bulbs", default_scope = defaulty)]
#[belongs_to(car: HCar)]
pub struct HBulb {
    #[column(name = "ID")]
    pub id: Id<HBulb>,
    pub car_id: Option<Id<HCar>>,
    #[column(default)]
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: bool,
    pub color: Option<String>,
}
crate::ser_model!(HBulb);

/// `HBulb` with `Bulb.after_validation { |record| record.car.bulbs.load }`, which the test adds.
#[model(table_name = "bulbs", default_scope = defaulty_loading, callbacks)]
#[belongs_to(car: HCar)]
pub struct HLoadingBulb {
    #[column(name = "ID")]
    pub id: Id<HLoadingBulb>,
    pub car_id: Option<Id<HCar>>,
    #[column(default)]
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: bool,
    pub color: Option<String>,
}
crate::ser_model!(HLoadingBulb);

fn defaulty_loading(query: Query<HLoadingBulb>) -> Query<HLoadingBulb> {
    query.filter(HLoadingBulb::name.eq("defaulty"))
}

impl Callbacks for HLoadingBulb {
    async fn after_validation_in<E: Primary>(draft: &mut Draft<'_, Self>, db: &E) -> Result<()> {
        if let Some(car) = draft.get(Self::car_id) {
            let car = HCar::find(car).on(db).await?;
            car.related(HCar::loading_bulbs).all().on(db).await?;
        }
        Ok(())
    }
}

// ---- FirstPost: a default scope on the join model (`where(id: 1)`) -----------------------------

fn first_post_only(query: Query<HFirstPost>) -> Query<HFirstPost> {
    query.filter(HFirstPost::id.eq(Id::new(1)))
}

/// `FirstPost`: `self.table_name = "posts"`, `default_scope { where(id: 1) }`,
/// `has_many :comments, foreign_key: :post_id`.
#[model(table_name = "posts", default_scope = first_post_only)]
#[has_many(comments: HFirstPostComment, foreign_key = post_id)]
pub struct HFirstPost {
    pub id: Id<HFirstPost>,
    pub author_id: Option<Id<HFirstAuthor>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(HFirstPost);

/// `Author`: `has_many :first_posts`, `has_many :comments_on_first_posts, through: :first_posts`.
#[model(table_name = "authors")]
#[has_many(first_posts: HFirstPost, foreign_key = author_id)]
#[has_many(comments_on_first_posts: HFirstPostComment, through = first_posts, source = comments)]
pub struct HFirstAuthor {
    pub id: Id<HFirstAuthor>,
    pub name: String,
}
crate::ser_model!(HFirstAuthor);

/// A `comments` row read through `FirstPost#comments`.
#[model(table_name = "comments")]
pub struct HFirstPostComment {
    pub id: Id<HFirstPostComment>,
    pub post_id: Id<HFirstPost>,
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
impl crate::ser::Ser for HFirstPostComment {
    /// `enum :label, [:default, :child]`: Rails records the name, the column holds the index.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the value is a small non-negative test count or fixture number; the cast cannot truncate on any target the suite runs on"
    )]
    #[allow(
        clippy::cast_sign_loss,
        reason = "the value is a small non-negative test count or fixture number"
    )]
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        if let Some(label) = v["attributes"]["label"].as_i64() {
            v["attributes"]["label"] = serde_json::json!(["default", "child"][label as usize]);
        }
        v
    }
}

// ---- Person#first_posts: scopes on the through relation and on the source -----------------------

/// `Person`: `has_many :readers`, `has_many :first_posts, -> { where(id: [1, 2]) }, through: :readers`.
#[model(table_name = "people")]
#[has_many(readers: HScopedReader, foreign_key = person_id)]
#[has_many(first_posts: HScopedPost, through = readers, source = first_post, scope = |q| q.filter(HScopedPost::id.in_list([Id::new(1), Id::new(2)])))]
pub struct HScopedPerson {
    pub id: Id<HScopedPerson>,
    pub first_name: String,
}
crate::ser_model!(HScopedPerson);

/// `Reader`: `belongs_to :first_post, -> { where(id: [2, 3]) }`.
#[model(table_name = "readers")]
#[belongs_to(first_post: HScopedPost, scope = |q| q.filter(HScopedPost::id.in_list([Id::new(2), Id::new(3)])))]
pub struct HScopedReader {
    pub id: Id<HScopedReader>,
    pub person_id: Id<HScopedPerson>,
    pub post_id: Id<HScopedPost>,
    pub first_post_id: Option<Id<HScopedPost>>,
}
crate::ser_model!(HScopedReader);

#[model(table_name = "posts")]
pub struct HScopedPost {
    pub id: Id<HScopedPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(HScopedPost);

// ---- Author#special_categories: a default scope on the join model of a through create ---------

fn special_only(query: Query<HSpCategorization>) -> Query<HSpCategorization> {
    query.filter(HSpCategorization::special.eq(true))
}

/// `Author`: `has_many :special_categorizations`, `has_many :special_categories, through:`.
#[model(table_name = "authors")]
#[has_many(special_categorizations: HSpCategorization, foreign_key = author_id)]
#[has_many(special_categories: HSpCategory, through = special_categorizations, source = category)]
pub struct HSpAuthor {
    pub id: Id<HSpAuthor>,
    pub name: String,
}
crate::ser_model!(HSpAuthor);

/// `SpecialCategorization`: `default_scope { where(special: true) }`.
#[model(table_name = "categorizations", default_scope = special_only)]
#[belongs_to(category: HSpCategory)]
pub struct HSpCategorization {
    pub id: Id<HSpCategorization>,
    pub author_id: Option<Id<HSpAuthor>>,
    pub category_id: Option<Id<HSpCategory>>,
    #[column(default)]
    pub special: Option<bool>,
}
crate::ser_model!(HSpCategorization);

#[model(table_name = "categories")]
#[has_many(categorizations: HSpCategorization, foreign_key = category_id)]
pub struct HSpCategory {
    pub id: Id<HSpCategory>,
    pub name: String,
}
crate::ser_model!(HSpCategory);
