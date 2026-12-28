//! Unit HC models (D223): what HB (D218) left. Rails models over fixture tables, one section
//! per feature the unit built.
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

// ---- nested attributes on a has_and_belongs_to_many (D223) -------------------------------------

/// `Pirate`: `has_and_belongs_to_many :parrots` with `accepts_nested_attributes_for :parrots,
/// allow_destroy: true, reject_if: proc(&:empty?)`; `parrots_limited`, `parrots_limited_of` and
/// `parrots_limited_fn` are the `limit: 2`, `limit: :parrots_limit` and `limit: proc { 2 }` the
/// limit tests re-declare.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "pirates")]
#[has_and_belongs_to_many(parrots: Parrot, join_table = "parrots_pirates", nested(allow_destroy, reject_empty))]
#[has_and_belongs_to_many(parrots_limited: Parrot, join_table = "parrots_pirates", nested(limit = 2, allow_destroy, reject_empty))]
#[has_and_belongs_to_many(parrots_limited_of: Parrot, join_table = "parrots_pirates", nested(limit_of = parrots_limit))]
#[has_and_belongs_to_many(parrots_limited_fn: Parrot, join_table = "parrots_pirates", nested(limit_fn = two_parrots))]
pub struct Pirate {
    pub id: Id<Pirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
    pub created_on: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(Pirate);

/// `limit: :parrots_limit`, a method of the pirate: 2 for a pirate that has a catchphrase.
const fn parrots_limit(pirate: &Pirate) -> usize {
    if pirate.catchphrase.is_some() {
        2
    } else {
        0
    }
}

/// `limit: proc { 2 }`.
const fn two_parrots() -> usize {
    2
}

/// `Parrot` (`parrot.rb`): the whole row, `before_update :increment_updated_count`.
#[model(table_name = "parrots", params, callbacks)]
#[has_and_belongs_to_many(pirates: Pirate, join_table = "parrots_pirates")]
pub struct Parrot {
    pub id: Id<Parrot>,
    #[validate(presence)]
    pub name: Option<String>,
    #[column(default)]
    pub breed: Option<i32>,
    pub color: Option<String>,
    pub parrot_sti_class: Option<String>,
    pub killer_id: Option<i64>,
    #[column(default)]
    pub updated_count: Option<i32>,
    #[column(default)]
    pub integer: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
    /// `attribute :cancel_save_from_callback` (`parrot.rb`): virtual, `nil` until assigned.
    #[transient]
    pub cancel_save_from_callback: Option<bool>,
}

impl Callbacks for Parrot {
    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> {
        let count = changes.get(Self::updated_count).unwrap_or_default();
        changes.set(Self::updated_count, count + 1);
        Ok(())
    }
}

impl crate::ser::Ser for Parrot {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["cancel_save_from_callback"] =
            serde_json::json!(self.cancel_save_from_callback);
        // The recorded parrots of these tests have the stored number, not the name of the enum.
        v["attributes"]["breed"] = serde_json::json!(self.breed);
        v
    }
}

// ---- set_ids in the update's transaction (D223) ----------------------------------------------------

/// `Author`: `validates_presence_of :name`, `has_many :posts`.
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(edges: Edge, foreign_key = source_id)]
pub struct Author {
    pub id: Id<Author>,
    #[validate(presence)]
    pub name: Option<String>,
}
crate::ser_model!(Author);

use crate::ar::assoc::f1::Edge;

/// `Post`: `belongs_to :author`.
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub title: Option<String>,
}
crate::ser_model!(Post);

// ---- foreign_type / foreign_key on `as` and `morph_to` (D223) ----------------------------------------

/// `Sponsor` over `belongs_to :thing, polymorphic: true, foreign_type: :sponsorable_type,
/// foreign_key: :sponsorable_id` (`sponsor.rb`): the same two columns as `sponsorable`, named
/// by the options. A Rust model field is one pair of columns, so the second reference over
/// them is a second model over the table.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "sponsors")]
pub struct SponsorThing {
    pub id: Id<SponsorThing>,
    #[polymorphic(
        crate::ar::assoc::t1::Member,
        crate::ar::assoc::t1::Author,
        foreign_type = sponsorable_type,
        foreign_key = sponsorable_id,
        no_from
    )]
    pub thing: Thing,
}
crate::ser_model!(SponsorThing);
// D268: `no_from` + hand-written `From`: the macro's `From<<T as Keyed>::Key>` is rejected (E0119) when the
// morph target is a type of another crate of the conformance chain; the key type is spelled out instead.
impl From<Id<crate::ar::assoc::t1::Member>> for Thing {
    fn from(id: Id<crate::ar::assoc::t1::Member>) -> Self {
        Self::Member(id)
    }
}
impl From<Id<crate::ar::assoc::t1::Author>> for Thing {
    fn from(id: Id<crate::ar::assoc::t1::Author>) -> Self {
        Self::Author(id)
    }
}

/// The polymorphic kind is the struct's name (`Post`), so these two live in their own module.
pub mod img {
    use super::{tagging, Reader, Tagging};
    use loco_orm::prelude::*;

    /// `Image`: `belongs_to :imageable, polymorphic: true, foreign_key: :imageable_identifier,
    /// foreign_type: :imageable_class`.
    #[model(table_name = "images")]
    pub struct Image {
        pub id: Id<Image>,
        #[polymorphic(Post, foreign_type = imageable_class, foreign_key = imageable_identifier)]
        pub imageable: Option<Imageable>,
    }
    crate::ser_model!(Image);

    /// `Post`: `has_many :taggings, as: :taggable`, `has_many :images, as: :imageable,
    /// foreign_key: :imageable_identifier, foreign_type: :imageable_class`, `has_many :readers`.
    #[model(table_name = "posts")]
    #[has_many(taggings: Tagging, as = taggable)]
    #[has_many(images: Image, as = imageable, foreign_type = imageable_class, foreign_key = imageable_identifier)]
    #[has_many(readers: Reader, foreign_key = post_id)]
    #[has_one(main_image: Image, as = imageable, foreign_type = imageable_class, foreign_key = imageable_identifier)]
    pub struct Post {
        pub id: Id<Post>,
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
    crate::ser_model!(Post);
}
pub use img::{Image, Post as ImagePost};

/// `Tagging`: `belongs_to :taggable, polymorphic: true`.
#[model(table_name = "taggings")]
pub struct Tagging {
    pub id: Id<Tagging>,
    #[polymorphic(ImagePost)]
    pub taggable: Taggable,
}
crate::ser_model!(Tagging);

#[model(table_name = "readers")]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Id<ImagePost>,
}
crate::ser_model!(Reader);

// ---- counter_cache: { active: false } (D223) ----------------------------------------------------------

/// `has_many :books, foreign_key: "author_id", counter_cache: { active: false }`: the column
/// is named (`books_count`) and not in use.
#[model(table_name = "authors")]
#[has_many(books: InactiveBook, foreign_key = author_id, counter_cache(active = false))]
pub struct CounterInactiveAuthor {
    pub id: Id<CounterInactiveAuthor>,
    pub name: String,
    #[column(default)]
    pub books_count: i32,
}
crate::ser_model!(CounterInactiveAuthor);

#[model(table_name = "books")]
pub struct InactiveBook {
    pub id: Id<InactiveBook>,
    pub author_id: Option<Id<CounterInactiveAuthor>>,
}
crate::ser_model!(InactiveBook);

// D268: the `Ser` impl for a loco_orm type moved to `src/ser_foreign.rs` (orphan rule: only the core crate may write it).
// ---- hooks that record database state (`callback-instance-state`, D223) ---------------------------

use std::sync::atomic::{AtomicI64, Ordering};

/// `Bulb#count_after_create`: the number of the car's bulbs a hook counted inside `after_create`
/// (`-1`: the hook did not run). A record here is a stored row, so what Rails keeps on the
/// instance is kept in a static; the harness runs one test at a time.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub static COUNT_AFTER_CREATE: AtomicI64 = AtomicI64::new(-1);

fn defaulty(query: Query<CountBulb>) -> Query<CountBulb> {
    query.filter(CountBulb::name.eq("defaulty"))
}

/// `Car`: `has_many :bulbs`, `has_many :awesome_bulbs, -> { awesome }`.
#[model(table_name = "cars")]
#[has_many(bulbs: CountBulb, foreign_key = car_id)]
#[has_many(awesome_bulbs: CountBulb, foreign_key = car_id, scope = |q| q.filter(CountBulb::frickinawesome.eq(true)))]
pub struct CountCar {
    pub id: Id<CountCar>,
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
crate::ser_model!(CountCar);

/// `Bulb`: `default_scope { where(name: "defaulty") }` and `after_create :record_count_after_create`,
/// which counts the car's bulbs (`Bulb.unscoped { car&.bulbs&.count }`) as the database holds them
/// inside the create.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "bulbs", callbacks, default_scope = defaulty)]
#[belongs_to(car: CountCar)]
pub struct CountBulb {
    #[column(name = "ID")]
    pub id: Id<CountBulb>,
    pub car_id: Option<Id<CountCar>>,
    #[column(default)]
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
crate::ser_model!(CountBulb);

impl Callbacks for CountBulb {
    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        if op == Op::Create
            && let Some(car) = self.car_id
        {
            let count = Self::unscoped()
                .filter(Self::car_id.eq(car))
                .count()
                .on(db)
                .await?;
            COUNT_AFTER_CREATE.store(count, Ordering::SeqCst);
        }
        Ok(())
    }
}

/// `Client#rollback_on_save`: set by the `create` block; `after_save` then rolls the save back.
pub static ROLLBACK_ON_SAVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// `Client#rollback_on_create_called`: `-1` nil, `0` false, `1` true (set by `after_rollback(on: :create)`).
pub static ROLLBACK_ON_CREATE_CALLED: std::sync::atomic::AtomicI8 =
    std::sync::atomic::AtomicI8::new(-1);

/// `Firm`: `has_many :clients`.
#[model(table_name = "companies")]
#[has_many(clients: RollbackClient, foreign_key = client_of, scope = |q| q.filter(RollbackClient::type_.eq("Client")))]
pub struct RollbackFirm {
    pub id: Id<RollbackFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(RollbackFirm);

/// `Client`: `after_save { raise ActiveRecord::Rollback if rollback_on_save }` and
/// `after_rollback(on: :create) { |client| client.rollback_on_create_called = true }`.
#[model(table_name = "companies", callbacks)]
pub struct RollbackClient {
    pub id: Id<RollbackClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub name: Option<String>,
    pub client_of: Option<Id<RollbackFirm>>,
    #[column(default)]
    pub rating: Option<i64>,
    #[column(default)]
    pub description: Option<String>,
}
crate::ser_model!(RollbackClient);

impl Callbacks for RollbackClient {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        if ROLLBACK_ON_SAVE.load(Ordering::SeqCst) {
            return Err(Error::RolledBack);
        }
        Ok(())
    }

    fn after_rollback(&self, op: Op) {
        if op == Op::Create {
            ROLLBACK_ON_CREATE_CALLED.store(1, Ordering::SeqCst);
        }
    }
}

// ---- the models the harness lacked (D223) -----------------------------------------------------------

/// `Book` (`book.rb`) over every column of `books`, with `has_many :citations` and
/// `has_many :references, -> { distinct }, through: :citations, source: :reference_of`. The ten
/// `enum` attributes are stored as the integers and strings the table holds; a record is
/// serialised through the harness's enum table, which names each by its Rails name.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "books")]
#[has_many(citations: BookCitation, foreign_key = book1_id)]
#[has_many(references: EnumBook, through = citations, source = reference_of, scope = loco_orm::Query::distinct)]
pub struct EnumBook {
    pub id: Id<EnumBook>,
    pub author_id: Option<i64>,
    pub format: Option<String>,
    pub format_record_id: Option<i32>,
    pub format_record_type: Option<String>,
    pub name: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
    #[column(default)]
    pub last_read: Option<crate::int_enums::LastRead>,
    pub nullable_status: Option<i32>,
    #[column(default)]
    pub language: Option<i32>,
    #[column(default)]
    pub author_visibility: Option<i32>,
    #[column(default)]
    pub illustrator_visibility: Option<i32>,
    #[column(default)]
    pub font_size: Option<i32>,
    #[column(default)]
    pub difficulty: Option<i32>,
    pub rating: Option<f64>,
    #[column(default)]
    pub cover: Option<String>,
    #[column(default)]
    pub symbol_status: Option<String>,
    pub isbn: Option<String>,
    pub external_id: Option<String>,
    pub original_name: Option<String>,
    pub published_on: Option<NaiveDateTime>,
    pub boolean_status: Option<bool>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<Date>,
}
crate::ser_model!(EnumBook);

/// `Citation`: `belongs_to :reference_of, class_name: "Book", foreign_key: :book2_id`.
#[model(table_name = "citations")]
#[belongs_to(reference_of: EnumBook, foreign_key = book2_id)]
pub struct BookCitation {
    pub id: Id<BookCitation>,
    pub book1_id: Option<i64>,
    pub book2_id: Option<Id<EnumBook>>,
    pub citation_id: Option<i64>,
}
crate::ser_model!(BookCitation);

/// `Crisis` (`eager_singularization_test.rb`): `has_and_belongs_to_many :messes`. The tables
/// are made by the test, as Rails' `setup` makes them.
#[model(table_name = "crises")]
#[has_and_belongs_to_many(messes: Mess, join_table = "crises_messes")]
pub struct Crisis {
    pub id: Id<Crisis>,
    pub name: Option<String>,
}
crate::ser_model!(Crisis);

/// `Mess`: `has_and_belongs_to_many :crises`.
#[model(table_name = "messes")]
#[has_and_belongs_to_many(crises: Crisis, join_table = "crises_messes")]
pub struct Mess {
    pub id: Id<Mess>,
    pub name: Option<String>,
}
crate::ser_model!(Mess);

/// `Post` over every column of `posts`: a record is named by its stored class
/// (`SpecialPost`), as Rails builds the instance.
#[model(table_name = "posts")]
pub struct EagerPost {
    pub id: Id<EagerPost>,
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

impl crate::ser::Ser for EagerPost {
    fn ser(&self) -> serde_json::Value {
        crate::ar::assoc::t3::as_class(self)
    }
}

/// `Author`: `has_many :posts`, `has_many :other_posts, class_name: "Post"` and
/// `has_many :special_posts` (`SpecialPost < Post`: the rows stored as that class).
#[model(table_name = "authors")]
#[has_many(posts: EagerPost, foreign_key = author_id)]
#[has_many(other_posts: EagerPost, foreign_key = author_id)]
#[has_many(special_posts: EagerPost, foreign_key = author_id, scope = |q| q.filter(EagerPost::type_.eq("SpecialPost")))]
pub struct EagerAuthor {
    pub id: Id<EagerAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(EagerAuthor);

/// `Category`: `has_and_belongs_to_many :posts`, `:special_posts` and `:other_posts`, each
/// `class_name: "Post"` over `categories_posts`.
#[model(table_name = "categories")]
#[has_and_belongs_to_many(posts: EagerPost, join_table = "categories_posts", foreign_key = "category_id", association_foreign_key = "post_id")]
#[has_and_belongs_to_many(special_posts: EagerPost, join_table = "categories_posts", foreign_key = "category_id", association_foreign_key = "post_id")]
#[has_and_belongs_to_many(other_posts: EagerPost, join_table = "categories_posts", foreign_key = "category_id", association_foreign_key = "post_id")]
pub struct EagerCategory {
    pub id: Id<EagerCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(EagerCategory);
