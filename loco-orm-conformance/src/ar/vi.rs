//! Unit VI (D249): models of the validation and error-message remainders.
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;
use loco_orm::validate::Validator;

fn d(unscaled: i64, scale: u32) -> Decimal {
    Decimal::new(unscaled, scale)
}
fn big() -> Decimal {
    // `1_000_000_000.123454`
    d(1_000_000_000_123_454, 6)
}
fn sixty_five_six() -> Decimal {
    d(656, 1)
}
fn p5_target() -> Decimal {
    d(12345, 2)
}
fn max_99_99() -> Decimal {
    d(9999, 2)
}
fn greater_than_one(v: &Decimal) -> std::result::Result<(), String> {
    if *v > Decimal::ONE {
        Ok(())
    } else {
        Err("must be greater than 1".into())
    }
}

/// `attribute :virtual_decimal_number, :decimal`, `equal_to: 1_000_000_000.123454`.
#[model(table_name = "numeric_data")]
pub struct ViVirtual {
    pub id: Id<ViVirtual>,
    #[transient(decimal)]
    #[validate(range(min = big(), max = big(), digits = 15))]
    pub virtual_decimal_number: Decimal,
}

/// `attribute :virtual_decimal_number, :decimal`, `equal_to: BigDecimal("65.6")`.
#[model(table_name = "numeric_data")]
pub struct ViNoPrecision {
    pub id: Id<ViNoPrecision>,
    #[transient(decimal)]
    #[validate(range(min = sixty_five_six(), max = sixty_five_six(), digits = 15))]
    pub virtual_decimal_number: Decimal,
}

/// `attribute :virtual_decimal_number, :decimal, precision: 5`, `equal_to: 123.45`.
#[model(table_name = "numeric_data")]
pub struct ViPrecision5 {
    pub id: Id<ViPrecision5>,
    #[transient(decimal(precision = 5))]
    #[validate(range(min = p5_target(), max = p5_target(), digits = 5))]
    pub virtual_decimal_number: Decimal,
}

/// `attribute :virtual_decimal_number, :decimal, scale: 2`, `greater_than: 1`.
#[model(table_name = "numeric_data")]
pub struct ViScale2 {
    pub id: Id<ViScale2>,
    #[transient(decimal(scale = 2))]
    #[validate(custom = greater_than_one)]
    pub virtual_decimal_number: Decimal,
}

/// `attribute :virtual_decimal_number, :decimal, precision: 4, scale: 2`, `less_than_or_equal_to: 99.99`.
#[model(table_name = "numeric_data")]
pub struct ViPrecision4Scale2 {
    pub id: Id<ViPrecision4Scale2>,
    #[transient(decimal(precision = 4, scale = 2))]
    #[validate(range(max = max_99_99(), digits = 4))]
    pub virtual_decimal_number: Decimal,
}

/// `Class.new(Toy) { def self.name = "MercedesCar" }` with `primary_key = :name`.
#[model(table_name = "toys")]
pub struct MercedesCar {
    #[column(default)]
    pub toy_id: i64,
    #[primary_key]
    pub name: String,
    pub pet_id: Option<i32>,
    #[column(name = "integer")]
    pub integer_: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

/// `Reply` over `topics` with `belongs_to :topic` (the target `validates_associated :topic, on:
/// :custom` checks); the `custom` context is the one the owner is validated in.
#[model(table_name = "topics")]
#[belongs_to(topic: crate::ar::va::VaTopicCustom, foreign_key = parent_id)]
pub struct ViReply {
    pub id: Id<ViReply>,
    #[validate(presence, on = custom)]
    pub title: Option<String>,
    pub content: Option<String>,
    pub parent_id: Option<Id<crate::ar::va::VaTopicCustom>>,
}

/// `Reply` over `topics` with `belongs_to :topic` (`validates_associated :topic, on: :create`).
#[model(table_name = "topics")]
#[belongs_to(topic: crate::ar::va::VaTopicCreate, foreign_key = parent_id)]
pub struct ViCreateReply {
    pub id: Id<ViCreateReply>,
    pub title: Option<String>,
    pub content: Option<String>,
    pub parent_id: Option<Id<crate::ar::va::VaTopicCreate>>,
}

/// `Class.new { def valid?(context = nil) = true }`: an object that is no record of the model but
/// answers `valid?` (`validates_associated` holds anything that does).
pub struct AlwaysValidReply;

impl loco_orm::validate::Valid for AlwaysValidReply {
    type Model = crate::ar::va::VaReply;
    fn check(&self) -> std::result::Result<(), loco_orm::error::ValidationErrors> {
        Ok(())
    }
}

/// `FamousShip`: `validates_presence_of :name, on: :conference`.
#[model(table_name = "ships")]
pub struct ViFamousShip {
    pub id: Id<ViFamousShip>,
    #[validate(presence, on = conference)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<ViFamousPirate>>,
}

/// `FamousPirate`: `has_many :famous_ships`, `validates_presence_of :catchphrase, on: :conference`.
#[model(table_name = "pirates")]
#[has_many(famous_ships: ViFamousShip, foreign_key = pirate_id)]
pub struct ViFamousPirate {
    pub id: Id<ViFamousPirate>,
    #[validate(presence, on = conference)]
    pub catchphrase: Option<String>,
}

fn good_credit(v: &Validator<'_, ViAccount>) {
    if v.get(ViAccount::credit_limit)
        .is_none_or(|limit| limit <= 10_000)
    {
        v.error(ViAccount::credit_limit, "too low");
    }
}

/// `Account`: `validate :ensure_good_credit, on: :bank_loan`.
#[model(table_name = "accounts", validate(with = good_credit, on = bank_loan))]
pub struct ViAccount {
    pub id: Id<ViAccount>,
    pub firm_id: Option<i64>,
    pub credit_limit: Option<i32>,
}

/// `Firm`: `has_one :account, validate: true`.
#[model(table_name = "companies")]
#[has_one(account: ViAccount, foreign_key = firm_id, validate)]
pub struct ViFirm {
    pub id: Id<ViFirm>,
    #[validate(presence, on = bank_loan)]
    pub name: Option<String>,
}

fn should_be_favorite(v: &Validator<'_, ViReference>) {
    if v.get(ViReference::favorite) != Some(true) {
        v.base("should be favorite");
    }
}

/// `Reference`: `validate :should_be_favorite` (an error on `:base`).
#[model(table_name = "references", validate = should_be_favorite)]
pub struct ViReference {
    pub id: Id<ViReference>,
    pub person_id: Option<i32>,
    pub job_id: Option<i32>,
    pub favorite: Option<bool>,
}

/// `Person`: `has_many :references, autosave: true, index_errors: true`.
#[model(table_name = "people")]
#[has_many(references: ViReference, foreign_key = person_id, autosave)]
pub struct ViPerson {
    pub id: Id<ViPerson>,
    pub first_name: String,
}

/// `validate :should_be_favorite` then `validates_presence_of :job_id`, in the order Rails runs them.
fn should_be_favorite_job(v: &Validator<'_, ViJobReference>) {
    if v.get(ViJobReference::favorite) != Some(true) {
        v.base("should be favorite");
    }
    if v.get(ViJobReference::job_id).is_none() {
        v.error_kind(ViJobReference::job_id, loco_orm::error::ErrorKind::Blank);
    }
}

/// An anonymous `Reference` of the autosave i18n tests: `validate :should_be_favorite`,
/// `validates_presence_of :job_id`.
#[model(table_name = "references", validate = should_be_favorite_job)]
pub struct ViJobReference {
    pub id: Id<ViJobReference>,
    pub person_id: Option<i32>,
    pub job_id: Option<i32>,
    pub favorite: Option<bool>,
}

/// An anonymous `Person` of the autosave i18n tests: `has_many :references, autosave: true,
/// index_errors: true` and `has_one :reference, autosave: true`.
#[model(table_name = "people")]
#[has_many(references: ViJobReference, foreign_key = person_id, autosave)]
#[has_one(reference: ViJobReference, foreign_key = person_id, autosave)]
pub struct ViJobPerson {
    pub id: Id<ViJobPerson>,
    pub first_name: String,
}

// D268: the `Ser` impl for a loco_orm type moved to `src/ser_foreign.rs` (orphan rule: only the core crate may write it).
// ---- nested errors from nested attributes (`nested_error_test`) ---------------------------------

/// `reject_if: lambda { |attrs| attrs[:pitch]&.odd? }`.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    reason = "the pitch is a whole float (fract() == 0) of small magnitude, so the i64 cast is exact"
)]
pub fn odd_pitch(peg: &ViPegParams) -> bool {
    peg.pitch
        .flatten()
        .is_some_and(|pitch| pitch.fract() == 0.0 && (pitch as i64) % 2 != 0)
}

/// `Guitar`: `has_many :tuning_pegs, index_errors: :nested_attributes_order`,
/// `accepts_nested_attributes_for :tuning_pegs, reject_if: ..`.
#[model(table_name = "guitars")]
#[has_many(tuning_pegs: ViPeg, foreign_key = guitar_id, autosave, nested(reject_if = odd_pitch, index_errors))]
pub struct ViGuitar {
    pub id: Id<ViGuitar>,
    pub color: Option<String>,
}
crate::ser_model!(ViGuitar);

/// `TuningPeg`: `validates_numericality_of :pitch`.
#[model(table_name = "tuning_pegs", params)]
pub struct ViPeg {
    pub id: Id<ViPeg>,
    pub guitar_id: Option<Id<ViGuitar>>,
    #[validate(numericality)]
    pub pitch: Option<f64>,
}
impl crate::ser::Ser for ViPeg {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["__record"] = serde_json::json!("TuningPeg");
        v
    }
}

/// `Owner` of `AssociationsNestedErrorWithSingularAssociationTest`: `has_one :pet`,
/// `accepts_nested_attributes_for :pet`, `validates_associated :pet`.
#[model(table_name = "owners")]
#[has_one(pet: ViNestedPet, foreign_key = owner_id, autosave)]
pub struct ViNestedOwner {
    #[primary_key]
    pub owner_id: Id<ViNestedOwner>,
    pub name: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub happy_at: Option<NaiveDateTime>,
    pub essay_id: Option<String>,
}

/// `Pet` of that test: `validates :name, presence: true`.
#[model(table_name = "pets", params)]
pub struct ViNestedPet {
    #[primary_key]
    pub pet_id: Id<ViNestedPet>,
    #[validate(presence)]
    pub name: Option<String>,
    pub owner_id: Option<Id<ViNestedOwner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

/// The validation errors of a failed write.
///
/// # Panics
/// When the error is something else.
#[must_use]
pub fn validation_of(error: loco_orm::Error) -> loco_orm::error::ValidationErrors {
    match error {
        loco_orm::Error::Validation(errors) => errors,
        other => panic!("not a validation error: {other}"),
    }
}

/// `{ pitch: nil }`: the attribute is sent, and it is nil.
#[must_use]
pub fn nil_peg() -> ViPegParams {
    let mut peg = ViPegParams::new();
    peg.pitch = Some(None);
    peg
}

// ---- an autosaved habtm (`test_should_default_invalid_error_from_i18n`) --------------------------

/// `Pirate`: `has_and_belongs_to_many :autosaved_parrots, autosave: true`,
/// `validates_presence_of :catchphrase`.
#[model(table_name = "pirates")]
#[has_and_belongs_to_many(autosaved_parrots: ViParrot,
    join_table = "parrots_pirates",
    foreign_key = "pirate_id",
    association_foreign_key = "parrot_id",
    autosave
)]
pub struct ViPirate {
    pub id: Id<ViPirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
}
crate::ser_model!(ViPirate);

/// `Parrot`: `validates_presence_of :name`.
#[model(table_name = "parrots")]
#[has_and_belongs_to_many(pirates: ViPirate,
    join_table = "parrots_pirates",
    foreign_key = "parrot_id",
    association_foreign_key = "pirate_id"
)]
pub struct ViParrot {
    pub id: Id<ViParrot>,
    #[validate(presence)]
    pub name: Option<String>,
}
crate::ser_model!(ViParrot);

// ---- fractional-second precision on time columns (`date_time_precision_test`, D266) -------------

macro_rules! foo_datetimes {
    ($(#[$doc:meta])* $name:ident, $created:expr, $updated:expr) => {
        $(#[$doc])*
        #[model(table_name = "foos")]
        pub struct $name {
            pub id: Id<$name>,
            #[timestamp(none)]
            #[column(precision = $created)]
            pub created_at: Option<NaiveDateTime>,
            #[timestamp(none)]
            #[column(precision = $updated)]
            pub updated_at: Option<NaiveDateTime>,
        }
    };
}

foo_datetimes!(
    /// `created_at` precision 0, `updated_at` precision 6.
    ViFooP0P6,
    0,
    6
);
foo_datetimes!(
    /// `created_at` precision 0, `updated_at` precision 4.
    ViFooP0P4,
    0,
    4
);

/// `add_column :foos, :created_at, :datetime, precision: nil` and `:updated_at, :datetime`: the
/// first keeps whatever it is given, the second the default six digits.
#[model(table_name = "foos")]
pub struct ViFooNoPrecision {
    pub id: Id<ViFooNoPrecision>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    #[column(precision = 6)]
    pub updated_at: Option<NaiveDateTime>,
}

macro_rules! foo_times {
    ($name:ident, $start:expr, $finish:expr) => {
        #[model(table_name = "foos")]
        pub struct $name {
            pub id: Id<$name>,
            #[column(precision = $start)]
            pub start: Option<chrono::NaiveTime>,
            #[column(precision = $finish)]
            pub finish: Option<chrono::NaiveTime>,
        }
    };
}

foo_times!(ViTimeP0P6, 0, 6);
foo_times!(ViTimeP0P4, 0, 4);

/// `add_column :foos, :start, :time` (no precision) and `:finish, :time, precision: 6`.
#[model(table_name = "foos")]
pub struct ViTimeNoPrecision {
    pub id: Id<ViTimeNoPrecision>,
    pub start: Option<chrono::NaiveTime>,
    #[column(precision = 6)]
    pub finish: Option<chrono::NaiveTime>,
}

/// `with_postgresql_datetime_type(:timestamptz)`: the columns are `timestamptz`, read as UTC instants.
#[model(table_name = "foos")]
pub struct ViFooTz {
    pub id: Id<ViFooTz>,
    #[timestamp(none)]
    #[column(precision = 0)]
    pub created_at: Option<Timestamp>,
    #[timestamp(none)]
    #[column(precision = 4)]
    pub updated_at: Option<Timestamp>,
}

// ---- the attribute API over `overloaded_types` (`attributes_test`, D266) ---------------------------

use loco_orm::types::{
    Attr, AttributeInput, AttributeType, DateTimeAttr, FloatAttr, IntegerAttr, StringAttr,
};
use std::sync::atomic::{AtomicI64, Ordering};

/// The column default 500.0, read through the integer type.
#[must_use]
pub const fn five_hundred() -> Attr<IntegerAttr<f64>> {
    Attr(500)
}
#[must_use]
pub fn overloaded_default() -> String {
    "the overloaded default".to_owned()
}
#[must_use]
pub fn original_default() -> String {
    "the original default".to_owned()
}
#[must_use]
#[allow(
    clippy::missing_panics_doc,
    reason = "test-port helper that panics on a failed setup step by design; ports document the Rails row, not a # Panics contract"
)]
pub fn one_two_three() -> Attr<IntegerAttr<f64>> {
    Attr::cast("123").expect("cast").expect("not nil")
}
#[must_use]
pub fn decimal_one_two_three() -> Decimal {
    Decimal::from(123)
}
#[must_use]
pub fn now_time() -> Attr<DateTimeAttr<3, 2, 1>> {
    Attr(chrono::Utc::now().naive_utc())
}

/// `OverloadedType`: `attribute :overloaded_float, :integer`, `:overloaded_string_with_limit, :string,
/// limit: 50`, `:non_existent_decimal, :decimal`, `:string_with_default, :string, default: ..`.
#[model(table_name = "overloaded_types")]
pub struct ViOverloaded {
    pub id: Id<ViOverloaded>,
    #[column(initial = five_hundred)]
    pub overloaded_float: Option<Attr<IntegerAttr<f64>>>,
    pub unoverloaded_float: Option<Attr<FloatAttr>>,
    pub overloaded_string_with_limit: Option<Attr<StringAttr<50>>>,
    #[column(initial = overloaded_default)]
    pub string_with_default: Option<String>,
    pub inferred_string: Option<String>,
    pub overloaded_boolean: Option<bool>,
    pub starts_at: Option<NaiveDateTime>,
    pub ends_at: Option<NaiveDateTime>,
    #[transient(decimal)]
    pub non_existent_decimal: Option<Decimal>,
}

/// `UnoverloadedType`: the same table with its columns as they are; the float casts text as a
/// float column does.
#[model(table_name = "overloaded_types")]
pub struct ViUnoverloaded {
    pub id: Id<ViUnoverloaded>,
    pub overloaded_float: Option<Attr<FloatAttr>>,
    pub overloaded_string_with_limit: Option<String>,
    #[column(initial = original_default)]
    pub string_with_default: Option<String>,
}

/// `Class.new(UnoverloadedType) { attribute :overloaded_string_with_limit, default: "the overloaded default" }`:
/// a new default, the column's own type.
#[model(table_name = "overloaded_types")]
pub struct ViWithDefault {
    pub id: Id<ViWithDefault>,
    #[column(initial = overloaded_default)]
    pub overloaded_string_with_limit: Option<String>,
}

/// `Class.new(OverloadedType) { attribute :overloaded_float, default: "123" }`: the integer type
/// stays, the default is cast through it.
#[model(table_name = "overloaded_types")]
pub struct ViChildDefault {
    pub id: Id<ViChildDefault>,
    #[column(initial = one_two_three)]
    pub overloaded_float: Option<Attr<IntegerAttr<f64>>>,
    #[transient(decimal)]
    #[column(initial = decimal_one_two_three)]
    pub non_existent_decimal: Option<Decimal>,
}

/// Like `Class.new(OverloadedType) { attribute :non_existent_string_with_default, :string, default:
/// "nonexistent" }`: a virtual attribute with a default beside the real columns, which must not
/// reach the INSERT. The virtual attribute is a decimal here (`#[transient]` has no string form);
/// the Rails test's point, a defaulted attribute with no column, is the same.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "overloaded_types")]
pub struct ViExtraTransient {
    pub id: Id<ViExtraTransient>,
    #[column(initial = overloaded_default)]
    pub string_with_default: Option<String>,
    #[transient(decimal)]
    #[column(initial = decimal_one_two_three)]
    pub non_existent_decimal: Option<Decimal>,
}

/// `attribute :starts_at, :datetime, precision: 3, limit: 2, scale: 1, default: -> { Time.now.utc }`.
#[model(table_name = "overloaded_types")]
pub struct ViStartsAt {
    pub id: Id<ViStartsAt>,
    #[column(initial = now_time)]
    pub starts_at: Option<Attr<DateTimeAttr<3, 2, 1>>>,
}

/// A custom type: `cast` always answers `"from user"`; a default is cast, never read back.
pub struct FromUserAttr;

impl AttributeType for FromUserAttr {
    type Value = String;
    type Db = String;
    fn cast(_: AttributeInput) -> loco_orm::Result<Option<String>> {
        Ok(Some("from user".to_owned()))
    }
    fn deserialize(db: String) -> String {
        db
    }
    fn serialize(value: &String) -> String {
        value.clone()
    }
}

#[must_use]
#[allow(
    clippy::missing_panics_doc,
    reason = "test-port helper that panics on a failed setup step by design; ports document the Rails row, not a # Panics contract"
)]
pub fn wibble_default() -> Attr<FromUserAttr> {
    Attr::cast("default").expect("cast").expect("not nil")
}

/// `attribute :wibble, custom_type.new, default: "default"`.
#[model(table_name = "overloaded_types")]
pub struct ViWibble {
    pub id: Id<ViWibble>,
    #[column(initial = wibble_default)]
    pub inferred_string: Option<Attr<FromUserAttr>>,
}

macro_rules! counter_model {
    ($model:ident, $function:ident, $counter:ident) => {
        static $counter: AtomicI64 = AtomicI64::new(0);

        /// `-> { @@counter += 1 }`.
        #[must_use]
        pub fn $function() -> Attr<IntegerAttr<f64>> {
            Attr($counter.fetch_add(1, Ordering::SeqCst) + 1)
        }

        /// `attribute :counter, :integer, default: -> { @@counter += 1 }`.
        #[model(table_name = "overloaded_types")]
        pub struct $model {
            pub id: Id<$model>,
            #[column(initial = $function)]
            pub overloaded_float: Option<Attr<IntegerAttr<f64>>>,
        }
    };
}
counter_model!(ViCounterA, next_a, COUNTER_A);
counter_model!(ViCounterB, next_b, COUNTER_B);
counter_model!(ViCounterC, next_c, COUNTER_C);

/// `assert_equal <a type object>, ..`: Ruby type objects the oracle records as opaque.
pub struct OpaqueType(pub &'static str);

impl crate::ser::Ser for OpaqueType {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": self.0 })
    }
}

/// Rails' `Time` class as the oracle records `assert_instance_of Time, value`: only a datetime
/// value stands for it, so a missing value serializes as null and fails the row.
pub struct TimeClass;

impl TimeClass {
    #[must_use]
    pub const fn of(_value: NaiveDateTime) -> Self {
        Self
    }
}

impl crate::ser::Ser for TimeClass {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": "Time" })
    }
}
