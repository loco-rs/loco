//! `adapters/postgresql/collation_test.rb` (`collation`): column collations read back from
//! the database. The schema-dump row is ported with the dumper's.
use loco_orm::migrate::Collation;
use loco_orm::reflect::{DbColumn, Reflect};
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

/// `setup`.
async fn with_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("postgresql_collations", |t| {
            t.id();
            t.string("string_c")
                .null()
                .collation(Collation::Named("C".into()));
            t.text("text_posix")
                .null()
                .collation(Collation::Named("POSIX".into()));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `@connection.columns(:postgresql_collations).find { |c| c.name == name }`.
async fn column(m: &Mig, name: &str) -> DbColumn {
    m.db()
        .schema()
        .column("postgresql_collations", name)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .unwrap_or_else(|| panic!("no column {name}"))
}

#[tokio::test]
async fn adapters__postgresql__collation__test_string_column_with_collation() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let c = column(&m, "string_c").await;
    check("L23", &Sym::new(rails_type(c.ty)));
    check("L24", &c.collation);
}

#[tokio::test]
async fn adapters__postgresql__collation__test_text_column_with_collation() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let c = column(&m, "text_posix").await;
    check("L29", &Sym::new(rails_type(c.ty)));
    check("L30", &c.collation);
}

#[tokio::test]
async fn adapters__postgresql__collation__test_add_column_with_collation() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.add_column("postgresql_collations", "title", |c| {
            c.string().null().collation(Collation::Named("C".into()));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let c = column(&m, "title").await;
    check("L37", &Sym::new(rails_type(c.ty)));
    check("L38", &c.collation);
}

#[tokio::test]
async fn adapters__postgresql__collation__test_change_column_with_collation() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.add_column("postgresql_collations", "description", |c| {
            c.string().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| {
        s.change_column("postgresql_collations", "description", |c| {
            c.text().null().collation(Collation::Named("POSIX".into()));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let c = column(&m, "description").await;
    check("L46", &Sym::new(rails_type(c.ty)));
    check("L47", &c.collation);
}
