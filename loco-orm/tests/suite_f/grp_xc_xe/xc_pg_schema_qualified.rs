//! Deferred audit XC (D1834), `pg-schema-qualified`: the rows of Rails'
//! `adapters/postgresql/schema_test.rb` that no other test pins by behaviour:
//! `test_with_schema_prefixed_table_name`, `..._capitalized_table_name`, `test_with_schema_search_path`,
//! `test_without_schema_search_path`, `test_ignore_nil_schema_search_path`,
//! `test_where_with_qualified_schema_name`, `test_pluck_with_qualified_schema_name`,
//! `test_classes_with_qualified_schema_name`, `test_with_uppercase_index_name` and
//! `test_remove_index_when_schema_specified`. PostgreSQL only (`ORM_PG_URL`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
static SERIAL: scratch::Serial = scratch::Serial::new("xc_pg_schema_qualified_SERIAL");

use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Dialect};

const COLUMNS: [(&str, &str); 6] = [
    ("id", "integer"),
    ("name", "character varying(50)"),
    ("email", "character varying(50)"),
    ("description", "character varying(100)"),
    ("name_vector", "tsvector"),
    ("moment", "timestamp without time zone"),
];
const DDL_COLUMNS: &str = "id integer, name character varying(50), email character varying(50), \
    description character varying(100), name_vector tsvector, moment timestamp without time zone default now()";

#[model(table_name = "xc_sq.things")]
pub struct Thing1 {
    pub id: Id<Thing1>,
    pub name: String,
    pub email: String,
}
#[model(table_name = "xc_sq2.things")]
pub struct Thing2 {
    pub id: Id<Thing2>,
    pub name: String,
    pub email: String,
}
#[model(table_name = "xc_sq.\"things.table\"")]
pub struct Thing3 {
    pub id: Id<Thing3>,
    pub name: String,
    pub email: String,
}
#[model(table_name = "xc_sq.\"Things\"")]
pub struct Thing4 {
    pub id: Id<Thing4>,
    pub name: String,
    pub email: String,
}

struct Step(fn(&mut Schema));
impl Change for Step {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "the test values are small and in range"
)]
async fn up(db: &Db, f: fn(&mut Schema)) -> Result<()> {
    static NEXT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
    let base = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_micros() as i64;
    let v = 19_100_101_000_000
        + base % 1_000_000_000_000
        + NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Migrator::new(db, Migrations::new().add(v, "step", Step(f)))
        .up()
        .await
        .map(|_| ())
}

async fn columns(db: &Db, table: &str) -> Option<Vec<(String, String)>> {
    db.schema().table(table).await.unwrap().map(|t| {
        t.columns
            .iter()
            .map(|c| (c.name.clone(), c.sql_type.clone()))
            .collect()
    })
}

fn expected() -> Vec<(String, String)> {
    COLUMNS
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

async fn setup(db: &Db, models: bool) {
    let mut stmts = vec![
        "DROP SCHEMA IF EXISTS xc_sq CASCADE".to_owned(),
        "DROP SCHEMA IF EXISTS xc_sq2 CASCADE".to_owned(),
        "CREATE SCHEMA xc_sq".to_owned(),
        "CREATE SCHEMA xc_sq2".to_owned(),
    ];
    for t in ["things", "\"things.table\"", "\"Things\""] {
        stmts.push(format!("CREATE TABLE xc_sq.{t} ({DDL_COLUMNS})"));
    }
    stmts.push(format!("CREATE TABLE xc_sq2.things ({DDL_COLUMNS})"));
    for s in stmts {
        raw::execute(&s).run().on(db).await.unwrap();
    }
    if models {
        // The models carry `Id<_>` (bigint); Rails' `id integer` column is read by reflection only.
        for t in [
            "xc_sq.things",
            "xc_sq.\"things.table\"",
            "xc_sq.\"Things\"",
            "xc_sq2.things",
        ] {
            raw::execute(&format!("ALTER TABLE {t} ALTER COLUMN id TYPE bigint"))
                .run()
                .on(db)
                .await
                .unwrap();
        }
    }
}

#[tokio::test]
async fn schema_qualified_reflection_and_search_path() {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let _serial = SERIAL.lock().await;
    let db = Db::connect(&url).await.unwrap();
    setup(&db, false).await;

    // test_with_schema_prefixed_table_name / ..._capitalized_table_name
    assert_eq!(columns(&db, "xc_sq.things").await.unwrap(), expected());
    assert_eq!(columns(&db, "xc_sq.\"Things\"").await.unwrap(), expected());

    // test_without_schema_search_path: `things` is in no schema on the default path.
    assert!(columns(&db, "things").await.is_none());

    // test_with_schema_search_path: the same unqualified name, now found.
    let on_path = Db::connect_with(ConnectOptions::new(url.clone()).schema_search_path(&["xc_sq"]))
        .await
        .unwrap();
    assert_eq!(columns(&on_path, "things").await.unwrap(), expected());

    // test_ignore_nil_schema_search_path: an empty list changes nothing.
    let nil = Db::connect_with(ConnectOptions::new(url.clone()).schema_search_path(&[]))
        .await
        .unwrap();
    assert!(columns(&nil, "things").await.is_none());
    assert_eq!(columns(&nil, "xc_sq.things").await.unwrap(), expected());

    // test_with_uppercase_index_name: removed by its bare name, table unqualified, on the path.
    raw::execute("CREATE INDEX \"things_Index\" ON xc_sq.things (name)")
        .run()
        .on(&db)
        .await
        .unwrap();
    up(&on_path, |s| {
        s.remove_index("things", "name").name("things_Index");
    })
    .await
    .unwrap();
    assert!(!db
        .schema()
        .index_name_exists("xc_sq.things", "things_Index")
        .await
        .unwrap());

    // test_remove_index_when_schema_specified: schema on the table; schema on the index name.
    for (table, name) in [("xc_sq.things", "things_Index")] {
        raw::execute("CREATE INDEX \"things_Index\" ON xc_sq.things (name)")
            .run()
            .on(&db)
            .await
            .unwrap();
        let (t, n) = (table.to_owned(), name.to_owned());
        let step: fn(&mut Schema) = |s| {
            s.remove_index("xc_sq.things", "name").name("things_Index");
        };
        let _ = (t, n);
        up(&db, step).await.unwrap();
        assert!(!db
            .schema()
            .index_name_exists("xc_sq.things", "things_Index")
            .await
            .unwrap());
    }
    raw::execute("CREATE INDEX \"things_Index\" ON xc_sq.things (name)")
        .run()
        .on(&db)
        .await
        .unwrap();
    up(&db, |s| {
        s.remove_index("xc_sq.things", "name")
            .name("xc_sq.things_Index");
    })
    .await
    .unwrap();
    assert!(!db
        .schema()
        .index_name_exists("xc_sq.things", "things_Index")
        .await
        .unwrap());
    // The index is in xc_sq; naming xc_sq2 on the table and xc_sq on the name is refused.
    raw::execute("CREATE INDEX \"things_Index\" ON xc_sq.things (name)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let mismatch = up(&db, |s| {
        s.remove_index("xc_sq2.things", "name")
            .name("xc_sq.things_Index");
    })
    .await;
    assert!(mismatch.is_err(), "{mismatch:?}");
    assert!(db
        .schema()
        .index_name_exists("xc_sq.things", "things_Index")
        .await
        .unwrap());

    raw::execute("DROP SCHEMA xc_sq CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP SCHEMA xc_sq2 CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn schema_qualified_models_where_pluck_and_counts() {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let _serial = SERIAL.lock().await;
    let db = Db::connect(&url).await.unwrap();
    setup(&db, true).await;

    // test_where_with_qualified_schema_name / test_pluck_with_qualified_schema_name: the column
    // carries its schema-qualified table.
    let sql = Thing1::query()
        .filter(Thing1::name.eq("thing1"))
        .to_sql(Dialect::Postgres)
        .unwrap();
    assert!(sql.contains(r#""xc_sq"."things"."name""#), "{sql}");
    Thing1::new()
        .set(Thing1::id, Id::new(1))
        .set(Thing1::name, "thing1")
        .set(Thing1::email, "thing1@localhost")
        .create()
        .on(&db)
        .await
        .unwrap();
    let names: Vec<String> = Thing1::query()
        .filter(Thing1::name.eq("thing1"))
        .all()
        .on(&db)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(names, ["thing1"]);
    let plucked = Thing1::query()
        .select(Thing1::name)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(plucked, ["thing1"]);
    raw::execute("DELETE FROM xc_sq.things")
        .run()
        .on(&db)
        .await
        .unwrap();

    // test_classes_with_qualified_schema_name: four models, four tables, counted one by one.
    assert_eq!(Thing1::query().count().on(&db).await.unwrap(), 0);
    assert_eq!(Thing2::query().count().on(&db).await.unwrap(), 0);
    assert_eq!(Thing3::query().count().on(&db).await.unwrap(), 0);
    assert_eq!(Thing4::query().count().on(&db).await.unwrap(), 0);
    Thing1::new()
        .set(Thing1::id, Id::new(1))
        .set(Thing1::name, "thing1")
        .set(Thing1::email, "e")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        [
            Thing1::query().count().on(&db).await.unwrap(),
            Thing2::query().count().on(&db).await.unwrap(),
            Thing3::query().count().on(&db).await.unwrap(),
            Thing4::query().count().on(&db).await.unwrap()
        ],
        [1, 0, 0, 0]
    );
    Thing2::new()
        .set(Thing2::id, Id::new(1))
        .set(Thing2::name, "thing1")
        .set(Thing2::email, "e")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        [
            Thing1::query().count().on(&db).await.unwrap(),
            Thing2::query().count().on(&db).await.unwrap(),
            Thing3::query().count().on(&db).await.unwrap(),
            Thing4::query().count().on(&db).await.unwrap()
        ],
        [1, 1, 0, 0]
    );
    Thing3::new()
        .set(Thing3::id, Id::new(1))
        .set(Thing3::name, "thing1")
        .set(Thing3::email, "e")
        .create()
        .on(&db)
        .await
        .unwrap();
    Thing4::new()
        .set(Thing4::id, Id::new(1))
        .set(Thing4::name, "thing1")
        .set(Thing4::email, "e")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        [
            Thing1::query().count().on(&db).await.unwrap(),
            Thing2::query().count().on(&db).await.unwrap(),
            Thing3::query().count().on(&db).await.unwrap(),
            Thing4::query().count().on(&db).await.unwrap()
        ],
        [1, 1, 1, 1]
    );
    raw::execute("DROP SCHEMA xc_sq CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP SCHEMA xc_sq2 CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
}
