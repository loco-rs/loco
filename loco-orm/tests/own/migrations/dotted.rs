//! A table whose own name holds a dot, and a schema whose name does, are read back like any other.
use loco_orm::fixtures::rows::Rows;
use loco_orm::migrate::{prelude::*, DumpOptions};
use loco_orm::{prelude::*, raw, Db, Reflect};

use super::common::{pg, sqlite};
use super::{run, up};

#[model(table_name = "\"app.books\"")]
pub struct Dotted {
    pub id: Id<Dotted>,
    pub sku: String,
    pub qty: i64,
}

async fn worlds(name: &str) -> Vec<Db> {
    let mut dbs = vec![sqlite().await];
    dbs.extend(pg(name).await);
    for db in &dbs {
        up(db, 1, |s| {
            s.create_table("\"app.books\"", |t| {
                t.id();
                t.string("sku");
                t.bigint("qty");
                t.string("extra").null();
                t.index("sku").unique().name("by_sku");
            });
        })
        .await
        .unwrap();
    }
    dbs
}

#[tokio::test]
async fn a_table_with_a_dot_in_its_name_is_read_back() {
    for db in worlds("own_mg_dotted").await {
        let schema = db.schema();
        let names = |columns: Vec<loco_orm::reflect::DbColumn>| {
            columns.into_iter().map(|c| c.name).collect::<Vec<_>>()
        };
        let columns = schema.columns_of::<Dotted>().await.unwrap();
        assert_eq!(names(columns), ["id", "sku", "qty", "extra"]);
        assert_eq!(schema.primary_key_of::<Dotted>().await.unwrap(), ["id"]);
        let indexes = schema.indexes_of::<Dotted>().await.unwrap();
        assert_eq!(indexes.len(), 1);
        assert_eq!(indexes[0].name, "by_sku");
        assert!(schema.table_exists_of::<Dotted>().await.unwrap());
        assert!(schema.column_exists_of(Dotted::qty).await.unwrap());
        assert!(schema.index_exists_of(Dotted::sku).await.unwrap());
        assert!(!schema.table_exists("\"app.pens\"").await.unwrap());
    }
}

#[tokio::test]
async fn an_upsert_finds_the_index_of_a_table_with_a_dot_in_its_name() {
    for db in worlds("own_mg_dotted_up").await {
        for qty in [1, 2] {
            let row = Dotted::new().set(Dotted::sku, "pen").set(Dotted::qty, qty);
            Dotted::upsert(row)
                .on_conflict(Dotted::sku)
                .update_all_columns()
                .run()
                .on(&db)
                .await
                .unwrap();
        }
        let mut left = Dotted::all().on(&db).await.unwrap();
        assert_eq!(left.len(), 1);
        let one = left.remove(0);
        assert_eq!(one.qty, 2);
        let same = Dotted::new()
            .set(Dotted::id, one.id)
            .set(Dotted::sku, "cup")
            .set(Dotted::qty, 3);
        Dotted::upsert(same)
            .on_conflict(Dotted::id)
            .update_all_columns()
            .run()
            .on(&db)
            .await
            .unwrap();
        let left = Dotted::all().on(&db).await.unwrap();
        assert_eq!((left.len(), left[0].sku.as_str()), (1, "cup"));
        run(&db, "UPDATE \"app.books\" SET extra = 'x'").await;
        assert!(Rows::hold::<Dotted>(&db, "extra").await.unwrap());
    }
}

#[tokio::test]
async fn a_schema_with_a_dot_in_its_name_is_not_mixed_up() {
    let Some(db) = pg("own_mg_dotted_in").await else {
        return;
    };
    raw::execute("DROP SCHEMA IF EXISTS \"own.mg\" CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    run(&db, "CREATE SCHEMA \"own.mg\"").await;
    run(
        &db,
        "CREATE TABLE \"own.mg\".\"app.pens\" (ink text PRIMARY KEY)",
    )
    .await;
    let schema = db.schema();
    let table = "\"own.mg\".\"app.pens\"";
    assert!(schema.table_exists(table).await.unwrap());
    assert_eq!(schema.columns(table).await.unwrap().len(), 1);
    assert_eq!(schema.primary_key(table).await.unwrap(), ["ink"]);
    run(&db, "DROP SCHEMA \"own.mg\" CASCADE").await;
}

#[tokio::test]
async fn a_dump_names_a_table_with_a_dot_as_one_name() {
    for db in worlds("own_mg_dotted_dump").await {
        let text = db.dump_schema(&DumpOptions::new()).await.unwrap().render();
        assert!(
            text.contains(r#""\"app.books\"""#) || text.contains(r##"r#""app.books""#"##),
            "{text}"
        );
    }
}

#[tokio::test]
async fn a_line_break_in_a_name_does_not_end_the_comment_of_a_plan() {
    struct Nothing;
    impl Change for Nothing {
        fn change(&self, _: &mut Schema) {}
    }
    let db = sqlite().await;
    let all = Migrations::new().add(1, "a\nDROP TABLE books", Nothing);
    let plan = Migrator::new(&db, all)
        .plan(Direction::Up, Dialect::Sqlite)
        .unwrap();
    assert!(plan[0].starts_with("-- 1 a DROP TABLE books"), "{plan:?}");
}
