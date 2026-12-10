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
            .one(&db)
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
