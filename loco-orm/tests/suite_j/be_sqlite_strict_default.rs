//! SQLite `strict_strings_by_default` (Rails `sqlite3_adapter_test`: `test_strict_strings_by_default`
//! and its `strict: true` / `strict: false` variants). Own binary: the default is process-wide.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::raw;
use loco_orm::{ConnectOptions, Db};

/// overrides. The process-wide default is global, so this is the only test that sets it.
#[tokio::test]
async fn strict_strings_by_default_is_overridden_per_connection() {
    async fn dq_is_error(opts: impl FnOnce(ConnectOptions) -> ConnectOptions) -> bool {
        let db = Db::connect_with(opts(ConnectOptions::new("sqlite::memory:")))
            .await
            .unwrap();
        raw::query::<(String,)>(r#"SELECT "nosuchcolumn""#)
            .one()
            .on(&db)
            .await
            .is_err()
    }
    assert!(!dq_is_error(|o| o).await);
    loco_orm::set_strict_strings_by_default(true);
    let (unset, on, off) = (
        dq_is_error(|o| o).await,
        dq_is_error(|o| o.strict_strings(true)).await,
        dq_is_error(|o| o.strict_strings(false)).await,
    );
    loco_orm::set_strict_strings_by_default(false);
    assert!(unset, "the default applies");
    assert!(on);
    assert!(!off, "an explicit false wins over the default");
}

/// Strict strings reach every pooled connection, including ones opened in parallel, and
/// opening never waits on sqlx's `lock_handle` (which can deadlock in 0.9.1; CORE.md). Each
/// open is bounded by a timeout, so a hang fails instead of stalling the suite. Explicit
/// options only: the process-wide default stays untouched.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn strict_strings_reach_every_new_connection() {
    let dir = std::env::temp_dir().join(format!("loco-orm-strict-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("strict.db").display());
    let bounded = std::time::Duration::from_secs(20);
    for round in 0..200 {
        let strict = round % 2 == 0;
        let db = tokio::time::timeout(
            bounded,
            Db::connect_with(
                ConnectOptions::new(&url)
                    .max_connections(4)
                    .strict_strings(strict),
            ),
        )
        .await
        .unwrap_or_else(|_| panic!("round {round}: connect hung"))
        .unwrap();
        // Four at once, so the pool opens more than one connection.
        let checks = (0..4).map(|_| {
            tokio::time::timeout(
                bounded,
                raw::query::<(String,)>(r#"SELECT "nosuchcolumn""#)
                    .one()
                    .on(&db),
            )
        });
        for got in futures::future::join_all(checks).await {
            let got = got.unwrap_or_else(|_| panic!("round {round}: query hung"));
            assert_eq!(got.is_err(), strict, "round {round}");
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}
