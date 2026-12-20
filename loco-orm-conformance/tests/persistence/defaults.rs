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
        check(
            "L13",
            &col.and_then(|c| c.default_text().map(str::to_owned)),
        );
    }
}

#[tokio::test]
async fn defaults__test_multiline_default_text() {
    // `multiline_default` is a plain text column whose default holds two newlines (the YAML
    // `[]` of a Ruby serialized column); here it is read as the text it is.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let default = tx
        .schema()
        .column("defaults", "multiline_default")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .and_then(|c| c.default_text().map(str::to_owned));
    // Older PostgreSQL printed the newlines as `\012`.
    check(
        "L21",
        &(default.as_deref() == Some("--- []\n\n")
            || default.as_deref() == Some("--- []\\012\\012")),
    );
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
async fn defaults__test_default_positive_integer() {
    let m = numbers().await;
    let text = default_of(&m, "default_numbers", "positive_integer").await;
    check("L44", &text.as_deref().and_then(|t| t.parse::<i32>().ok()));
    check("L45", &text);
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
    check(
        "L56",
        &text.as_deref().and_then(|t| t.parse::<Decimal>().ok()),
    );
    check("L57", &text);
}

async fn strings() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("default_strings", |t| {
            t.id();
            t.string("string_col").null().default("Smith");
            t.string("string_col_with_quotes")
                .null()
                .default("O'Connor");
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
    check(
        "L74",
        &default_of(&m, "default_strings", "string_col").await,
    );
}

#[tokio::test]
async fn defaults__test_default_strings_containing_single_quotes() {
    let m = strings().await;
    check(
        "L78",
        &default_of(&m, "default_strings", "string_col_with_quotes").await,
    );
}

#[tokio::test]
async fn defaults__test_default_texts() {
    let m = strings().await;
    check("L133", &default_of(&m, "default_texts", "text_col").await);
}

#[tokio::test]
async fn defaults__test_default_texts_containing_single_quotes() {
    let m = strings().await;
    check(
        "L137",
        &default_of(&m, "default_texts", "text_col_with_quotes").await,
    );
}

/// `default_binaries` with a `varbinary_col` and a hex-looking one, as Rails creates it
/// (`default:` on a binary column is printed in hex by the database).
async fn binaries() -> Mig {
    let m = Mig::new().await;
    let ddl = match Dialect::current() {
        Dialect::Postgres => {
            "CREATE TABLE default_binaries (id bigserial primary key, \
             varbinary_col bytea DEFAULT '\\x76617262696e6172795f64656661756c74' NOT NULL, \
             varbinary_col_hex_looking bytea DEFAULT '\\x30784445414442454546' NOT NULL)"
        }
        Dialect::Sqlite => {
            "CREATE TABLE default_binaries (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, \
             varbinary_col blob(64) DEFAULT x'76617262696e6172795f64656661756c74' NOT NULL, \
             varbinary_col_hex_looking blob(64) DEFAULT x'30784445414442454546' NOT NULL)"
        }
    };
    m.execute(ddl)
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
    m
}

#[tokio::test]
async fn defaults__test_default_varbinary_string() {
    let m = binaries().await;
    check(
        "L100",
        &default_of(&m, "default_binaries", "varbinary_col").await,
    );
}

#[tokio::test]
async fn defaults__test_default_varbinary_string_that_looks_like_hex() {
    let m = binaries().await;
    check(
        "L110",
        &default_of(&m, "default_binaries", "varbinary_col_hex_looking").await,
    );
}

// ---- the schema dump of default expressions (D229) --------------------------------------

/// `dump_table_schema("defaults")`.
async fn dump_defaults(cx: &Cx) -> String {
    cx.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["defaults"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn defaults__test_schema_dump_includes_default_expression() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_defaults(&cx).await;
    check_match(
        "L153",
        &out,
        r#"t\.date\("modified_date"\)[^;\n]*\.default_sql\("CURRENT_DATE"\);"#,
    );
    check_match(
        "L154",
        &out,
        r#"t\.datetime\("modified_time"\)(?:\.precision\(6\))?[^;\n]*\.default_sql\("CURRENT_TIMESTAMP"\);"#,
    );
    check_match(
        "L155",
        &out,
        r#"t\.datetime\("modified_time_without_precision"\)[^;\n]*\.default_sql\("CURRENT_TIMESTAMP"\);"#,
    );
    check_match(
        "L156",
        &out,
        r#"t\.datetime\("modified_time_with_precision_0"\)\.precision\(0\)[^;\n]*\.default_sql\("CURRENT_TIMESTAMP"\);"#,
    );
    check_match(
        "L163",
        &out,
        r#"t\.date\("modified_date_function"\)[^;\n]*\.default_sql\("now\(\)"\);"#,
    );
    check_match(
        "L164",
        &out,
        r#"t\.datetime\("modified_time_function"\)[^;\n]*\.default_sql\("now\(\)"\);"#,
    );
}

#[tokio::test]
async fn defaults__test_schema_dump_includes_default_expression_3() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_defaults(&cx).await;
    check_match(
        "L313",
        &out,
        r#"t\.date\("modified_date"\)[^;\n]*\.default_sql\("CURRENT_DATE"\);"#,
    );
    check_match(
        "L314",
        &out,
        r#"t\.datetime\("modified_time"\)[^;\n]*\.default_sql\("CURRENT_TIMESTAMP"\);"#,
    );
    check_match(
        "L315",
        &out,
        r#"t\.datetime\("modified_time_without_precision"\)[^;\n]*\.default_sql\("CURRENT_TIMESTAMP"\);"#,
    );
    check_match(
        "L316",
        &out,
        r#"t\.datetime\("modified_time_with_precision_0"\)\.precision\(0\)[^;\n]*\.default_sql\("CURRENT_TIMESTAMP"\);"#,
    );
    check_match(
        "L317",
        &out,
        r#"t\.integer\("random_number"\)[^;\n]*\.default_sql\("ABS\(RANDOM\(\)\)"\);"#,
    );
}
