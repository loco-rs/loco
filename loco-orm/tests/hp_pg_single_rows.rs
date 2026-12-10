//! Rails `adapters/postgresql/{connection_test,case_insensitive_test}.rb`, one row each
//! (D1171, D1172). One function per manifest id; no oracle trace exists, so none is flipped (D960).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[path = "w4_support/common.rs"]
mod common;

#[model(table = "defaults")]
pub struct Default {
    pub id: Id<Default>,
    #[validate(unique(case_insensitive))]
    pub char1: Option<String>,
    #[validate(unique(case_insensitive))]
    pub char2: Option<String>,
    #[validate(unique(case_insensitive))]
    pub char3: Option<String>,
    #[validate(unique(case_insensitive))]
    pub multiline_default: Option<String>,
}

/// `exec_query("SELECT $1::integer", [bind 42], prepare: false)` returns `[[42]]`.
/// loco has no per-call prepare switch: the driver owns its statement cache, so the
/// behaviour that matters is that a bound parameter reaches a `$1::integer` cast.
#[tokio::test]
async fn adapters__postgresql__connection__test_prepare_false_with_binds() {
    let Some(db) = common::pg("hp_conn1").await else {
        return;
    };
    let row = raw::query::<(i32,)>("SELECT $1::integer")
        .bind(42_i32)
        .one(&db)
        .await
        .unwrap();
    assert_eq!(row.0, 42);
}

/// `case_insensitive_comparison(attr, nil)` is `lower(..)` for char(n), varchar(n) and text
/// columns: a value differing only in case is a duplicate on every one of them.
#[tokio::test]
async fn adapters__postgresql__case_insensitive__test_case_insensitiveness() {
    let Some(db) = common::pg("hp_ci1").await else {
        return;
    };
    raw::execute(
        "CREATE TABLE defaults (id bigserial PRIMARY KEY, char1 char(1), char2 varchar(50), \
         char3 text, multiline_default text)",
    )
    .run(&db)
    .await
    .unwrap();
    Default::new()
        .char1("a")
        .char2("ab")
        .char3("abc")
        .multiline_default("x\ny")
        .create(&db)
        .await
        .unwrap();
    for (label, dup) in [
        ("char1", Default::new().char1("A")),
        ("char2", Default::new().char2("AB")),
        ("char3", Default::new().char3("ABC")),
        (
            "multiline_default",
            Default::new().multiline_default("X\nY"),
        ),
    ] {
        assert!(
            dup.create(&db).await.is_err(),
            "{label} accepted a case-only duplicate"
        );
    }
    Default::new().char1("b").create(&db).await.unwrap();
}
