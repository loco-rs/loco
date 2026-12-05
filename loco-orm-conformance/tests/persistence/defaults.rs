//! `defaults_test.rb`, the schema-reflection rows (D120).
//!
//! Rails reads a column default from the schema and gives `Model.new` that value. loco-orm's
//! row types have no schema-derived default (the database applies it on insert, §3), so
//! `DefaultNumber.new.negative_integer` is the column's reflected default (`db.schema()`), cast by
//! the column's type. The binary-default rows and the YAML-serialized `multiline_default` have no
//! counterpart (gaps).
use loco_orm::reflect::Reflect;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

/// The reflected default of `table.column`, as text.
async fn default_of(m: &Mig, table: &str, column: &str) -> Option<String> {
    m.db()
        .schema()
        .column(table, column)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .and_then(|c| c.default_text().map(str::to_owned))
}

#[tokio::test]
async fn defaults__test_nil_defaults_for_not_null_columns() {
    let cx = Cx::new(&["entrants"]).await;
    let tx = cx.tx().await;
    for name in ["id", "name", "course_id"] {
        let col = tx
            .schema()
            .column("entrants", name)
            .await
            .unwrap_or_else(|e| panic!("column: {e}"));
        check("L12", &col.as_ref().map(|c| c.null));
        check("L13", &col.and_then(|c| c.default_text().map(str::to_owned)));
    }
}

#[tokio::test]
async fn defaults__test_multiline_default_text() {
    if known_gap(Dialect::Sqlite, "serialized-attribute") {
        return;
    }
    if known_gap(Dialect::Postgres, "serialized-attribute") {
        return;
    }
}

async fn numbers() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("default_numbers", |t| {
            t.id();
            t.integer("positive_integer").null().default(7);
            t.integer("negative_integer").null().default(-5);
            t.decimal("decimal_number", 5, 2).null().default("2.78");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m
}

#[tokio::test]
async fn defaults__test_default_negative_integer() {
    let m = numbers().await;
    let text = default_of(&m, "default_numbers", "negative_integer").await;
    check("L50", &text.as_deref().and_then(|t| t.parse::<i32>().ok()));
    check("L51", &text);
}

#[tokio::test]
async fn defaults__test_default_decimal_number() {
    let m = numbers().await;
    let text = default_of(&m, "default_numbers", "decimal_number").await;
    check("L56", &text.as_deref().and_then(|t| t.parse::<Decimal>().ok()));
    check("L57", &text);
}

async fn strings() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("default_strings", |t| {
            t.id();
            t.string("string_col").null().default("Smith");
            t.string("string_col_with_quotes").null().default("O'Connor");
        });
        s.create_table("default_texts", |t| {
            t.id();
            t.text("text_col").null().default("Smith");
            t.text("text_col_with_quotes").null().default("O'Connor");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m
}

#[tokio::test]
async fn defaults__test_default_strings() {
    let m = strings().await;
    check("L74", &default_of(&m, "default_strings", "string_col").await);
}

#[tokio::test]
async fn defaults__test_default_strings_containing_single_quotes() {
    let m = strings().await;
    check("L78", &default_of(&m, "default_strings", "string_col_with_quotes").await);
}

#[tokio::test]
async fn defaults__test_default_texts() {
    let m = strings().await;
    check("L133", &default_of(&m, "default_texts", "text_col").await);
}

#[tokio::test]
async fn defaults__test_default_texts_containing_single_quotes() {
    let m = strings().await;
    check("L137", &default_of(&m, "default_texts", "text_col_with_quotes").await);
}

#[tokio::test]
async fn defaults__test_default_binary_string() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "binary-default-reflection") {
        return;
    }
    if known_gap(Dialect::Postgres, "binary-default-reflection") {
        return;
    }
}

#[tokio::test]
async fn defaults__test_default_varbinary_string_that_looks_like_hex() {
    if known_gap(Dialect::Sqlite, "binary-default-reflection") {
        return;
    }
    if known_gap(Dialect::Postgres, "binary-default-reflection") {
        return;
    }
}
