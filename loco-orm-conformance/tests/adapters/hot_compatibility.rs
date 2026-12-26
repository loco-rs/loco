//! `hot_compatibility_test.rb` (D3630, overruling D2134): a model keeps working after a column it declares is
//! removed from the table (`#[model(select_star)]` reads `"table".*`; a removed column reads as NULL), and on
//! PostgreSQL a prepared `SELECT *` that outlives a `DDL` change is `cached plan must not change result type`,
//! which clears the statement cache when the transaction rolls back.
use loco_orm::Model as _;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `Class.new(ActiveRecord::Base)` over `hot_compatibilities (foo, bar)`.
#[model(table_name = "hot_compatibilities", select_star)]
pub struct HotCompatibility {
    pub id: Id<HotCompatibility>,
    pub foo: Option<String>,
    pub bar: Option<String>,
}

async fn create_table(cx: &Cx) {
    let key = match cx.db().dialect() {
        loco_orm::Dialect::Postgres => "bigserial PRIMARY KEY",
        _ => "integer PRIMARY KEY AUTOINCREMENT NOT NULL",
    };
    loco_orm::raw::execute("DROP TABLE IF EXISTS hot_compatibilities")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    loco_orm::raw::execute(&format!(
        "CREATE TABLE hot_compatibilities (id {key}, foo varchar, bar varchar)"
    ))
    .run()
    .on(cx.db())
    .await
    .unwrap();
}

async fn remove_bar(cx: &Cx) {
    loco_orm::raw::execute("ALTER TABLE hot_compatibilities DROP COLUMN bar")
        .run()
        .on(cx.db())
        .await
        .unwrap();
}

#[tokio::test]
async fn hot_compatibility__test_insert_after_remove_column() {
    let cx = Cx::isolated(&[]).await;
    create_table(&cx).await;
    // warm the cache
    HotCompatibility::new().create().on(cx.db()).await.unwrap();
    // we have 3 columns
    check(
        "L30",
        &i64::try_from(HotCompatibility::COLUMNS.len()).unwrap(),
    );
    remove_bar(&cx).await;
    // we still have 3 columns in the cache
    check(
        "L36",
        &i64::try_from(HotCompatibility::COLUMNS.len()).unwrap(),
    );
    // but we can create a record so long as we do not reference the removed column
    let record = HotCompatibility::new()
        .set(HotCompatibility::foo, "foo")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let record = HotCompatibility::find(record.id).on(cx.db()).await.unwrap();
    check("L42", &record.foo);
}

#[tokio::test]
async fn hot_compatibility__test_update_after_remove_column() {
    let cx = Cx::isolated(&[]).await;
    create_table(&cx).await;
    let record = HotCompatibility::new()
        .set(HotCompatibility::foo, "foo")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check(
        "L47",
        &i64::try_from(HotCompatibility::COLUMNS.len()).unwrap(),
    );
    remove_bar(&cx).await;
    check(
        "L49",
        &i64::try_from(HotCompatibility::COLUMNS.len()).unwrap(),
    );
    let record = HotCompatibility::find(record.id).on(cx.db()).await.unwrap();
    check("L52", &record.foo);
    record
        .change()
        .set(HotCompatibility::foo, "bar")
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let id = record.id;
    let record = HotCompatibility::find(id).on(cx.db()).await.unwrap();
    check("L56", &record.foo);
}

#[tokio::test]
async fn hot_compatibility__test_cleans_up_after_prepared_statement_failure_in_a_transaction() {
    if rails_skipped() {
        return;
    }
    // The error is `Error::Database`, told from others by its text only.
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "cached-plan-error",
    ) {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    create_table(&cx).await;
    let record = HotCompatibility::new()
        .set(HotCompatibility::bar, "bar")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let id = record.id;
    // One connection holds the prepared statement (Rails has the one connection of the test).
    let conn = cx.db().acquire().await.unwrap();
    // prepare the reload statement in a transaction
    conn.transaction(async |tx| HotCompatibility::find(id).on(tx).await.map(|_| ()))
        .await
        .unwrap();
    check_held(
        "L69",
        &["assert_predicate"],
        !cx.db().prepared_statements().is_empty(),
    );
    // add a new column, on another connection
    let ddl = cx.db().acquire().await.unwrap();
    loco_orm::raw::execute("ALTER TABLE hot_compatibilities ADD COLUMN baz varchar")
        .run()
        .on(&ddl)
        .await
        .unwrap();
    let failed = conn
        .transaction(async |tx| HotCompatibility::find(id).on(tx).await.map(|_| ()))
        .await;
    check_held(
        "L75",
        &["assert_raises"],
        failed.as_ref().err().is_some_and(|e| {
            // `PreparedStatementCacheExpired`: an error of its own, not the general one.
            !matches!(e, loco_orm::Error::Database(_))
                && e.to_string()
                    .contains("cached plan must not change result type")
        }),
    );
    check_held(
        "L81",
        &["assert_empty"],
        cx.db().prepared_statements().is_empty(),
    );
}

#[tokio::test]
async fn hot_compatibility__test_cleans_up_after_prepared_statement_failure_in_nested_transactions()
{
    if rails_skipped() {
        return;
    }
    // The error is `Error::Database`, told from others by its text only.
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "cached-plan-error",
    ) {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    create_table(&cx).await;
    let record = HotCompatibility::new()
        .set(HotCompatibility::bar, "bar")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let id = record.id;
    // One connection holds the prepared statement (Rails has the one connection of the test).
    let conn = cx.db().acquire().await.unwrap();
    conn.transaction(async |tx| HotCompatibility::find(id).on(tx).await.map(|_| ()))
        .await
        .unwrap();
    check_held(
        "L95",
        &["assert_predicate"],
        !cx.db().prepared_statements().is_empty(),
    );
    let ddl = cx.db().acquire().await.unwrap();
    loco_orm::raw::execute("ALTER TABLE hot_compatibilities ADD COLUMN baz varchar")
        .run()
        .on(&ddl)
        .await
        .unwrap();
    let failed: loco_orm::Result<()> = conn
        .transaction(async |tx| {
            tx.transaction(async |tx| {
                tx.transaction(async |tx| HotCompatibility::find(id).on(tx).await.map(|_| ()))
                    .await
            })
            .await
        })
        .await;
    check_held(
        "L101",
        &["assert_raises"],
        failed.as_ref().err().is_some_and(|e| {
            // `PreparedStatementCacheExpired`: an error of its own, not the general one.
            !matches!(e, loco_orm::Error::Database(_))
                && e.to_string()
                    .contains("cached plan must not change result type")
        }),
    );
    check_held(
        "L111",
        &["assert_empty"],
        cx.db().prepared_statements().is_empty(),
    );
}
