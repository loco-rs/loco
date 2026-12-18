//! Session variables at connect and `SET CONSTRAINTS` (BK, D889).
#![allow(missing_docs)]

use loco_orm::constraints::{set_constraints, set_constraints_sql, ConstraintMode};
use loco_orm::{raw, ConnectOptions, Db, Error, SessionValue};

fn pg_url() -> Option<String> {
    crate::common::pg_url().ok()
}

async fn show(db: &Db, name: &str) -> String {
    let sql = format!("SHOW {name}");
    raw::query::<(String,)>(&sql).one().on(db).await.unwrap().0
}

#[test]
fn sql_text() {
    assert_eq!(
        set_constraints_sql(ConstraintMode::Deferred, &[]),
        "SET CONSTRAINTS ALL DEFERRED"
    );
    assert_eq!(
        set_constraints_sql(ConstraintMode::Immediate, &["a", "b\"c"]),
        "SET CONSTRAINTS \"a\", \"b\"\"c\" IMMEDIATE"
    );
}

#[tokio::test]
async fn sqlite_rejects_both() {
    let err = Db::connect_with(
        ConnectOptions::new("sqlite::memory:")
            .session_variable("timezone", SessionValue::text("UTC")),
    )
    .await
    .expect_err("unsupported");
    assert!(matches!(err, Error::Unsupported { .. }));
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let err = set_constraints(&db, ConstraintMode::Deferred, &[])
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }));
}

#[tokio::test]
async fn postgres_session_variables() {
    let Some(url) = pg_url() else { return };
    let with = |name: &str, v: SessionValue| {
        Db::connect_with(ConnectOptions::new(url.clone()).session_variable(name, v))
    };
    let db = with("debug_print_plan", SessionValue::from(true))
        .await
        .unwrap();
    assert_eq!(show(&db, "debug_print_plan").await, "on");
    let db = with("debug_print_plan", SessionValue::from(false))
        .await
        .unwrap();
    assert_eq!(show(&db, "debug_print_plan").await, "off");
    // nil and :default are no-ops that do not raise.
    let db = with("debug_print_plan", SessionValue::Unset).await.unwrap();
    assert_eq!(show(&db, "debug_print_plan").await, "off");
    let db = with("debug_print_plan", SessionValue::Default)
        .await
        .unwrap();
    assert_eq!(show(&db, "debug_print_plan").await, "off");
    let db = with("timezone", SessionValue::text("America/New_York"))
        .await
        .unwrap();
    assert_eq!(show(&db, "TimeZone").await, "America/New_York");
    // a space in a value survives
    let db = with("application_name", SessionValue::text("a b"))
        .await
        .unwrap();
    assert_eq!(show(&db, "application_name").await, "a b");
    // a hostile name is refused before connecting
    let err = with("x; DROP TABLE t", SessionValue::On)
        .await
        .err()
        .unwrap();
    assert!(matches!(err, Error::Configuration(_)));
}

#[tokio::test]
async fn postgres_set_constraints() {
    let Some(url) = pg_url() else { return };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS bk_other",
        "DROP TABLE IF EXISTS bk_child",
        "DROP TABLE IF EXISTS bk_parent",
        "CREATE TABLE bk_parent (id bigint PRIMARY KEY)",
        "CREATE TABLE bk_child (id bigint PRIMARY KEY, p bigint CONSTRAINT bk_child_p_fk REFERENCES bk_parent(id) DEFERRABLE)",
        "CREATE TABLE bk_other (id bigint PRIMARY KEY, p bigint CONSTRAINT bk_other_p_fk REFERENCES bk_parent(id) DEFERRABLE)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let insert = |t: &str| raw::execute(&format!("INSERT INTO {t} (id, p) VALUES (1, -1)"));
    // deferred ALL: the insert is accepted, the commit is where it fails
    let r = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &[]).await?;
            insert("bk_child").run().on(tx).await?;
            Ok(())
        })
        .await;
    assert!(matches!(r, Err(Error::ForeignKeyViolation(_))), "{r:?}");
    // named, deferred then immediate again: fails inside the block
    let r = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &["bk_child_p_fk"]).await?;
            insert("bk_child").run().on(tx).await?;
            set_constraints(tx, ConstraintMode::Immediate, &["bk_child_p_fk"]).await?;
            Ok(())
        })
        .await;
    assert!(matches!(r, Err(Error::ForeignKeyViolation(_))), "{r:?}");
    // deferring only the other constraint leaves this one immediate
    let r = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &["bk_other_p_fk"]).await?;
            insert("bk_child").run().on(tx).await?;
            Ok(())
        })
        .await;
    assert!(matches!(r, Err(Error::ForeignKeyViolation(_))), "{r:?}");
    // an unknown name is the server's error
    let r = db
        .transaction(async |tx| set_constraints(tx, ConstraintMode::Deferred, &["nope"]).await)
        .await;
    assert!(r.is_err());
    for sql in [
        "DROP TABLE bk_other",
        "DROP TABLE bk_child",
        "DROP TABLE bk_parent",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
}
