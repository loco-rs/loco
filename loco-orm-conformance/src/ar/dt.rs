//! Unit DT (D235): the `delegated_type_test.rb` models.
//!
//! `Entry` delegates through `entryable` (`Message`, `Comment`) and, over the same two columns,
//! `thing` (`Post`). The morph field is closed over all three, the delegated types name the subsets.
#![allow(missing_docs)]

use crate::models::{Comment, Post};
use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::{json, Value};

/// `Account`: the touched end of the chain (`Entry belongs_to :account, touch: true`).
#[model(table_name = "accounts")]
pub struct DtAccount {
    pub id: Id<DtAccount>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(DtAccount);

/// `Entry`: `delegated_type :entryable, types: %w[Message Comment]`, `belongs_to :account, touch: true`
/// and `delegated_type :thing, types: %w[Post], foreign_key: :entryable_id, foreign_type: :entryable_type`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "entries")]
#[belongs_to(account: DtAccount, touch)]
#[delegated_type(entryable(Message, Comment))]
#[delegated_type(thing(Post), over = entryable)]
pub struct Entry {
    pub id: Id<Entry>,
    #[polymorphic(Message, Comment, Post, no_from)]
    pub entryable: EntryEntryable,
    pub account_id: Id<DtAccount>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Entry);
// D268: `no_from` + hand-written `From`: the macro's `From<<T as Keyed>::Key>` is rejected (E0119) when the
// morph target is a type of another crate of the conformance chain; the key type is spelled out instead.
impl From<Id<Message>> for EntryEntryable {
    fn from(id: Id<Message>) -> Self {
        Self::Message(id)
    }
}
impl From<Id<Comment>> for EntryEntryable {
    fn from(id: Id<Comment>) -> Self {
        Self::Comment(id)
    }
}
impl From<Id<Post>> for EntryEntryable {
    fn from(id: Id<Post>) -> Self {
        Self::Post(id)
    }
}

/// `Message`: `has_one :entry, as: :entryable, touch: true` and `has_many :recipients`.
#[model(table_name = "messages")]
#[has_one(entry: Entry, as = entryable, touch)]
#[has_many(recipients: Recipient, foreign_key = message_id)]
pub struct Message {
    pub id: Id<Message>,
    pub subject: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Message);

/// `Recipient`: `belongs_to :message, touch: true`.
#[model(table_name = "recipients")]
#[belongs_to(message: Message, touch)]
pub struct Recipient {
    pub id: Id<Recipient>,
    pub message_id: Option<Id<Message>>,
    pub email_address: Option<String>,
}
crate::ser_model!(Recipient);

/// A class as the oracle records it: `{"__class": "Message"}`.
impl Ser for EntryEntryableClass {
    fn ser(&self) -> Value {
        json!({ "__class": self.name() })
    }
}

// ---- query constraints (reflection_test.rb) -------------------------------------------------------

/// `Sharded::Blog`: the table of `Sharded::Comment`'s `belongs_to :blog`.
#[model(table_name = "sharded_blogs")]
pub struct DtShBlog {
    #[primary_key]
    pub id: i32,
    pub name: Option<String>,
}
crate::ser_model!(DtShBlog);

/// `Sharded::Comment`: `query_constraints :blog_id, :id`, `belongs_to :blog_post` (over
/// `[:blog_id, :blog_post_id]`) and `belongs_to :blog`.
#[model(table_name = "sharded_comments", primary_key = (blog_id, id))]
#[belongs_to(blog_post: crate::ar::cr::ShBlogPost, foreign_key = (blog_id, blog_post_id))]
#[belongs_to(blog: DtShBlog, foreign_key = blog_id)]
pub struct DtShComment {
    pub blog_id: i32,
    pub id: i64,
    pub body: Option<String>,
    pub blog_post_id: Option<i64>,
}
crate::ser_model!(DtShComment);

// ---- polymorphic: custom name, touch column ------------------------------------------------------

/// `CarPolymorphicName`: `has_many :wheels, as: :wheelable`; `polymorphic_name` is `"polymorphic_car"`.
#[model(table_name = "cars")]
#[has_many(wheels: DtWheel, as = wheelable)]
pub struct DtCar {
    pub id: Id<DtCar>,
    #[column(default)]
    pub wheels_count: i32,
    pub wheels_owned_at: Option<NaiveDateTime>,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(DtCar);

/// `WheelPolymorphicName`: `belongs_to :wheelable, polymorphic: true, counter_cache: :wheels_count,
/// touch: :wheels_owned_at`.
#[model(table_name = "wheels")]
pub struct DtWheel {
    pub id: Id<DtWheel>,
    pub size: Option<i32>,
    #[polymorphic(DtCar = "polymorphic_car", counter_cache = wheels_count, touch = wheels_owned_at)]
    pub wheelable: Option<DtWheelable>,
}
crate::ser_model!(DtWheel);

// ---- inverse_of: a child of a new parent -----------------------------------------------------------

/// `Human`: `has_many :interests, inverse_of: :human`.
#[model(table_name = "humans")]
#[has_many(interests: DtInterest, foreign_key = human_id, inverse_of = human)]
pub struct DtHuman {
    pub id: Id<DtHuman>,
    pub name: Option<String>,
}
crate::ser_model!(DtHuman);

/// `Interest` with `validates_presence_of :human` (`belongs_to :human, inverse_of: :interests`).
#[model(table_name = "interests")]
#[belongs_to(human: DtHuman, foreign_key = human_id, inverse_of = interests)]
pub struct DtInterest {
    pub id: Id<DtInterest>,
    pub topic: Option<String>,
    #[validate(presence)]
    pub human_id: Option<Id<DtHuman>>,
}
crate::ser_model!(DtInterest);

// ---- has_many through a polymorphic source (reflection_test.rb) ----------------------------------------

/// `MocktailDesigner < DrinkDesigner`: the `drink_designers` table.
#[model(table_name = "drink_designers")]
pub struct DtMocktail {
    pub id: Id<DtMocktail>,
    pub name: Option<String>,
}
crate::ser_model!(DtMocktail);

/// `Hotel`: `has_many :chef_lists, as: :employable_list` and `has_many :mocktail_designers,
/// through: :chef_lists, source: :employable, source_type: "MocktailDesigner"`.
#[model(table_name = "hotels")]
#[has_many(chef_lists: DtChefList, as = employable_list)]
#[has_many(mocktail_designers: DtMocktail, through = chef_lists, source = employable, source_type = DtMocktail)]
pub struct DtHotel {
    pub id: Id<DtHotel>,
}
crate::ser_model!(DtHotel);

/// `ChefList < Chef`: `belongs_to :employable, polymorphic: true` and `belongs_to :employable_list,
/// polymorphic: true`, over the `chefs` table.
#[model(table_name = "chefs")]
pub struct DtChefList {
    pub id: Id<DtChefList>,
    #[polymorphic(DtMocktail = "MocktailDesigner")]
    pub employable: DtChefListEmployable,
    #[polymorphic(DtHotel = "Hotel")]
    pub employable_list: DtChefListList,
    pub department_id: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(DtChefList);

/// `BestHardback < Hardback`: the `hardbacks` table.
#[model(table_name = "hardbacks")]
pub struct DtHardback {
    pub id: Id<DtHardback>,
}
crate::ser_model!(DtHardback);

/// `Author`: `has_many :books` and `has_many :best_hardbacks, through: :books, source: :format_record,
/// source_type: "BestHardback"`.
#[model(table_name = "authors")]
#[has_many(books: DtBook, foreign_key = author_id)]
#[has_many(best_hardbacks: DtHardback, through = books, source = format_record, source_type = DtHardback)]
pub struct DtAuthor {
    pub id: Id<DtAuthor>,
    pub name: String,
}
crate::ser_model!(DtAuthor);

/// `Book`: `belongs_to :author` and `belongs_to :format_record, polymorphic: true`.
#[model(table_name = "books")]
pub struct DtBook {
    pub id: Id<DtBook>,
    pub author_id: Option<Id<DtAuthor>>,
    #[polymorphic(DtHardback = "BestHardback")]
    pub format_record: DtBookFormat,
}
crate::ser_model!(DtBook);

// ---- delegated type over uuid keys and custom columns (PostgreSQL only) ----------------------------

/// `UuidEntry`: `delegated_type :entryable, types: %w[UuidMessage UuidComment], primary_key: :uuid,
/// foreign_key: :entryable_uuid`.
#[model(table_name = "uuid_entries")]
#[delegated_type(entryable(UuidMessage, UuidComment))]
pub struct DtUuidEntry {
    #[primary_key]
    pub uuid: Uuid,
    #[polymorphic(UuidMessage, UuidComment, foreign_key = entryable_uuid, no_from)]
    pub entryable: DtUuidEntryEntryable,
}
crate::ser_model!(DtUuidEntry);

use crate::schema::u::{UuidComment, UuidMessage};
