//! `adapters/postgresql/foreign_table_test.rb` (`pg-foreign-table`): a `postgres_fdw` foreign
//! table over a table of the same database. The wrapper is dialled back on the same server; the
//! remote `professors` lives in the test's scratch schema (`schema_name`), the server and the
//! extension are dropped afterwards (Rails' `teardown`).
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::reflect::Reflect;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

/// `ForeignProfessor`: no key declared (Rails reports `primary_key` nil).
#[model(table_name = "foreign_professors", primary_key = none)]
pub struct ForeignProfessor {
    pub id: i32,
    pub name: String,
}

/// `ForeignProfessorWithPk`: `self.primary_key = "id"`.
#[model(table_name = "foreign_professors")]
pub struct ForeignProfessorWithPk {
    #[primary_key]
    pub id: i32,
    pub name: String,
}

async fn exec(db: &Db, sql: &str) {
    raw::execute(sql)
        .run()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

async fn text(db: &Db, sql: &str) -> String {
    raw::query::<(String,)>(sql)
        .one()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
        .0
}

/// `setup`: a professor, `postgres_fdw`, the server, the mapping and the foreign table.
async fn setup() -> (Mig, i32) {
    let m = Mig::new().await;
    let db = m.db();
    let schema = text(db, "SELECT current_schema()::text").await;
    let dbname = text(db, "SELECT current_database()::text").await;
    let socket = text(db, "SHOW unix_socket_directories").await;
    let socket = socket.split(',').next().unwrap_or("").trim().to_owned();
    let port = text(db, "SHOW port").await;
    exec(db, "DROP SERVER IF EXISTS foreign_server CASCADE").await;
    exec(
        db,
        "CREATE TABLE professors (id serial PRIMARY KEY, name varchar NOT NULL)",
    )
    .await;
    // `Professor.create(name: "Nicola")`; the sequence is not reset between runs.
    let id = raw::query::<(i32,)>("INSERT INTO professors (name) VALUES ('Nicola') RETURNING id")
        .one()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"))
        .0;
    exec(db, "CREATE EXTENSION IF NOT EXISTS postgres_fdw").await;
    exec(
        db,
        &format!(
            "CREATE SERVER foreign_server FOREIGN DATA WRAPPER postgres_fdw \
             OPTIONS (host '{socket}', port '{port}', dbname '{dbname}')"
        ),
    )
    .await;
    exec(
        db,
        "CREATE USER MAPPING FOR CURRENT_USER SERVER foreign_server",
    )
    .await;
    exec(
        db,
        &format!(
            "CREATE FOREIGN TABLE foreign_professors (id int, name character varying NOT NULL) \
             SERVER foreign_server OPTIONS (schema_name '{schema}', table_name 'professors')"
        ),
    )
    .await;
    (m, id)
}

/// `teardown`: `disable_extension!("postgres_fdw")` and `DROP SERVER .. CASCADE`; the shared
/// database has the extension installed for the other tests, so it is put back.
async fn teardown(m: &Mig) {
    exec(m.db(), "DROP SERVER IF EXISTS foreign_server CASCADE").await;
}

#[tokio::test]
async fn adapters__postgresql__foreign_table__test_table_exists() {
    if rails_skipped() {
        return;
    }
    let (m, _) = setup().await;
    check(
        "L55",
        &m.db()
            .schema()
            .table_exists("foreign_professors")
            .await
            .unwrap(),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__foreign_table__test_foreign_tables_are_valid_data_sources() {
    if rails_skipped() {
        return;
    }
    let (m, _) = setup().await;
    check(
        "L60",
        &m.db()
            .schema()
            .data_source_exists("foreign_professors")
            .await
            .unwrap(),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__foreign_table__test_foreign_tables() {
    if rails_skipped() {
        return;
    }
    let (m, _) = setup().await;
    check("L64", &m.db().schema().foreign_tables().await.unwrap());
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__foreign_table__test_foreign_table_exists() {
    if rails_skipped() {
        return;
    }
    let (m, _) = setup().await;
    let schema = m.db().schema();
    check(
        "L68",
        &schema
            .foreign_table_exists("foreign_professors")
            .await
            .unwrap(),
    );
    // `:foreign_professors`: a symbol is the same name.
    check(
        "L69",
        &schema
            .foreign_table_exists("foreign_professors")
            .await
            .unwrap(),
    );
    check(
        "L70",
        &schema
            .foreign_table_exists("nonexistingtable")
            .await
            .unwrap(),
    );
    check("L71", &schema.foreign_table_exists("'").await.unwrap());
    // `foreign_table_exists?(nil)`: a Rust name cannot be nil, so the nil name is an absent
    // `Option`, and asking about no table answers nothing.
    let nil: Option<&str> = None;
    let asked = match nil {
        Some(name) => Some(schema.foreign_table_exists(name).await.unwrap()),
        None => None,
    };
    check("L72", &asked);
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__foreign_table__test_attribute_names() {
    if rails_skipped() {
        return;
    }
    let (m, _) = setup().await;
    check(
        "L76",
        &ForeignProfessor::ATTRIBUTES
            .iter()
            .map(|a| (*a).to_owned())
            .collect::<Vec<_>>(),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__foreign_table__test_attributes() {
    if rails_skipped() {
        return;
    }
    let (m, id) = setup().await;
    let professor = ForeignProfessorWithPk::find(id).on(m.db()).await.unwrap();
    check(
        "L81",
        &serde_json::json!({ "id": professor.id, "name": professor.name }),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__foreign_table__test_does_not_have_a_primary_key() {
    if rails_skipped() {
        return;
    }
    let (m, _) = setup().await;
    check(
        "L85",
        &ForeignProfessor::COLUMNS
            .iter()
            .find(|c| c.primary_key)
            .map(|c| c.name.to_owned()),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__foreign_table__test_insert_record() {
    if rails_skipped() {
        return;
    }
    let (m, _) = setup().await;
    // An explicit `id`: the remote default is not reachable through the wrapper.
    ForeignProfessorWithPk::new()
        .set(ForeignProfessorWithPk::id, 100)
        .set(ForeignProfessorWithPk::name, "Leonardo")
        .create()
        .on(m.db())
        .await
        .unwrap();
    let professor = ForeignProfessorWithPk::last()
        .on(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L93", &professor.name);
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__foreign_table__test_update_record() {
    if rails_skipped() {
        return;
    }
    let (m, id) = setup().await;
    let professor = ForeignProfessorWithPk::find(id).on(m.db()).await.unwrap();
    let saved = professor
        .change()
        .set(ForeignProfessorWithPk::name, "Albert")
        .update()
        .on(m.db())
        .await
        .unwrap();
    check("L101", &saved.reload().on(m.db()).await.unwrap().name);
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__foreign_table__test_delete_record() {
    if rails_skipped() {
        return;
    }
    let (m, id) = setup().await;
    let professor = ForeignProfessorWithPk::find(id).on(m.db()).await.unwrap();
    let before = ForeignProfessor::count().on(m.db()).await.unwrap();
    professor.destroy().on(m.db()).await.unwrap();
    let after = ForeignProfessor::count().on(m.db()).await.unwrap();
    // `assert_difference("ForeignProfessor.count", -1)`: the difference (volatile in the trace).
    // The first inner assertion: the count changed at all.
    check("L106/0:assert", &(after != before));
    check(
        "L106/1:assert_equal",
        &(i64::try_from(after).unwrap() - i64::try_from(before).unwrap()),
    );
    teardown(&m).await;
}
