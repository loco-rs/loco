//! PostgreSQL schema DDL run live (AH, D2050): Rails' `adapters/postgresql/schema_test.rb`
//! `create_schema` / `drop_schema` / `rename_schema` family, plus renames, index removal and
//! foreign keys across schemas. PostgreSQL only (`ORM_PG_URL`); skips without it.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::raw;

struct Step(fn(&mut Schema));
impl Change for Step {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

async fn db() -> Option<Db> {
    let url = crate::common::pg_url().ok()?;
    Some(Db::connect(&url).await.unwrap())
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "the test values are small and in range"
)]
async fn up(db: &Db, f: fn(&mut Schema)) -> Result<()> {
    // A fresh version per call (and per run) so the recorder never skips a step.
    static NEXT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
    let base = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_micros() as i64;
    let v = 19_000_101_000_000
        + base % 1_000_000_000_000
        + NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Migrator::new(db, Migrations::new().add(v, "step", Step(f)))
        .up()
        .await
        .map(|_| ())
}

async fn clean(db: &Db, names: &[&str]) {
    for n in names {
        raw::execute(&format!("DROP SCHEMA IF EXISTS {n} CASCADE"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

async fn has(db: &Db, name: &str) -> bool {
    db.schema()
        .schema_names()
        .await
        .unwrap()
        .iter()
        .any(|s| s == name)
}

#[tokio::test]
async fn create_and_drop_schema_live() {
    let Some(db) = db().await else { return };
    clean(&db, &["ah_s1", "ah_s2"]).await;
    up(&db, |s| s.create_schema("ah_s1")).await.unwrap();
    assert!(has(&db, "ah_s1").await);
    // Existing schema raises; if_not_exists is a no-op; force recreates.
    assert!(up(&db, |s| s.create_schema("ah_s1")).await.is_err());
    up(&db, |s| s.create_schema_if_not_exists("ah_s1"))
        .await
        .unwrap();
    raw::execute("CREATE TABLE ah_s1.t (id int)")
        .run()
        .on(&db)
        .await
        .unwrap();
    up(&db, |s| s.create_schema_force("ah_s1")).await.unwrap();
    assert!(!db.schema().table_exists("ah_s1.t").await.unwrap());
    // Rails rejects force together with if_not_exists.
    assert!(up(&db, |s| s.create_schema_with("ah_s2", true, true))
        .await
        .is_err());
    assert!(!has(&db, "ah_s2").await);
    up(&db, |s| s.drop_schema("ah_s1")).await.unwrap();
    assert!(!has(&db, "ah_s1").await);
    assert!(up(&db, |s| s.drop_schema("ah_s1")).await.is_err());
    up(&db, |s| s.drop_schema_if_exists("ah_s1")).await.unwrap();
    clean(&db, &["ah_s1", "ah_s2"]).await;
}

#[tokio::test]
async fn rename_schema_live() {
    let Some(db) = db().await else { return };
    clean(&db, &["ah_r1", "ah_r2", "ah_r3"]).await;
    up(&db, |s| s.create_schema("ah_r1")).await.unwrap();
    up(&db, |s| s.rename_schema("ah_r1", "ah_r2"))
        .await
        .unwrap();
    assert!(has(&db, "ah_r2").await && !has(&db, "ah_r1").await);
    assert!(up(&db, |s| s.rename_schema("ah_r1", "ah_r3"))
        .await
        .is_err());
    up(&db, |s| s.create_schema("ah_r3")).await.unwrap();
    assert!(up(&db, |s| s.rename_schema("ah_r2", "ah_r3"))
        .await
        .is_err());
    clean(&db, &["ah_r1", "ah_r2", "ah_r3"]).await;
}

#[tokio::test]
async fn tables_indexes_and_keys_across_schemas() {
    let Some(db) = db().await else { return };
    clean(&db, &["ah_x1", "ah_x2"]).await;
    up(&db, |s| {
        s.create_schema("ah_x1");
        s.create_schema("ah_x2");
        s.create_table("ah_x1.parents", |t| {
            t.id();
            t.string("name");
        });
        s.create_table("ah_x2.kids", |t| {
            t.id();
            t.integer("parent_id");
        });
    })
    .await
    .unwrap();
    up(&db, |s| {
        s.add_foreign_key("ah_x2.kids", "ah_x1.parents")
            .column("parent_id");
        s.add_index("ah_x1.parents", "name").name("ah_Upper_idx");
    })
    .await
    .unwrap();
    assert_eq!(
        db.schema().foreign_keys("ah_x2.kids").await.unwrap().len(),
        1
    );
    assert!(db
        .schema()
        .index_name_exists("ah_x1.parents", "ah_Upper_idx")
        .await
        .unwrap());
    up(&db, |s| {
        s.rename_index("ah_x1.parents", "ah_Upper_idx", "ah_lower_idx");
    })
    .await
    .unwrap();
    assert!(db
        .schema()
        .index_name_exists("ah_x1.parents", "ah_lower_idx")
        .await
        .unwrap());
    up(&db, |s| {
        s.remove_index("ah_x1.parents", "name").name("ah_lower_idx");
    })
    .await
    .unwrap();
    assert!(!db
        .schema()
        .index_name_exists("ah_x1.parents", "ah_lower_idx")
        .await
        .unwrap());
    up(&db, |s| s.rename_table("ah_x1.parents", "ah_x1.elders"))
        .await
        .unwrap();
    assert!(db.schema().table_exists("ah_x1.elders").await.unwrap());
    assert!(!db.schema().table_exists("ah_x1.parents").await.unwrap());
    clean(&db, &["ah_x1", "ah_x2"]).await;
}

mod qualified {
    use loco_orm::prelude::*;

    #[model(table_name = "ah_q1.things")]
    pub struct Thing {
        pub id: Id<Thing>,
        pub name: String,
    }
}

/// `test_active_record_basics` / `test_classes_with_qualified_schema_name`: a model whose table
/// names its schema creates, finds, updates and destroys, with the schema in every statement.
#[tokio::test]
async fn qualified_model_basics() {
    use qualified::Thing;
    let Some(db) = db().await else { return };
    clean(&db, &["ah_q1"]).await;
    raw::execute(
        "CREATE SCHEMA ah_q1 CREATE TABLE things (id bigserial primary key, name varchar(50))",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let a = Thing::new()
        .set(Thing::name, "thing1")
        .create()
        .on(&db)
        .await
        .unwrap();
    Thing::new()
        .set(Thing::name, "thing2")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(Thing::count().on(&db).await.unwrap(), 2);
    assert_eq!(Thing::find(a.id).on(&db).await.unwrap().name, "thing1");
    let a = a
        .change()
        .set(Thing::name, "renamed")
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(a.reload().on(&db).await.unwrap().name, "renamed");
    a.destroy().on(&db).await.unwrap();
    assert_eq!(Thing::count().on(&db).await.unwrap(), 1);
    let sql = Thing::query().to_sql(loco_orm::Dialect::Postgres).unwrap();
    assert!(sql.contains(r#"FROM "ah_q1"."things""#), "{sql}");
    clean(&db, &["ah_q1"]).await;
}
