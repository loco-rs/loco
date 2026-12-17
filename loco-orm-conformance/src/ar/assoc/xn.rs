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

fn d(unscaled: i64, scale: u32) -> Decimal {
    Decimal::new(unscaled, scale)
}
fn above_ten(v: &Decimal) -> std::result::Result<(), String> {
    if *v > Decimal::TEN {
        Ok(())
    } else {
        Err("must be greater than 10".into())
    }
}
fn above_zero(v: &Decimal) -> std::result::Result<(), String> {
    if *v > Decimal::ZERO {
        Ok(())
    } else {
        Err("must be greater than 0".into())
    }
}

/// `unscaled_bank_balance` (precision 10), `equal_to: 10_000_000.12`.
#[model(table_name = "numeric_data")]
pub struct XnPrecision10 {
    pub id: Id<XnPrecision10>,
    #[transient(decimal(precision = 10))]
    #[validate(range(min = d(1_000_000_012, 2), max = d(1_000_000_012, 2), digits = 10))]
    pub unscaled_bank_balance: Decimal,
}

/// `decimal_number_big_precision` (precision 20), `equal_to: 10_000_000.3`.
#[model(table_name = "numeric_data")]
pub struct XnPrecision20 {
    pub id: Id<XnPrecision20>,
    #[transient(decimal(precision = 20))]
    #[validate(range(min = d(100_000_003, 1), max = d(100_000_003, 1), digits = 20))]
    pub decimal_number_big_precision: Decimal,
}

/// `bank_balance` (precision 10, scale 2), `greater_than: 10`.
#[model(table_name = "numeric_data")]
pub struct XnScale2 {
    pub id: Id<XnScale2>,
    #[transient(decimal(precision = 10, scale = 2))]
    #[validate(custom = above_ten)]
    pub bank_balance: Decimal,
}

/// `decimal_number` (no precision), `equal_to: 1_000_000_000.123454`.
#[model(table_name = "numeric_data")]
pub struct XnNoPrecision {
    pub id: Id<XnNoPrecision>,
    #[transient(decimal)]
    #[validate(range(min = d(1_000_000_000_123_454, 6), max = d(1_000_000_000_123_454, 6), digits = 15))]
    pub decimal_number: Decimal,
}

/// `bank_balance`, `greater_than: 0, allow_nil: true`.
#[model(table_name = "numeric_data")]
pub struct XnAllowNil {
    pub id: Id<XnAllowNil>,
    #[column(decimal(10, 2))]
    #[validate(custom = above_zero)]
    pub bank_balance: Option<Decimal>,
}

fn at_least_97_18(v: &Decimal) -> std::result::Result<(), String> {
    if *v >= Decimal::new(9718, 2) {
        Ok(())
    } else {
        Err("must be greater than or equal to 97.18".into())
    }
}

/// `attribute :wibble, :decimal, scale: 2, precision: 9`, `greater_than_or_equal_to: 97.18`
/// (`validations_test.rb`, `test_numericality_validation_checks_against_raw_value`).
#[model(table_name = "topics")]
pub struct XnWibble {
    pub id: Id<XnWibble>,
    #[transient(decimal(precision = 9, scale = 2))]
    #[validate(custom = at_least_97_18)]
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
