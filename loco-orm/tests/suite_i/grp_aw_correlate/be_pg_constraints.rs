//! `SET CONSTRAINTS` with several names, and a deferred violation repaired before commit
//! (Rails `deferred_constraints_test.rb`; the invalid-mode case is a typed enum here).
use loco_orm::constraints::{set_constraints, ConstraintMode};
use loco_orm::{raw, Db, Error};

#[tokio::test]
async fn several_names_and_repair_before_commit() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS bpc_b",
        "DROP TABLE IF EXISTS bpc_a",
        "DROP TABLE IF EXISTS bpc_p",
        "CREATE TABLE bpc_p (id bigint PRIMARY KEY)",
        "CREATE TABLE bpc_a (id bigint PRIMARY KEY, p bigint CONSTRAINT bpc_a_fk REFERENCES bpc_p(id) DEFERRABLE)",
        "CREATE TABLE bpc_b (id bigint PRIMARY KEY, p bigint CONSTRAINT bpc_b_fk REFERENCES bpc_p(id) DEFERRABLE)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    // both named constraints deferred; parent inserted before commit, so commit succeeds
    db.transaction(async |tx| {
        set_constraints(tx, ConstraintMode::Deferred, &["bpc_a_fk", "bpc_b_fk"]).await?;
        raw::execute("INSERT INTO bpc_a (id, p) VALUES (1, 7)")
            .run()
            .on(tx)
            .await?;
        raw::execute("INSERT INTO bpc_b (id, p) VALUES (1, 7)")
            .run()
            .on(tx)
            .await?;
        raw::execute("INSERT INTO bpc_p (id) VALUES (7)")
            .run()
            .on(tx)
            .await?;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    // without the repair, the commit fails
    let r = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &["bpc_a_fk", "bpc_b_fk"]).await?;
            raw::execute("INSERT INTO bpc_b (id, p) VALUES (2, 99)")
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    assert!(matches!(r, Err(Error::ForeignKeyViolation(_))), "{r:?}");
    for sql in ["DROP TABLE bpc_b", "DROP TABLE bpc_a", "DROP TABLE bpc_p"] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
}
