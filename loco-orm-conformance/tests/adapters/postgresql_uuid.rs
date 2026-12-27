//! `adapters/postgresql/uuid_test.rb`, the `add_column` / `change_column` rows
//! (`change-table`).
use loco_orm::migrate::DefaultValue;
use loco_orm::reflect::{DbColumn, DbDefault, Reflect};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `UUIDType.reset_column_information; UUIDType.columns_hash["thingy"]`.
async fn thingy(m: &Mig) -> DbColumn {
    m.db()
        .schema()
        .column("uuid_data_type", "thingy")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .unwrap_or_else(|| panic!("no column thingy"))
}

/// `column.default_function`: the default when it is a SQL function.
fn default_function(c: &DbColumn) -> Option<String> {
    match &c.default {
        // The scratch connection reads with the scratch schema alone on its search path, so
        // PostgreSQL qualifies `public`'s function; Rails' path has `public` on it.
        Some(DbDefault::Expression(e)) => Some(e.replace("public.", "")),
        _ => None,
    }
}

/// `column.default`: the default text, whichever way the database prints it.
fn default_text(c: &DbColumn) -> Option<String> {
    c.default.as_ref().map(|d| match d {
        DbDefault::Literal(s) | DbDefault::Expression(s) => s.clone(),
    })
}

/// Rails' search path for the step that follows (the scratch schema, then `public`).
fn on_path(s: &mut loco_orm::migrate::Schema) {
    s.set_schema_search_path(&[&format!("mig_p{}", std::process::id()), "public"]);
}

/// `setup`: `create_table :uuid_data_type, id: :uuid { |t| t.uuid :guid }`.
async fn with_table() -> Mig {
    let mut m = Mig::new().await;
    // The extension lives in `public`, which is on Rails' search path but not on the scratch
    // schema's: put it there, behind the scratch schema.
    m.apply(|s| {
        s.enable_extension("uuid-ossp");
        s.create_table("uuid_data_type", |t| {
            t.id();
            t.uuid("guid").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_change_column_default() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        on_path(s);
        s.add_column("uuid_data_type", "thingy", |c| {
            c.uuid()
                .not_null()
                .default(DefaultValue::sql("uuid_generate_v1()"));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    check("L60", &default_function(&thingy(&m).await));
    m.apply(|s| {
        on_path(s);
        s.change_column("uuid_data_type", "thingy", |c| {
            c.uuid()
                .not_null()
                .default(DefaultValue::sql("uuid_generate_v4()"));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    check("L65", &default_function(&thingy(&m).await));
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_add_column_with_null_true_and_default_nil() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.add_column("uuid_data_type", "thingy", |c| {
            c.uuid().null().default(DefaultValue::none());
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let c = thingy(&m).await;
    check("L76", &c.null);
    check("L77", &default_text(&c));
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_add_column_with_default_array() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.add_column("uuid_data_type", "thingy", |c| {
            c.array(|e| {
                e.uuid();
            })
            .default(DefaultValue::sql("'{}'"));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let c = thingy(&m).await;
    check("L86", &c.array);
    check("L87", &default_text(&c));
    let dump = m
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new())
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    // Rails' `t.uuid "thingy", default: [], array: true` is loco-orm's array of uuid with the
    // empty-array default.
    check_match(
        "L90",
        &dump,
        r#"t\.array\("thingy", \|e\| \{ e\.uuid\(\); \}\)\.default_sql\("'\{\}'"\);$"#,
    );
}
