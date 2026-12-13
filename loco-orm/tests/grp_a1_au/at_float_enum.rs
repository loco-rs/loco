//! `#[db_enum(float)]` (unit AT, D322): a unit enum stored in a float column, each variant naming
//! its stored value with `#[stored(0.5)]`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use loco_orm::prelude::*;
use loco_orm::types::{Bind, DbFloatEnum, LogicalType, SqlType};

#[db_enum(float)]
pub enum Rating {
    #[stored(0.0)]
    Low,
    #[stored(0.5)]
    Medium,
    #[stored(-1.0)]
    Below,
}

#[test]
fn a_variant_is_its_stored_float() {
    assert_eq!(Rating::VALUES, &[0.0, 0.5, -1.0]);
    assert_eq!(Rating::Medium.as_float(), 0.5);
    assert_eq!(Rating::Below.as_float(), -1.0);
}

#[test]
fn a_float_reads_back_as_the_variant_that_stores_it() {
    assert_eq!(Rating::from_float(0.5), Some(Rating::Medium));
    assert_eq!(Rating::from_float(-1.0), Some(Rating::Below));
    assert_eq!(Rating::from_float(0.25), None);
}

#[test]
fn it_binds_as_a_double() {
    assert!(matches!(SqlType::to_bind(&Rating::Medium), Bind::F64(v) if v == 0.5));
    assert_eq!(<Rating as SqlType>::LOGICAL, LogicalType::Double);
}
