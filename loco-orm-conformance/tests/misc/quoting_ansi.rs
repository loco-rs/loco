//! `quoting_test.rb`: the boolean rows of the abstract `Quoting` module (`spec-gap:12.35`, queue 205, D2517). The abstract
//! quoter writes ANSI literals (`TRUE`, `FALSE`), and so does `quoting::quote` for the dialect of the run, SQLite included.
//! The string rows that double a backslash go through the abstract quoter (`misc/quoting.rs`).
use loco_orm::raw::quoting;
use loco_orm::types::Bind;
use loco_orm_conformance::prelude::*;

fn boolean(cx: &Cx, value: bool) -> String {
    quoting::quote(&Bind::Bool(value), cx.db().dialect()).unwrap()
}

#[tokio::test]
async fn quoting__test_quoted_true() {
    let cx = Cx::new(&[]).await;
    check("L19", &boolean(&cx, true));
}

#[tokio::test]
async fn quoting__test_quoted_false() {
    let cx = Cx::new(&[]).await;
    check("L23", &boolean(&cx, false));
}

#[tokio::test]
async fn quoting__test_quote_true() {
    let cx = Cx::new(&[]).await;
    check("L142", &boolean(&cx, true));
}

#[tokio::test]
async fn quoting__test_quote_false() {
    let cx = Cx::new(&[]).await;
    check("L146", &boolean(&cx, false));
}
