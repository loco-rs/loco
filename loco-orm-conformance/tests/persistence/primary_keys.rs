//! `primary_keys_test.rb`, the schema-reflection rows (D120): `Model.primary_key` is
//! `db.schema().primary_key(table)`, `connection.primary_keys(table)` the same call. Reconfiguring
//! a model's key at runtime and the schema-cache query count have no counterpart (gaps).
use loco_orm::reflect::{DbColumnType, Reflect};
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

async fn composite() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("uber_barcodes", |t| {
            t.string("region");
            t.integer("code");
            t.primary_key(["region", "code"]);
        });
        s.create_table("barcodes_reverse", |t| {
            t.string("region");
            t.integer("code");
            t.primary_key(["code", "region"]);
        });
        s.create_table("travels", |t| {
            t.string("from");
            t.string("to");
            t.primary_key(["from", "to"]);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

async fn key(m: &Mig, table: &str) -> Vec<String> {
    m.db().schema().primary_key(table).await.unwrap_or_default()
}

#[tokio::test]
async fn primary_keys__test_composite_primary_key() {
    let m = composite().await;
    check("L405", &key(&m, "uber_barcodes").await);
}

#[tokio::test]
async fn primary_keys__test_composite_primary_key_with_reserved_words() {
    let m = composite().await;
    check("L409", &key(&m, "travels").await);
}

#[tokio::test]
async fn primary_keys__test_composite_primary_key_out_of_order() {
    let m = composite().await;
    check("L413", &key(&m, "barcodes_reverse").await);
}

#[tokio::test]
async fn primary_keys__test_derives_composite_primary_key() {
    let m = composite().await;
    check("L482", &key(&m, "uber_barcodes").await);
}

#[tokio::test]
async fn primary_keys__test_model_with_a_composite_primary_key() {
    // The generated conformance schema keys `cpk_orders` by `id` alone, so the two tables are
    // built here with Rails' keys (`cpk_books (author_id, id)`, `cpk_orders (shop_id, id)`).
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("cpk_books", |t| {
            t.integer("author_id");
            t.integer("id");
            t.primary_key(["author_id", "id"]);
        });
        s.create_table("cpk_orders", |t| {
            t.integer("shop_id");
            t.integer("id");
            t.primary_key(["shop_id", "id"]);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L496", &key(&m, "cpk_books").await);
    check("L497", &key(&m, "cpk_orders").await);
}

#[tokio::test]
async fn primary_keys__test_auto_detect_primary_key_from_schema() {
    let cx = Cx::new(&["mixed_case_monkeys"]).await;
    let tx = cx.tx().await;
    let key = tx
        .schema()
        .primary_key("mixed_case_monkeys")
        .await
        .unwrap_or_default();
    check("L231", &key.first().cloned());
}

#[tokio::test]
async fn primary_keys__test_any_type_primary_key() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("barcodes", |t| {
            t.string("code").limit(42);
            t.primary_key("code");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let key = key(&m, "barcodes").await;
    check("L349", &key.first().cloned());
    let col = m
        .db()
        .schema()
        .column("barcodes", "code")
        .await
        .unwrap_or(None);
    check("L352", &col.as_ref().map(|c| c.null));
    check("L353", &col.as_ref().map(|c| Sym::new(rails_type(c.ty))));
    check("L354", &col.and_then(|c| c.limit));
}

#[tokio::test]
async fn primary_keys__test_serial_with_quoted_sequence_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["mixed_case_monkeys"]).await;
    let tx = cx.tx().await;
    let key = tx
        .schema()
        .primary_key("mixed_case_monkeys")
        .await
        .unwrap_or_default();
    let col = tx
        .schema()
        .column("mixed_case_monkeys", &key[0])
        .await
        .unwrap_or(None);
    check(
        "L284",
        &col.as_ref()
            .and_then(|c| c.default_expression().map(str::to_owned)),
    );
    check("L285", &col.is_some_and(|c| c.auto_increment));
}

#[tokio::test]
async fn primary_keys__test_serial_with_unquoted_sequence_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let col = tx.schema().column("topics", "id").await.unwrap_or(None);
    check(
        "L290",
        &col.as_ref()
            .and_then(|c| c.default_expression().map(str::to_owned)),
    );
    check("L291", &col.is_some_and(|c| c.auto_increment));
}

#[tokio::test]
async fn primary_keys__test_create_without_primary_key_no_extra_query() {
    if known_gap(Dialect::Sqlite, "schema-cache-queries") {
        return;
    }
    if known_gap(Dialect::Postgres, "schema-cache-queries") {
        return;
    }
}

#[tokio::test]
async fn primary_keys__test_primary_key_column_type_with_serial_integer() {
    // PostgreSQL's `serial` (or MySQL's `integer`) key; loco-orm's `t.id()` is a bigint key,
    // so the table is raw DDL.
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    m.execute("CREATE TABLE widgets (id serial NOT NULL PRIMARY KEY)")
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
    let id = m
        .db()
        .schema()
        .column("widgets", "id")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"));
    check("L560", &id.as_ref().map(|c| Sym::new(rails_type(c.ty))));
    // `refute_predicate :bigint?` records the negation.
    check("L561", &id.map(|c| c.ty != DbColumnType::BigInt));
}

// ---- the schema dump of primary keys (D229) ---------------------------------------------

/// `dump_table_schema table`.
async fn dump_table(m: &Mig, table: &str) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&[table]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn primary_keys__test_schema_dump_primary_key_includes_type_and_options() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("barcodes", |t| {
            t.string("code").limit(42).primary_key();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let schema = dump_table(&m, "barcodes").await;
    check_match(
        "L361",
        &schema,
        r#"s\.create_table\("barcodes", \|t\| \{\n\s+t\.string\("code"\)\.limit\(42\)\.primary_key\(\);"#,
    );
    check_match("L362", &schema, r#"t\.index\(\["code"\]\)"#);
}

#[tokio::test]
async fn primary_keys__test_collectly_dump_composite_primary_key() {
    let m = composite().await;
    let schema = dump_table(&m, "uber_barcodes").await;
    check_match(
        "L487",
        &schema,
        r#"s\.create_table\("uber_barcodes", \|t\| \{[^}]*t\.primary_key\(\["region", "code"\]\);"#,
    );
}

#[tokio::test]
async fn primary_keys__test_dumping_composite_primary_key_out_of_order() {
    let m = composite().await;
    let schema = dump_table(&m, "barcodes_reverse").await;
    check_match(
        "L492",
        &schema,
        r#"s\.create_table\("barcodes_reverse", \|t\| \{[^}]*t\.primary_key\(\["code", "region"\]\);"#,
    );
}

#[tokio::test]
async fn primary_keys__test_schema_dump_primary_key_integer_with_default_nil() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("int_defaults", |t| {
            t.integer("id").primary_key();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let schema = dump_table(&m, "int_defaults").await;
    check_match(
        "L529",
        &schema,
        r#"s\.create_table\("int_defaults", \|t\| \{\n\s+t\.integer\("id"\)\.primary_key\(\);"#,
    );
}

#[tokio::test]
async fn primary_keys__test_schema_dump_primary_key_bigint_with_default_nil() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("int_defaults", |t| {
            t.big_integer("id").primary_key();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let schema = dump_table(&m, "int_defaults").await;
    check_match(
        "L535",
        &schema,
        r#"s\.create_table\("int_defaults", \|t\| \{\n\s+t\.big_integer\("id"\)\.primary_key\(\);"#,
    );
}

#[tokio::test]
async fn primary_keys__test_schema_dump_primary_key_with_serial_integer() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    // PostgreSQL's `serial` key (`id: :serial`).
    m.execute("CREATE TABLE widgets (id serial NOT NULL PRIMARY KEY)")
        .await
        .unwrap_or_else(|e| panic!("create table: {e}"));
    let schema = dump_table(&m, "widgets").await;
    check_match(
        "L573",
        &schema,
        r#"s\.create_table\("widgets", \|t\| \{\n\s+t\.integer\("id"\)\.primary_key\(\)"#,
    );
}
