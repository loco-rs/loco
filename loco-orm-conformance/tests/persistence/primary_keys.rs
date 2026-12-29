//! `primary_keys_test.rb`, the schema-reflection rows (D120): `Model.primary_key` is
//! `db.schema().primary_key(table)`, `connection.primary_keys(table)` the same call. Reconfiguring
//! a model's key at runtime and the schema-cache query count have no counterpart (gaps).
use loco_orm::reflect::{DbColumnType, Reflect};
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::ar::cr::{CrBook, CrOrder};
use loco_orm_conformance::mig::{Mig, Sym};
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
    // `Cpk::Book.primary_key`, `Cpk::Order.primary_key`: what each model is keyed by, which is also
    // the key of its table.
    let books = <CrBook as loco_orm::Keyed>::KEY_COLUMNS.to_vec();
    if loco_orm_conformance::ser::Ser::ser(&key(&m, "cpk_books").await)
        != loco_orm_conformance::ser::Ser::ser(&books)
    {
        panic!("the model's key is the table's");
    }
    check("L496", &books);
    let orders = <CrOrder as loco_orm::Keyed>::KEY_COLUMNS.to_vec();
    if loco_orm_conformance::ser::Ser::ser(&key(&m, "cpk_orders").await)
        != loco_orm_conformance::ser::Ser::ser(&orders)
    {
        panic!("the model's key is the table's");
    }
    check("L497", &orders);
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
    check("L285", &col.is_some_and(|c| c.serial));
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
    check("L291", &col.is_some_and(|c| c.serial));
}

#[tokio::test]
async fn primary_keys__test_primary_key_column_type_with_serial_integer() {
    // `create_table(:widgets, id: :serial)` on PostgreSQL.
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("widgets", |t| {
            t.serial("id").primary_key();
        });
    })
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
    check_match("L362", &schema, r#"t\.index\("code"\)"#);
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
            t.bigint("id").primary_key();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let schema = dump_table(&m, "int_defaults").await;
    check_match(
        "L535",
        &schema,
        r#"s\.create_table\("int_defaults", \|t\| \{\n\s+t\.bigint\("id"\)\.primary_key\(\);"#,
    );
}

#[tokio::test]
async fn primary_keys__test_schema_dump_primary_key_with_serial_integer() {
    if rails_skipped() {
        return;
    }
    // `create_table(:widgets, id: :serial)`; Rails dumps `id: :serial`, Loco's schema DSL spells the
    // same column `t.serial("id").primary_key()`.
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("widgets", |t| {
            t.serial("id").primary_key();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let schema = dump_table(&m, "widgets").await;
    check_match(
        "L573",
        &schema,
        r#"s\.create_table\("widgets", \|t\| \{\n\s+t\.serial\("id"\)\.primary_key\(\)"#,
    );
}

/// A class over `bar` keyed by `id`, and the same with `k.primary_key = "foo"`: a model's key is a part of its
/// type, so a second key is a second model.
#[model(table_name = "bar")]
pub struct BarById {
    pub id: Id<BarById>,
}

#[model(table_name = "bar")]
pub struct BarByFoo {
    #[primary_key]
    pub foo: i64,
}

#[tokio::test]
async fn primary_keys__test_quoted_primary_key_after_set_primary_key() {
    use loco_orm::raw::quoting::quote_column_name;
    let _cx = Cx::new(&[]).await;
    let by_id = <BarById as loco_orm::Keyed>::KEY_COLUMN;
    check("L224", &quote_column_name(by_id));
    let by_foo = <BarByFoo as loco_orm::Keyed>::KEY_COLUMN;
    check("L226", &quote_column_name(by_foo));
}

/// `klass.primary_key = :id` over `cpk_books`, whose own key is `(author_id, id)`.
#[model(table_name = "cpk_books")]
pub struct BookById {
    #[primary_key]
    pub id: i32,
    pub author_id: i32,
}

#[tokio::test]
async fn primary_keys__test_reconfiguring_primary_key_resets_composite_primary_key() {
    use loco_orm_conformance::models::CpkBook;
    use loco_orm_conformance::oracle::check_held;
    let _cx = Cx::new(&[]).await;
    // `composite_primary_key?`: more than one key column. The key is a part of the type, so the class with another
    // key is another model.
    let composite = <CpkBook as loco_orm::Keyed>::KEY_COLUMNS;
    check_held("L264", &["assert_predicate"], composite.len() > 1);
    let single = <BookById as loco_orm::Keyed>::KEY_COLUMNS;
    check_held("L267", &["refute_predicate"], single == ["id"]);
}
