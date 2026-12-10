//! `adapters/postgresql/connection_test.rb`, the `*_logs_name` rows (`na(R13)` re-triaged to
//! `port`): a schema read reports itself as `SCHEMA` to the statement subscriber
//! (`Db::on_statement`, Rails' `sql.active_record` payload name).
use std::sync::{Arc, Mutex, PoisonError};

use loco_orm::reflect::Reflect;
use loco_orm::Db;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

/// `@subscriber.logged[0][1]`: the name of the first statement `read` sent.
async fn first_name<F, Fut>(m: &Mig, read: F) -> Option<String>
where
    F: FnOnce(Db) -> Fut,
    Fut: std::future::Future,
{
    let seen: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
    let sink = Arc::clone(&seen);
    m.db().on_statement(move |event| {
        sink.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event.name());
    });
    read(m.db().clone()).await;
    let names = seen.lock().unwrap_or_else(PoisonError::into_inner);
    names.first().cloned().flatten()
}

#[tokio::test]
async fn adapters__postgresql__connection__test_tables_logs_name() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L95",
        &first_name(&m, |db| async move { db.schema().tables().await.ok() }).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_indexes_logs_name() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L100",
        &first_name(
            &m,
            |db| async move { db.schema().indexes("items").await.ok() },
        )
        .await,
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_table_exists_logs_name() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L105",
        &first_name(&m, |db| async move {
            db.schema().table_exists("items").await.ok()
        })
        .await,
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_table_alias_length_logs_name() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L111",
        &first_name(&m, |db| async move {
            db.schema().table_alias_length().await.ok()
        })
        .await,
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_current_database_logs_name() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L116",
        &first_name(
            &m,
            |db| async move { db.schema().current_database().await.ok() },
        )
        .await,
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_encoding_logs_name() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L121",
        &first_name(&m, |db| async move { db.schema().encoding().await.ok() }).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_schema_names_logs_name() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L126",
        &first_name(
            &m,
            |db| async move { db.schema().schema_names().await.ok() },
        )
        .await,
    );
}
