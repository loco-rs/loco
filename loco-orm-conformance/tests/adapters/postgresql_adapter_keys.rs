//! `adapters/postgresql/postgresql_adapter_test.rb`, the primary-key and sequence rows (D2716): `primary_key`,
//! `pk_and_sequence_for`, `serial_sequence`, `default_sequence_name` over Rails' `with_example_table`.
use loco_orm::raw;
use loco_orm::reflect::PkSequence;
use loco_orm_conformance::oracle::{check_err, check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `with_example_table(definition) { .. }`: `ex(definition)`, dropped after.
async fn example(db: &Db, definition: &str) {
    drop_example(db).await;
    raw::execute(&format!("CREATE TABLE ex({definition})"))
        .run()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("create ex: {e}"));
}

async fn drop_example(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS ex")
        .run()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("drop ex: {e}"));
}

const DEFAULT_DEFINITION: &str =
    "id serial primary key, number integer, data character varying(255)";

fn first(pk: Vec<String>) -> Option<String> {
    pk.into_iter().next()
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn sequence(pk: &Option<PkSequence>) -> Option<String> {
    let sequence = pk.as_ref()?.sequence.as_ref()?;
    Some(sequence.to_string())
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
    let error = db.schema().serial_sequence("zomg", "id").await;
    check_err("L247", &error);
    // `assert_equal @connection.pool, error.connection_pool`
    check_held(
        "L251",
        &["assert_equal"],
        error
            .as_ref()
            .err()
            .and_then(loco_orm::Error::connection_pool)
            == Some(db.pool_id(loco_orm::Role::Writing)),
    );
}

/// `pk_and_sequence_for` must pick the sequence the key owns even when `pg_depend` holds a row for another table's
/// sequence with the same `classid` number (D2726).
#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_pk_and_sequence_for_with_collision_pg_class_oid(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    for sql in [
        "DROP TABLE IF EXISTS ex, ex2",
        "create table ex(id serial primary key)",
        "create table ex2(id serial primary key)",
        "DELETE FROM pg_depend WHERE objid = 'ex_id_seq'::regclass AND refobjid = 'ex'::regclass AND deptype = 'a'",
        "INSERT INTO pg_depend VALUES('pg_attrdef'::regclass,'ex2_id_seq'::regclass,0,'pg_class'::regclass,'ex'::regclass,1,'a')",
        "INSERT INTO pg_depend VALUES('pg_class'::regclass,'ex_id_seq'::regclass,0,'pg_class'::regclass,'ex'::regclass,1,'a')",
    ] {
        raw::execute(sql)
            .run().on(db)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    let pk = db.schema().pk_and_sequence_for("ex").await.unwrap();
    // `PostgreSQL::Name.new("public", "ex_id_seq")`, recorded by its state (D3694).
    let name = pk.and_then(|p| p.sequence).map(|s| {
        serde_json::json!({
            "__object": "ActiveRecord::ConnectionAdapters::PostgreSQL::Name",
            "ivars": {
                "@schema": s.schema(),
                "@identifier": s.name(),
                "@parts": [s.schema(), s.name()],
            },
        })
    });
    check("L337", &name);
    for sql in [
        "DELETE FROM pg_depend WHERE objid = 'ex2_id_seq'::regclass AND refobjid = 'ex'::regclass AND deptype = 'a'",
        "DROP TABLE IF EXISTS ex, ex2",
    ] {
        raw::execute(sql).run().on(db).await.unwrap();
    }
}

/// `ex` with a column the database fills.
#[model(table_name = "ex")]
pub struct ExNumber {
    pub id: Id<ExNumber>,
    #[column(default)]
    pub number: i32,
}

/// A default Rails cannot parse (`(4 + 4) * 2 / 4`) is neither `default` nor `default_function`, yet the database still
/// fills it on insert.
#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_unparsed_defaults_are_at_least_set_when_saving(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    example(
        db,
        "id SERIAL PRIMARY KEY, number INTEGER NOT NULL DEFAULT (4 + 4) * 2 / 4",
    )
    .await;
    let columns = db.schema().columns("ex").await.unwrap();
    let number = columns.iter().find(|c| c.name == "number").unwrap();
    check("L661", &number.default_text().map(str::to_owned));
    check("L662", &number.default_function().map(str::to_owned));
    let first = loco_orm::write::NewRow::unsaved(ExNumber::new(), db)
        .await
        .unwrap();
    check("L665", &first.get(ExNumber::number));
    let saved = ExNumber::new().create().on(db).await.unwrap();
    check("L668", &saved.reload().on(db).await.unwrap().number);
    drop_example(db).await;
}
