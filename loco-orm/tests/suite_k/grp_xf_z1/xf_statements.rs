//! Unit XF (corpus app `statements`, D1901, D3780): `prepared_statements(false)` writes the values into the SQL
//! (Rails); the Rails-visible statement registry holds reads only (Rails prepares and caches `SELECT`s; writes go
//! through `exec_no_cache`); the driver also keeps a write that carries bound values prepared on the server (D3780:
//! one `INSERT` and one `UPDATE` shape here); and `clear_statement_cache` takes effect at once even for the
//! connection that has just finished a statement. SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db, Dialect};

#[model(table_name = "xfs_widgets")]
pub struct Widget {
    pub id: Id<Widget>,
    pub name: String,
    pub qty: i32,
}

/// One-connection sessions: SQLite in memory, then PostgreSQL in its own schema.
async fn sessions(name: &str, prepared: bool) -> Vec<Db> {
    let mut out = vec![Db::connect_with(
        ConnectOptions::new("sqlite::memory:")
            .max_connections(1)
            .prepared_statements(prepared),
    )
    .await
    .unwrap()];
    if let Ok(url) = crate::common::pg_server_url() {
        let admin = Db::connect(&url).await.unwrap();
        raw::execute(&format!("DROP SCHEMA IF EXISTS {name} CASCADE"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        raw::execute(&format!("CREATE SCHEMA {name}"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        admin.close().await;
        let sep = if url.contains('?') { '&' } else { '?' };
        out.push(
            Db::connect_with(
                ConnectOptions::new(format!("{url}{sep}options=-c%20search_path%3D{name}"))
                    .max_connections(1)
                    .prepared_statements(prepared),
            )
            .await
            .unwrap(),
        );
    }
    for db in &out {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY AUTOINCREMENT"
        } else {
            "bigserial PRIMARY KEY"
        };
        raw::execute(&format!(
            "CREATE TABLE xfs_widgets (id {pk}, name text NOT NULL, qty integer NOT NULL)"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
    }
    out
}

fn watch(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&seen);
    db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
    seen
}

async fn server_side(db: &Db) -> i64 {
    if db.dialect() != Dialect::Postgres {
        return 0;
    }
    let (n,): (i64,) = raw::query(
        "VALUES ((SELECT count(*) FROM pg_prepared_statements WHERE statement LIKE '%xfs_widgets%' AND statement NOT LIKE '%pg_prepared%'))",
    )
    .one().on(db)
    .await
    .unwrap();
    n
}

#[tokio::test]
async fn unprepared_statements_carry_their_values() {
    for db in sessions("xf_stmt_inline", false).await {
        Widget::new()
            .set(Widget::name, "o'brien")
            .set(Widget::qty, 7)
            .create()
            .on(&db)
            .await
            .unwrap();
        let seen = watch(&db);
        let found = Widget::filter(Widget::name.eq("o'brien"))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        let ran = seen.lock().unwrap().clone();
        assert_eq!(ran.len(), 1);
        assert!(
            ran[0].ends_with("WHERE \"xfs_widgets\".\"name\" = 'o''brien'"),
            "{}",
            ran[0]
        );
        assert!(db.prepared_statements().is_empty());
        assert_eq!(server_side(&db).await, 0);
    }
}

#[tokio::test]
async fn only_reads_are_in_the_registry_and_bound_writes_are_prepared_by_the_driver() {
    for db in sessions("xf_stmt_reads", true).await {
        let w = Widget::new()
            .set(Widget::name, "a")
            .set(Widget::qty, 1)
            .create()
            .on(&db)
            .await
            .unwrap();
        w.change()
            .set(Widget::qty, 2)
            .update()
            .on(&db)
            .await
            .unwrap();
        assert!(
            db.prepared_statements().is_empty(),
            "writes are not in the registry"
        );
        // D3780: the driver prepares a write that has bound values, once per shape (an INSERT and an UPDATE).
        let pg = i64::from(db.dialect() == Dialect::Postgres);
        assert_eq!(
            server_side(&db).await,
            2 * pg,
            "bound writes are prepared by the driver, not listed by Rails"
        );
        for n in ["a", "b", "c"] {
            let _ = Widget::filter(Widget::name.eq(n))
                .all()
                .on(&db)
                .await
                .unwrap();
        }
        assert_eq!(db.prepared_statements().len(), 1, "one shape, one prepare");
        assert_eq!(server_side(&db).await, 3 * pg);
    }
}

#[tokio::test]
async fn clearing_the_cache_deallocates_at_once() {
    for db in sessions("xf_stmt_clear", true).await {
        let _ = Widget::filter(Widget::name.eq("a"))
            .all()
            .on(&db)
            .await
            .unwrap();
        let _ = Widget::filter(Widget::qty.eq(1))
            .all()
            .on(&db)
            .await
            .unwrap();
        db.clear_statement_cache().await;
        assert!(db.prepared_statements().is_empty());
        assert_eq!(
            server_side(&db).await,
            0,
            "the connection that just ran a statement is cleared too"
        );
        let _ = Widget::filter(Widget::name.eq("a"))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            server_side(&db).await,
            i64::from(db.dialect() == Dialect::Postgres)
        );
    }
}
