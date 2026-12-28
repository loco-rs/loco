//! Hand-written models of `enum_test.rb` (`book.rb`, `computer.rb`): `Book` with every enum
//! the Rails model declares, and the one-off `Class.new(ActiveRecord::Base)` classes of the
//! tests (each a model over the same table with its own enum).
//!
//! A Rails `enum :status, [:proposed, :written, :published]` is a `#[db_enum(int)]` whose
//! discriminants are the stored integers; `on(EBook::status)` generates the scopes,
//! predicates and setters of the Rails macro (`EBook::published()`, `is_published()`,
//! `set_published()`; querying guide, section 17).
#![allow(missing_docs, dead_code)]

use loco_orm::prelude::*;
use loco_orm_conformance::ser::Ser;
use serde_json::{json, Value};

/// Gives a `#[db_enum]` its Rails name (`name()`, the oracle's `Ser`) and `from_name`, the
/// way Rails casts a name to the value.
macro_rules! named {
    ($t:ident { $($v:ident => $n:literal),+ $(,)? }) => {
        impl $t {
            /// The Rails name of the value.
            pub const fn name(self) -> &'static str {
                match self { $($t::$v => $n),+ }
            }
            /// The value a Rails name casts to.
            pub fn from_name(name: &str) -> Option<Self> {
                match name { $($n => Some($t::$v),)+ _ => None }
            }
        }
        impl Ser for $t {
            fn ser(&self) -> Value {
                json!(self.name())
            }
        }
    };
}

/// `enum :status, [:proposed, :written, :published]`.
#[db_enum(
    int,
    on(EBook::status),
    on(AliasBook::aliased_status),
    on(SubBook1::status)
)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}
named!(BStatus { Proposed => "proposed", Written => "written", Published => "published" });

/// `enum :last_read, { unread: 0, reading: 2, read: 3, forgotten: nil }`: `forgotten` is NULL.
#[db_enum(int, on(EBook::last_read))]
pub enum LastRead {
    Unread = 0,
    Reading = 2,
    Read = 3,
}
named!(LastRead { Unread => "unread", Reading => "reading", Read => "read" });

/// `enum :nullable_status, [:single, :married]`.
#[db_enum(int, on(EBook::nullable_status))]
pub enum NullableStatus {
    Single = 0,
    Married = 1,
}
named!(NullableStatus { Single => "single", Married => "married" });

/// `enum :language, [:english, :spanish, :french], prefix: :in`.
#[db_enum(int, on(EBook::language, prefix = "in"))]
pub enum Language {
    English = 0,
    Spanish = 1,
    French = 2,
}
named!(Language { English => "english", Spanish => "spanish", French => "french" });

/// `enum :author_visibility, [:visible, :invisible], prefix: true` (and `illustrator_visibility`).
#[db_enum(
    int,
    on(EBook::author_visibility, prefix = true),
    on(EBook::illustrator_visibility, prefix = true)
)]
pub enum Visibility {
    Visible = 0,
    Invisible = 1,
}
named!(Visibility { Visible => "visible", Invisible => "invisible" });

/// `enum :font_size, [:small, :medium, :large], prefix: :with, suffix: true`.
#[db_enum(int, on(EBook::font_size, prefix = "with", suffix = true))]
pub enum FontSize {
    Small = 0,
    Medium = 1,
    Large = 2,
}
named!(FontSize { Small => "small", Medium => "medium", Large => "large" });

/// `enum :difficulty, [:easy, :medium, :hard], suffix: :to_read`.
#[db_enum(int, on(EBook::difficulty, suffix = "to_read"))]
pub enum Difficulty {
    Easy = 0,
    Medium = 1,
    Hard = 2,
}
named!(Difficulty { Easy => "easy", Medium => "medium", Hard => "hard" });

/// `enum :cover, { hard: "hard", soft: "soft" }`.
#[db_enum(text, on(EBook::cover))]
pub enum Cover {
    Hard,
    Soft,
}
named!(Cover { Hard => "hard", Soft => "soft" });

/// `enum :symbol_status, { proposed: :proposed, published: :published }, prefix: true`.
#[db_enum(text, on(EBook::symbol_status, prefix = true))]
pub enum SymbolStatus {
    Proposed,
    Published,
}
named!(SymbolStatus { Proposed => "proposed", Published => "published" });

/// `PublishedBook`: `enum :cover, { hard: "0", soft: "1" }`.
#[db_enum(text, on(PBook::cover))]
pub enum PCover {
    #[stored("0")]
    Hard,
    #[stored("1")]
    Soft,
}
named!(PCover { Hard => "hard", Soft => "soft" });

/// Rails prints a `last_read` of NULL as the label `forgotten` (`forgotten: nil`).
pub fn last_read_label(v: Option<LastRead>) -> &'static str {
    v.map_or("forgotten", LastRead::name)
}

/// `enum :boolean_status, { enabled: true, disabled: false }`.
#[db_enum(bool, on(EBook::boolean_status))]
pub enum BooleanStatus {
    #[stored(true)]
    Enabled,
    #[stored(false)]
    Disabled,
}

/// `Book` (`book.rb`), every column.
#[model(table_name = "books")]
pub struct EBook {
    pub id: Id<EBook, i32>,
    pub author_id: Option<i64>,
    pub format: Option<String>,
    pub format_record_id: Option<i32>,
    pub format_record_type: Option<String>,
    pub name: Option<String>,
    #[column(default)]
    pub status: Option<BStatus>,
    #[column(default)]
    pub last_read: Option<LastRead>,
    pub nullable_status: Option<NullableStatus>,
    #[column(default)]
    pub language: Option<Language>,
    #[column(default)]
    pub author_visibility: Option<Visibility>,
    #[column(default)]
    pub illustrator_visibility: Option<Visibility>,
    #[column(default)]
    pub font_size: Option<FontSize>,
    #[column(default)]
    pub difficulty: Option<Difficulty>,
    pub rating: Option<f64>,
    #[column(default)]
    pub cover: Option<Cover>,
    #[column(default)]
    pub symbol_status: Option<SymbolStatus>,
    pub isbn: Option<String>,
    pub external_id: Option<String>,
    pub original_name: Option<String>,
    pub published_on: Option<NaiveDateTime>,
    pub boolean_status: Option<BooleanStatus>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<Date>,
}
loco_orm_conformance::ser_model!(EBook);

/// Rails generates `Book.forgotten` from `forgotten: nil`. An enum here has no label for NULL, so the
/// model writes the scope.
#[scopes]
impl EBook {
    #[scope]
    pub fn forgotten(q: Query<Self>) -> Query<Self> {
        q.filter(Self::last_read.is_null())
    }
}

/// `Author` (`author.rb`): `has_many :unpublished_books, -> { where(status: [:proposed, :written]) }`.
#[model(table_name = "authors")]
#[has_many(unpublished_books: EBook, foreign_key = author_id, scope = |q| q.filter(EBook::status.in_list([BStatus::Proposed, BStatus::Written])))]
pub struct EAuthor {
    pub id: Id<EAuthor>,
    pub name: String,
}

/// `PublishedBook` (`book.rb`): `enum :cover, { hard: "0", soft: "1" }`.
#[model(table_name = "books")]
pub struct PBook {
    pub id: Id<PBook, i32>,
    pub cover: Option<PCover>,
}

/// `enum :status, [:proposed, :written]`, a one-off class over `books` (`enums are distinct per class`).
#[db_enum(int)]
pub enum Status1 {
    Proposed = 0,
    Written = 1,
}
named!(Status1 { Proposed => "proposed", Written => "written" });

#[model(table_name = "books")]
pub struct Klass1 {
    pub id: Id<Klass1, i32>,
    pub status: Option<Status1>,
}

/// `enum :status, [:drafted, :uploaded]`.
#[db_enum(int, on(SubBook2::status))]
pub enum Status2 {
    Drafted = 0,
    Uploaded = 1,
}
named!(Status2 { Drafted => "drafted", Uploaded => "uploaded" });

#[model(table_name = "books")]
pub struct Klass2 {
    pub id: Id<Klass2, i32>,
    pub status: Option<Status2>,
}

/// `Class.new(Book)`: the subclass has the enum of `Book`.
#[model(table_name = "books")]
pub struct SubBook1 {
    pub id: Id<SubBook1, i32>,
    #[column(default)]
    pub status: Option<BStatus>,
}

/// `Class.new(Book) { enum :status, [:drafted, :uploaded] }`: its own enum over the same column.
#[model(table_name = "books")]
pub struct SubBook2 {
    pub id: Id<SubBook2, i32>,
    #[column(default)]
    pub status: Option<Status2>,
}

/// `alias_attribute :aliased_status, :status; enum :aliased_status, [..]`.
#[model(table_name = "books")]
pub struct AliasBook {
    pub id: Id<AliasBook, i32>,
    #[column(name = "status")]
    pub aliased_status: Option<BStatus>,
}

/// `enum :status, [:proposed, :written]; validates_uniqueness_of :status`.
#[model(table_name = "books")]
pub struct UniqBook {
    pub id: Id<UniqBook, i32>,
    #[validate(uniqueness)]
    pub status: Option<Status1>,
}

/// `enum :status, [:proposed, :written]; validates_inclusion_of :status, in: ["written"]`.
#[model(table_name = "books")]
pub struct InclBook {
    pub id: Id<InclBook, i32>,
    #[validate(inclusion = [Status1::Written])]
    pub status: Option<Status1>,
}

/// `enum :status, active: 0, archived: 1`.
#[db_enum(int, on(KwBook::status))]
pub enum ActiveStatus {
    Active = 0,
    Archived = 1,
}
named!(ActiveStatus { Active => "active", Archived => "archived" });

#[model(table_name = "books")]
pub struct KwBook {
    pub id: Id<KwBook, i32>,
    #[column(default)]
    pub status: Option<ActiveStatus>,
}

/// `enum :status, default: 0, scopes: 1, prefix: 2, suffix: 3` (option names as labels), and the same
/// labels on `last_read` with `prefix: "p", suffix: true`.
#[db_enum(
    int,
    on(OptBook::status),
    on(OptBook::last_read, prefix = "p", suffix = true)
)]
pub enum OptionNames {
    Default = 0,
    Scopes = 1,
    Prefix = 2,
    Suffix = 3,
}
named!(OptionNames { Default => "default", Scopes => "scopes", Prefix => "prefix", Suffix => "suffix" });

#[model(table_name = "books")]
pub struct OptBook {
    pub id: Id<OptBook, i32>,
    #[column(default)]
    pub status: Option<OptionNames>,
    #[column(default)]
    pub last_read: Option<OptionNames>,
}

/// `enum :language, [:🇺🇸, :🇪🇸, :🇫🇷]`. No Rust method can be called `🇺🇸`: the emoji is the label, and the
/// scopes and predicates take the variant's name.
#[db_enum(int, on(FlagBook::language))]
pub enum Flag {
    #[label("🇺🇸")]
    Us = 0,
    #[label("🇪🇸")]
    Es = 1,
    #[label("🇫🇷")]
    Fr = 2,
}

#[model(table_name = "books")]
pub struct FlagBook {
    pub id: Id<FlagBook, i32>,
    #[column(default)]
    pub language: Option<Flag>,
}

/// `enum :extendedWarranty, [:extendedSilver, :extendedGold]`.
#[db_enum(int, on(WComputer::extended_warranty))]
pub enum Warranty {
    ExtendedSilver = 0,
    ExtendedGold = 1,
}
named!(Warranty { ExtendedSilver => "extendedSilver", ExtendedGold => "extendedGold" });

/// `enum :timezone, [:"Etc/GMT+1", :"Etc/GMT-1"]`. `+` and `-` are in no Rust name: they are in the label, and
/// the method names spell them out.
#[db_enum(int, on(ZComputer::timezone))]
pub enum Zone {
    #[label("Etc/GMT+1")]
    #[method_name("Etc_GMT_plus_1")]
    EtcGmtPlus1 = 0,
    #[label("Etc/GMT-1")]
    #[method_name("Etc_GMT_minus_1")]
    EtcGmtMinus1 = 1,
}

#[model(table_name = "computers")]
pub struct WComputer {
    pub id: Id<WComputer>,
    pub developer: i32,
    #[column(name = "extendedWarranty")]
    pub extended_warranty: Warranty,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

#[model(table_name = "computers")]
pub struct ZComputer {
    pub id: Id<ZComputer>,
    pub developer: i32,
    #[column(name = "extendedWarranty")]
    pub extended_warranty: i32,
    pub timezone: Option<Zone>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

/// `enum :rating, { low: 0.0, medium: 0.5, high: 1.0 }, prefix: true` over the float column
/// `books.rating` (`enum_test.rb:515`).
#[db_enum(float, on(RatedBook::rating, prefix = true))]
pub enum Rating {
    #[stored(0.0)]
    Low,
    #[stored(0.5)]
    Medium,
    #[stored(1.0)]
    High,
}
named!(Rating { Low => "low", Medium => "medium", High => "high" });

#[model(table_name = "books")]
pub struct RatedBook {
    pub id: Id<RatedBook, i32>,
    pub rating: Option<Rating>,
}

/// `attribute :status, default: 2; enum :status, [:proposed, :written, :published]`
/// and `enum :status, [..], default: :published` (`enum_test.rb:832`, `:842`).
const fn published() -> BStatus {
    BStatus::Published
}

#[model(table_name = "books")]
pub struct DefaultedBook {
    pub id: Id<DefaultedBook, i32>,
    #[column(initial = published)]
    pub status: Option<BStatus>,
}

/// `enum :status, { proposed => 0, written => 1 }` whose keys are `Struct.new(:to_s)` objects.
#[db_enum(int, on(KeyBook::status))]
pub enum KeyStatus {
    Proposed = 0,
    Written = 1,
}

/// The Struct key the label stands for.
impl Ser for KeyStatus {
    fn ser(&self) -> Value {
        json!({ "__struct": "anonymous#1", "members": { "to_s": self.label() } })
    }
}

#[model(table_name = "books")]
pub struct KeyBook {
    pub id: Id<KeyBook, i32>,
    #[column(default)]
    pub status: Option<KeyStatus>,
}

/// `attribute :my_genre, :integer; enum :my_genre, [:adventure, :comic]`: no column is called `my_genre`.
#[db_enum(int)]
pub enum Genre {
    Adventure = 0,
    Comic = 1,
}

#[model(table_name = "books")]
pub struct GenreBook {
    pub id: Id<GenreBook, i32>,
    #[transient]
    pub my_genre: Option<Genre>,
}
