//! `adapters/sqlite3/collation_test.rb` (`collation`): column collations read back from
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
        s.create_table("collation_table_sqlite3", |t| {
            t.id();
            t.string("string_nocase")
                .null()
                .collation(Collation::Named("NOCASE".into()));
            t.text("text_rtrim")
                .null()
                .collation(Collation::Named("RTRIM".into()));
            t.decimal("decimal_col", 6, 2).null();
            t.string("string_after_decimal_nocase")
                .null()
                .collation(Collation::Named("NOCASE".into()));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `@connection.columns(:collation_table_sqlite3).find { |c| c.name == name }`.
async fn column(m: &Mig, name: &str) -> DbColumn {
    m.db()
        .schema()
        .column("collation_table_sqlite3", name)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .unwrap_or_else(|| panic!("no column {name}"))
}

#[tokio::test]
async fn adapters__sqlite3__collation__test_string_column_with_collation() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let c = column(&m, "string_nocase").await;
    check("L27", &Sym::new(rails_type(c.ty)));
    check("L28", &c.collation);
    let c = column(&m, "string_after_decimal_nocase").await;
    check("L32", &Sym::new(rails_type(c.ty)));
    check("L33", &c.collation);
}

#[tokio::test]
async fn adapters__sqlite3__collation__test_text_column_with_collation() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let c = column(&m, "text_rtrim").await;
    check("L38", &Sym::new(rails_type(c.ty)));
    check("L39", &c.collation);
}

#[tokio::test]
async fn adapters__sqlite3__collation__test_add_column_with_collation() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.add_column("collation_table_sqlite3", "title", |c| {
            c.string()
                .null()
                .collation(Collation::Named("RTRIM".into()));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let c = column(&m, "title").await;
    check("L46", &Sym::new(rails_type(c.ty)));
    check("L47", &c.collation);
}

#[tokio::test]
async fn adapters__sqlite3__collation__test_change_column_with_collation() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.add_column("collation_table_sqlite3", "description", |c| {
            c.string().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| {
        s.change_column("collation_table_sqlite3", "description", |c| {
            c.text().null().collation(Collation::Named("RTRIM".into()));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let c = column(&m, "description").await;
    check("L55", &Sym::new(rails_type(c.ty)));
    check("L56", &c.collation);
}

#[tokio::test]
async fn adapters__sqlite3__collation__test_schema_dump_includes_collation() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let out = m
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["collation_table_sqlite3"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    loco_orm_conformance::oracle::check_match(
        "L61",
        &out,
        r#"t\.string\("string_nocase"\)\.collation\(Collation::NoCase\)\.null\(\);$"#,
    );
    loco_orm_conformance::oracle::check_match(
        "L62",
        &out,
        r#"t\.text\("text_rtrim"\)\.collation\(Collation::Named\("RTRIM"\.into\(\)\)\)\.null\(\);$"#,
    );
}
