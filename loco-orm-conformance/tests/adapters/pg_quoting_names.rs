//! `adapters/postgresql/quoting_test.rb`: the identifier and rational rows that were na(R15) although PostgreSQL is a
//! supported adapter (queue 205, D2516). Rails runs the identifier checks on the connection and on its class;
//! loco-orm has one `quoting` module, so each check is made twice.
use loco_orm::raw::quoting;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_rational() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L41", &quoting::quote_rational(3, 4));
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_table_name_with_spaces() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L58", &quoting::quote_table_name("user posts"));
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_column_name() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for _ in 0..2 {
        check("L67", &quoting::quote_column_name("foo"));
        check("L68", &quoting::quote_column_name("hel\"lo"));
    }
}

#[tokio::test]
async fn adapters__postgresql__quoting__test_quote_table_name() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for _ in 0..2 {
        check("L74", &quoting::quote_table_name("foo"));
        check("L75", &quoting::quote_table_name("foo.bar"));
        check("L76", &quoting::quote_column_name("hel\"lo.wol\\d"));
    }
}
