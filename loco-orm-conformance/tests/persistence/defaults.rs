//! `defaults_test.rb`, the schema-reflection rows (D120).
//!
//! `DefaultNumber.new.negative_integer` is a new record with the column defaults filled in (`.unsaved(&db)`);
//! `_before_type_cast` is the default as the schema holds it, read by reflection.
use loco_orm::reflect::Reflect;
use loco_orm::write::Unsaved;
use loco_orm::{Model as _, NewRow as _};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[model]
pub struct DefaultNumber {
    pub id: Id<DefaultNumber>,
    pub positive_integer: Option<i32>,
    pub negative_integer: Option<i32>,
    pub decimal_number: Option<Decimal>,
}

#[model]
pub struct DefaultString {
    pub id: Id<DefaultString>,
    pub string_col: Option<String>,
    pub string_col_with_quotes: Option<String>,
}

#[model]
pub struct DefaultText {
    pub id: Id<DefaultText>,
    pub text_col: Option<String>,
    pub text_col_with_quotes: Option<String>,
}

#[model]
pub struct DefaultBinary {
    pub id: Id<DefaultBinary>,
    pub varbinary_col: Vec<u8>,
    pub varbinary_col_hex_looking: Vec<u8>,
}

/// `Default`, with the one column this file reads.
#[model(table_name = "defaults")]
pub struct MultilineDefault {
    pub id: Id<MultilineDefault>,
    pub multiline_default: Option<String>,
}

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
    let record = MultilineDefault::new()
        .unsaved(&tx)
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    let same = record.get(MultilineDefault::multiline_default) == default;
    // Older PostgreSQL printed the newlines as `\012`.
    check(
        "L21",
        &(same
            && (default.as_deref() == Some("--- []\n\n")
                || default.as_deref() == Some("--- []\\012\\012"))),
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
    let new = DefaultNumber::new()
        .unsaved(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    check("L44", &new.get(DefaultNumber::positive_integer));
    check(
        "L45",
        &default_of(&m, "default_numbers", "positive_integer").await,
    );
}

#[tokio::test]
async fn defaults__test_default_negative_integer() {
    let m = numbers().await;
    let new = DefaultNumber::new()
        .unsaved(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    check("L50", &new.get(DefaultNumber::negative_integer));
    check(
        "L51",
        &default_of(&m, "default_numbers", "negative_integer").await,
    );
}

#[tokio::test]
async fn defaults__test_default_decimal_number() {
    let m = numbers().await;
    let new = DefaultNumber::new()
        .unsaved(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    check("L56", &new.get(DefaultNumber::decimal_number));
    check(
        "L57",
        &default_of(&m, "default_numbers", "decimal_number").await,
    );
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
    let new = DefaultString::new()
        .unsaved(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    check("L74", &new.get(DefaultString::string_col));
}

#[tokio::test]
async fn defaults__test_default_strings_containing_single_quotes() {
    let m = strings().await;
    let new = DefaultString::new()
        .unsaved(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    check("L78", &new.get(DefaultString::string_col_with_quotes));
}

#[tokio::test]
async fn defaults__test_default_texts() {
    let m = strings().await;
    let new = DefaultText::new()
        .unsaved(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    check("L133", &new.get(DefaultText::text_col));
}

#[tokio::test]
async fn defaults__test_default_texts_containing_single_quotes() {
    let m = strings().await;
    let new = DefaultText::new()
        .unsaved(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    check("L137", &new.get(DefaultText::text_col_with_quotes));
}

/// `.unsaved` leaves a binary column with a default empty.
fn no_binary_defaults() -> bool {
    let missing = |dialect| known_gap(dialect, "unsaved-binary-default");
    missing(Dialect::Sqlite) || missing(Dialect::Postgres)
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
    if no_binary_defaults() {
        return;
    }
    let m = binaries().await;
    let new = DefaultBinary::new()
        .unsaved(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    let bytes = new.get(DefaultBinary::varbinary_col);
    check("L100", &bytes.map(|b| String::from_utf8(b).unwrap()));
}

#[tokio::test]
async fn defaults__test_default_varbinary_string_that_looks_like_hex() {
    if no_binary_defaults() {
        return;
    }
    let m = binaries().await;
    let new = DefaultBinary::new()
        .unsaved(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    let bytes = new.get(DefaultBinary::varbinary_col_hex_looking);
    check("L110", &bytes.map(|b| String::from_utf8(b).unwrap()));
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
        r#"t\.datetime\("modified_time"\)(?:\.null\(\))?\.default_sql\("CURRENT_TIMESTAMP"\);"#,
    );
    check_match(
        "L155",
        &out,
        r#"t\.datetime\("modified_time_without_precision"\)\.precision\(None\)(?:\.null\(\))?\.default_sql\("CURRENT_TIMESTAMP"\);"#,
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
        r#"t\.datetime\("modified_time"\)(?:\.null\(\))?\.default_sql\("CURRENT_TIMESTAMP"\);"#,
    );
    check_match(
        "L315",
        &out,
        r#"t\.datetime\("modified_time_without_precision"\)\.precision\(None\)(?:\.null\(\))?\.default_sql\("CURRENT_TIMESTAMP"\);"#,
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
