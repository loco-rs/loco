//! Unit XN (D3302): models of the R04 rows (assignment casts). `foos(happened_at)` of
//! `date_time_precision_test.rb`'s `test_writing_*` rows.
#![allow(missing_docs)]

use loco_orm::prelude::*;

#[model(table_name = "foos")]
pub struct XnFoo {
    pub id: Id<XnFoo>,
    pub happened_at: Option<NaiveDateTime>,
}
crate::ser_model!(XnFoo);

/// `unscaled_bank_balance` (precision 10), `equal_to: 10_000_000.12`.
#[model(table_name = "numeric_data")]
pub struct XnPrecision10 {
    pub id: Id<XnPrecision10>,
    #[transient(decimal(precision = 10))]
    #[validate(numericality(equal_to = 10_000_000.12))]
    pub unscaled_bank_balance: Decimal,
}

/// `decimal_number_big_precision` (precision 20), `equal_to: 10_000_000.3`.
#[model(table_name = "numeric_data")]
pub struct XnPrecision20 {
    pub id: Id<XnPrecision20>,
    #[transient(decimal(precision = 20))]
    #[validate(numericality(equal_to = 10_000_000.3))]
    pub decimal_number_big_precision: Decimal,
}

/// `bank_balance` (precision 10, scale 2), `greater_than: 10`.
#[model(table_name = "numeric_data")]
pub struct XnScale2 {
    pub id: Id<XnScale2>,
    #[transient(decimal(precision = 10, scale = 2))]
    #[validate(numericality(greater_than = 10))]
    pub bank_balance: Decimal,
}

/// `1_000_000_000.123454`. The raw value is a float, which Rails reads at 15 significant digits;
/// `digits = 15` is that rounding for a `Decimal` field.
fn bound() -> Decimal {
    Decimal::new(1_000_000_000_123_454, 6)
}

/// `decimal_number` (no precision), `equal_to: 1_000_000_000.123454`.
#[model(table_name = "numeric_data")]
pub struct XnNoPrecision {
    pub id: Id<XnNoPrecision>,
    #[transient(decimal)]
    #[validate(range(min = bound(), max = bound(), digits = 15))]
    pub decimal_number: Decimal,
}

/// `bank_balance`, `greater_than: 0, allow_nil: true`.
#[model(table_name = "numeric_data")]
pub struct XnAllowNil {
    pub id: Id<XnAllowNil>,
    #[column(decimal(10, 2))]
    #[validate(numericality(greater_than = 0, allow_nil))]
    pub bank_balance: Option<Decimal>,
}

/// `attribute :wibble, :decimal, scale: 2, precision: 9`, `greater_than_or_equal_to: 97.18`
/// (`validations_test.rb`, `test_numericality_validation_checks_against_raw_value`).
#[model(table_name = "topics")]
pub struct XnWibble {
    pub id: Id<XnWibble>,
    #[transient(decimal(precision = 9, scale = 2))]
    #[validate(numericality(greater_than_or_equal_to = Decimal::new(9718, 2)))]
    pub wibble: Decimal,
}

/// `foos(happened_at)` as a `timestamptz` (PostgreSQL `datetime_type = :timestamptz`).
#[model(table_name = "foos")]
pub struct XnFooTz {
    pub id: Id<XnFooTz>,
    pub happened_at: Option<chrono::DateTime<chrono::Utc>>,
}
crate::ser_model!(XnFooTz);

/// `has_many :books, dependent: :destroy_async, ensuring_owner_was: :destroyed?`
/// (`has_many_associations_test.rb`, `test_key_ensuring_owner_was_is_valid_when_dependent_option_is_destroy_async`).
#[model(table_name = "authors")]
#[has_many(books: XnBook, foreign_key = author_id, dependent = destroy_async, ensuring_owner_was = loco_orm::destroyed)]
pub struct XnShelf {
    pub id: Id<XnShelf>,
    pub name: Option<String>,
}

#[model(table_name = "books")]
pub struct XnBook {
    pub id: Id<XnBook, i32>,
    pub author_id: Option<Id<XnShelf>>,
}
