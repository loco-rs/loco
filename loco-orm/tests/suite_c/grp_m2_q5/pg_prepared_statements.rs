//! Rails `adapters/postgresql/prepared_statements_disabled_test.rb` (D917): with prepared
//! statements disabled a query with binds and a query without both work. PostgreSQL only:
//! skipped when `ORM_PG_URL` is not set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "cm_prepared_developers")]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: String,
}

#[tokio::test]
async fn test_select_query_works_even_when_prepared_statements_are_disabled() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("pg_prepared_statements: ORM_PG_URL is not set; skipped");
        return;
    };
    let db = Db::connect_with(ConnectOptions::new(&url).prepared_statements(false))
        .await
        .unwrap();
    raw::execute("DROP TABLE IF EXISTS cm_prepared_developers")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE cm_prepared_developers (id bigserial PRIMARY KEY, name text NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    assert!(!db.prepared_statements_enabled());

    let david = Developer::new()
        .set(Developer::name, "David")
        .create()
        .on(&db)
        .await
        .unwrap();
    // With binds.
    let found = Developer::filter(Developer::name.eq("David"))
        .last()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(found, Some(david));
    // Without binds.
    assert!(Developer::count().on(&db).await.unwrap() > 0);
    assert!(db.prepared_statements().is_empty());

    raw::execute("DROP TABLE cm_prepared_developers")
        .run()
        .on(&db)
        .await
        .unwrap();
}
