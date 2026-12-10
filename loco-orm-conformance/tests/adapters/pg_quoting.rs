//! `adapters/postgresql/quoting_test.rb`, the ten rows without another status (D3005): `type_cast`
//! keeps bool, `quote` of a non-finite float, an integer, a decimal and a string, and the
//! 64-bit integer limit.
use loco_orm::raw::quoting;
use loco_orm::types::Bind;
use loco_orm::{Decimal, Dialect};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

const PG: Dialect = Dialect::Postgres;

fn bool_of(b: &Bind) -> bool {
    match b {
        Bind::Bool(v) => *v,
        other => panic!("not a bool: {other:?}"),
    }
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_type_cast_true() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L15", &bool_of(&quoting::type_cast(Bind::Bool(true), PG)));
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_type_cast_false() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L19", &bool_of(&quoting::type_cast(Bind::Bool(false), PG)));
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_float_nan() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L24", &quoting::quote(&Bind::F64(f64::NAN), PG).unwrap());
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_float_infinity() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L29",
        &quoting::quote(&Bind::F64(f64::INFINITY), PG).unwrap(),
    );
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_integer() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L33", &quoting::quote(&Bind::I64(42), PG).unwrap());
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_big_decimal() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L37",
        &quoting::quote(&Bind::Decimal(Decimal::new(42, 1)), PG).unwrap(),
    );
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_string() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L62", &quoting::quote_string("'"));
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_raise_when_int_is_wider_than_64bit() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check_err(
        "L82",
        &quoting::quote_integer(i128::from(i64::MAX) + 1, PG, true),
    );
    check_err(
        "L87",
        &quoting::quote_integer(i128::from(i64::MIN) - 1, PG, true),
    );
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_do_not_raise_when_int_is_not_wider_than_64bit() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L94",
        &quoting::quote_integer(i128::from(i64::MAX), PG, true).unwrap(),
    );
    check(
        "L97",
        &quoting::quote_integer(i128::from(i64::MIN), PG, true).unwrap(),
    );
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_do_not_raise_when_raise_int_wider_than_64bit_is_false()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L103",
        &quoting::quote_integer(i128::from(i64::MAX) + 1, PG, false).unwrap(),
    );
}

/// `quote(Rational(3, 4))` is `3/4`.
#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_rational() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L41", &quoting::quote_rational(3, 4));
}
