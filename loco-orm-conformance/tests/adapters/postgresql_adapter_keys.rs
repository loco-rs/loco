//! `adapters/postgresql/postgresql_adapter_test.rb`, the primary-key and sequence rows (D2716): `primary_key`,
//! `pk_and_sequence_for`, `serial_sequence`, `default_sequence_name` over Rails' `with_example_table`.
use loco_orm::raw;
use loco_orm::reflect::PkSequence;
use loco_orm_conformance::oracle::{check_err, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `with_example_table(definition) { .. }`: `ex(definition)`, dropped after.
async fn example(db: &Db, definition: &str) {
    drop_example(db).await;
    raw::execute(&format!("CREATE TABLE ex({definition})"))
        .run(db)
        .await
        .unwrap_or_else(|e| panic!("create ex: {e}"));
}

async fn drop_example(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS ex")
        .run(db)
        .await
        .unwrap_or_else(|e| panic!("drop ex: {e}"));
}

const DEFAULT_DEFINITION: &str =
    "id serial primary key, number integer, data character varying(255)";

fn first(pk: Vec<String>) -> Option<String> {
    pk.into_iter().next()
}

fn sequence(pk: &Option<PkSequence>) -> Option<String> {
    pk.as_ref().map(|p| format!("{}.{}", p.schema, p.name))
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_primary_key() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    example(db, DEFAULT_DEFINITION).await;
    check("L191", &first(db.schema().primary_key("ex").await.unwrap()));
    drop_example(db).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_primary_key_works_tables_containing_capital_letters(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    check(
        "L196",
        &first(db.schema().primary_key("CamelCase").await.unwrap()),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_non_standard_primary_key() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    example(db, "data character varying(255) primary key").await;
    check("L201", &first(db.schema().primary_key("ex").await.unwrap()));
    drop_example(db).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_primary_key_returns_nil_for_no_pk() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    example(db, "id integer").await;
    check("L207", &first(db.schema().primary_key("ex").await.unwrap()));
    drop_example(db).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_pk_and_sequence_for() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    example(db, DEFAULT_DEFINITION).await;
    let pk = db.schema().pk_and_sequence_for("ex").await.unwrap();
    check("L273", &pk.as_ref().map(|p| p.column.clone()));
    check("L274", &sequence(&pk));
    drop_example(db).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_pk_and_sequence_for_with_non_standard_primary_key(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    example(db, "code serial primary key").await;
    let pk = db.schema().pk_and_sequence_for("ex").await.unwrap();
    check("L281", &pk.as_ref().map(|p| p.column.clone()));
    check("L282", &sequence(&pk));
    drop_example(db).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_pk_and_sequence_for_returns_nil_if_no_seq()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    example(db, "id integer primary key").await;
    check(
        "L288",
        &sequence(&db.schema().pk_and_sequence_for("ex").await.unwrap()),
    );
    drop_example(db).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_pk_and_sequence_for_returns_nil_if_no_pk() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    example(db, "id integer").await;
    check(
        "L294",
        &sequence(&db.schema().pk_and_sequence_for("ex").await.unwrap()),
    );
    drop_example(db).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_pk_and_sequence_for_returns_nil_if_table_not_found(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    check(
        "L299",
        &sequence(
            &db.schema()
                .pk_and_sequence_for("unobtainium")
                .await
                .unwrap(),
        ),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_default_sequence_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    check(
        "L255",
        &db.schema()
            .default_sequence_name("accounts", "id")
            .await
            .unwrap(),
    );
    check(
        "L258",
        &db.schema()
            .default_sequence_name("accounts", "id")
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_default_sequence_name_bad_table() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    check(
        "L263",
        &db.schema()
            .default_sequence_name("zomg", "id")
            .await
            .unwrap(),
    );
    check(
        "L266",
        &db.schema()
            .default_sequence_name("zomg", "id")
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_serial_sequence() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    check(
        "L244",
        &db.schema().serial_sequence("accounts", "id").await.unwrap(),
    );
    // `assert_raises(StatementInvalid) { serial_sequence("zomg", "id") }`; the error's pool is a Rails object (opaque).
    check_err("L247", &db.schema().serial_sequence("zomg", "id").await);
}
