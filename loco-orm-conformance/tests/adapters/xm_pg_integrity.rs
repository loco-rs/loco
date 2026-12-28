//! `adapters/postgresql/referential_integrity_test.rb` (D3204). Rails patches `execute` so the
//! `DISABLE TRIGGER ALL` statement fails with `PG::InsufficientPrivilege`; the port connects as a
//! role that is not a superuser, where the same statement fails the same way.
use super::xm_pg_support::{captured_warnings, nosuper_db};
use loco_orm::integrity::{check_all_foreign_keys_valid, disable_referential_integrity};
use loco_orm::{raw, Base, Current, Error, Registry, Scope, ShardKey};
use loco_orm_conformance::oracle::{check_held, check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

fn violation(message: &str) -> Error {
    Error::ForeignKeyViolation(Box::new(loco_orm::error::Violation {
        message: message.to_owned(),
        ..Default::default()
    }))
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_should_reraise_invalid_foreign_key_exception_and_show_warning(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = nosuper_db(cx.db()).await;
    let (outcome, warning) = captured_warnings(async {
        disable_referential_integrity::<_, (), Error, _>(&db, async || {
            Err(violation("Should be re-raised"))
        })
        .await
    })
    .await;
    check_err("L49", &outcome);
    let message = match &outcome {
        Err(Error::ForeignKeyViolation(v)) => v.message.clone(),
        _ => String::new(),
    };
    check("L54", &message);
    check_match(
        "L56",
        &warning,
        "WARNING: Rails was not able to disable referential integrity",
    );
    check_match("L57", &warning, "cause: PG::InsufficientPrivilege");
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_does_not_break_nested_transactions() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = nosuper_db(cx.db()).await;
    // `assert_transaction_is_not_broken`: `SELECT 1` still answers.
    async fn one(db: &impl loco_orm::exec::Primary) -> i64 {
        raw::query::<(i64,)>("SELECT 1::bigint")
            .one()
            .on(db)
            .await
            .unwrap()
            .0
    }
    let (inside, after) = db
        .transaction::<_, _, Error>(async |tx| {
            let inside = tx
                .transaction::<_, _, Error>(async |inner| {
                    disable_referential_integrity::<_, _, Error, _>(inner, async || {
                        Ok(one(inner).await)
                    })
                    .await
                })
                .await?;
            Ok((inside, one(tx).await))
        })
        .await
        .unwrap();
    check("L167", &inside);
    check("L167#1", &after);
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_only_catch_active_record_errors_others_bubble_up(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    // `ProgrammerMistake`: the `DISABLE TRIGGER ALL` statement raises something that is not the database's. Here
    // `preventing_writes` refuses it before it is sent. The error comes back and the block does not run.
    let base = Base("primary");
    let mut ran = false;
    let r = Registry::new()
        .connect(base, ShardKey::DEFAULT, cx.db().clone())
        .route(base, &Scope::new().preventing_writes(true))
        .unwrap()
        .transaction(async |_| {
            let current = Current::get()?;
            disable_referential_integrity::<_, (), Error, _>(&current, async || {
                ran = true;
                Ok(())
            })
            .await
        })
        .await;
    let refused = matches!(&r, Err(Error::ReadOnly { sql }) if sql.contains("DISABLE TRIGGER"));
    check_held("L101", &["assert_raises"], refused && !ran);
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_all_foreign_keys_valid_having_foreign_keys_in_multiple_schemas(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    raw::execute("CREATE SCHEMA referential_integrity_test_schema")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE referential_integrity_test_schema.nodes (
            id BIGSERIAL, parent_id INT NOT NULL, PRIMARY KEY(id),
            CONSTRAINT fk_parent_node FOREIGN KEY(parent_id)
              REFERENCES referential_integrity_test_schema.nodes(id))",
    )
    .run()
    .on(db)
    .await
    .unwrap();
    let count = raw::query::<(i64,)>(
        "SELECT count(*) AS count FROM information_schema.table_constraints
         WHERE constraint_schema = 'referential_integrity_test_schema'
           AND constraint_type = 'FOREIGN KEY'",
    )
    .one()
    .on(db)
    .await
    .unwrap()
    .0;
    check("L126", &count);
    check_all_foreign_keys_valid(db).await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_all_foreign_keys_valid_having_foreign_keys_with_partitioned_table(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    for sql in [
        "CREATE TABLE table_referenced_by_partioned_table (id BIGSERIAL, PRIMARY KEY(id))",
        "CREATE TABLE partitioned_table_with_foreign_key (
            id BIGSERIAL, company_id INT NOT NULL, PRIMARY KEY(company_id, id),
            CONSTRAINT fk_reference FOREIGN KEY(company_id)
              REFERENCES table_referenced_by_partioned_table(id)
         ) PARTITION BY LIST (company_id)",
        "CREATE TABLE partitioned_table_with_foreign_key_1 PARTITION OF partitioned_table_with_foreign_key FOR VALUES IN (1)",
    ] {
        raw::execute(sql).run().on(db).await.unwrap();
    }
    check_all_foreign_keys_valid(db).await.unwrap();
    let invalid = raw::query::<(i64,)>(
        "SELECT count(*) AS count FROM pg_constraint WHERE convalidated = false
         AND conrelid::regclass IN ('partitioned_table_with_foreign_key'::regclass,
                                    'partitioned_table_with_foreign_key_1'::regclass)",
    )
    .one()
    .on(db)
    .await
    .unwrap()
    .0;
    check("L159", &invalid);
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_does_not_print_warning_if_no_invalid_foreign_key_exception_was_raised(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = nosuper_db(cx.db()).await;
    let (outcome, warning) = captured_warnings(async {
        disable_referential_integrity::<_, (), Error, _>(&db, async || {
            Err(Error::Database(loco_orm::error::DatabaseError::new(
                loco_orm::Dialect::Postgres,
                "Should be re-raised",
            )))
        })
        .await
    })
    .await;
    check_err("L64", &outcome);
    let message = match &outcome {
        Err(Error::Database(d)) => d.message.clone(),
        _ => String::new(),
    };
    check("L69", &message);
    check("L71", &warning.trim().is_empty());
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_does_not_break_transactions() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = nosuper_db(cx.db()).await;
    async fn one(db: &impl loco_orm::exec::Primary) -> i64 {
        raw::query::<(i64,)>("SELECT 1::bigint")
            .one()
            .on(db)
            .await
            .unwrap()
            .0
    }
    let (inside, after) = db
        .transaction::<_, _, Error>(async |tx| {
            let inside =
                disable_referential_integrity::<_, _, Error, _>(tx, async || Ok(one(tx).await))
                    .await?;
            Ok((inside, one(tx).await))
        })
        .await
        .unwrap();
    check("L167", &inside);
    check("L167#1", &after);
}
