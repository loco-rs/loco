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

use super::common;

#[allow(
    clippy::struct_field_names,
    reason = "the column name is part of the table under test"
)]
#[model(table_name = "defaults")]
pub struct Default {
    pub id: Id<Default>,
    #[validate(uniqueness(case_insensitive))]
    pub char1: Option<String>,
    #[validate(uniqueness(case_insensitive))]
    pub char2: Option<String>,
    #[validate(uniqueness(case_insensitive))]
    pub char3: Option<String>,
    #[validate(uniqueness(case_insensitive))]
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
        .one()
        .on(&db)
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
    .run()
    .on(&db)
    .await
    .unwrap();
    Default::new()
        .set(Default::char1, "a")
        .set(Default::char2, "ab")
        .set(Default::char3, "abc")
        .set(Default::multiline_default, "x\ny")
        .create()
        .on(&db)
        .await
        .unwrap();
    for (label, dup) in [
        ("char1", Default::new().set(Default::char1, "A")),
        ("char2", Default::new().set(Default::char2, "AB")),
        ("char3", Default::new().set(Default::char3, "ABC")),
        (
            "multiline_default",
            Default::new().set(Default::multiline_default, "X\nY"),
        ),
    ] {
        assert!(
            dup.create().on(&db).await.is_err(),
            "{label} accepted a case-only duplicate"
        );
    }
    Default::new()
        .set(Default::char1, "b")
        .create()
        .on(&db)
        .await
        .unwrap();
}
