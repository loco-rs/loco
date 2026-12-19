//! `quoting_test.rb`: the boolean rows of the abstract `Quoting` module (`spec-gap:12.35`, queue 205, D2517). The abstract
//! quoter writes ANSI literals (`TRUE`, `FALSE`); loco-orm's `quoting::quote` for PostgreSQL does the same, and it is a
//! pure function of the dialect, so the check does not depend on the database the run is on. The string rows that
//! double a backslash stay na: that is the abstract module's own escaping, which no loco-orm dialect shares.
use loco_orm::raw::quoting;
use loco_orm::types::Bind;
use loco_orm::Dialect;
use loco_orm_conformance::prelude::*;

fn ansi(value: bool) -> String {
    quoting::quote(&Bind::Bool(value), Dialect::Postgres).unwrap()
}

#[tokio::test]
async fn quoting__test_quoted_true() {
    let _cx = Cx::new(&[]).await;
    check("L19", &ansi(true));
}

#[tokio::test]
async fn quoting__test_quoted_false() {
    let _cx = Cx::new(&[]).await;
    check("L23", &ansi(false));
}

#[tokio::test]
async fn quoting__test_quote_true() {
    let _cx = Cx::new(&[]).await;
    check("L142", &ansi(true));
}

#[tokio::test]
async fn quoting__test_quote_false() {
    let _cx = Cx::new(&[]).await;
    check("L146", &ansi(false));
}
