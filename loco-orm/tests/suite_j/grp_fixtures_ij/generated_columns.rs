//! D951: virtual and stored generated columns in the migration DSL (Rails `t.virtual`),
//! read-only on write, reflected and dumped. SQLite always; PostgreSQL when `ORM_PG_URL` is
//! set (stored only below PostgreSQL 18, which added `VIRTUAL`).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, DumpOptions, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

const TABLE: &str = "gc_virtual_columns";

struct Create(bool);
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        let virtuals = self.0;
        s.create_table(TABLE, |t| {
            t.id();
            t.string("name").null();
            t.string("upper_name").generated("UPPER(name)").null();
            t.integer("column1").null();
            t.integer("column2").generated("column1 + 1").null();
            if virtuals {
                t.string("lower_name").virtual_as("LOWER(name)").null();
                t.string("mutated_name")
                    .virtual_as("REPLACE(name, 'l', 'L')")
                    .null();
            }
        });
    }
}

struct Later(bool);
impl Change for Later {
    fn change(&self, s: &mut Schema) {
        let virtuals = self.0;
        s.change_table(TABLE, |t| {
            t.integer("decr_column1").generated("column1 - 1").null();
            if virtuals {
                t.integer("incr_column1").virtual_as("column1 + 1").null();
            }
        });
    }
}

#[model(table_name = "gc_virtual_columns")]
pub struct VirtualColumn {
    pub id: Id<VirtualColumn>,
    pub name: Option<String>,
    #[column(generated)]
    pub upper_name: Option<String>,
    pub column1: Option<i32>,
    #[column(generated)]
    pub column2: Option<i32>,
}

async fn check(db: &Db, virtuals: bool) -> Result<()> {
    for t in [TABLE, "schema_migrations"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await?;
    }
    Migrator::new(
        db,
        Migrations::new()
            .add(20_260_201_000_001, "create", Create(virtuals))
            .add(20_260_201_000_002, "later", Later(virtuals)),
    )
    .up()
    .await?;

    // A full insert that names no generated column works, and the database fills them.
    let rec = VirtualColumn::new()
        .set(VirtualColumn::name, "Rails")
        .set(VirtualColumn::column1, 10)
        .create()
        .on(db)
        .await?;
    let read = VirtualColumn::find(rec.id).on(db).await?;
    assert_eq!(read.upper_name.as_deref(), Some("RAILS"));
    assert_eq!(read.column2, Some(11));
    let row = raw::query::<(Option<String>, Option<i64>, Option<i64>)>(&format!(
        "SELECT upper_name, column2, decr_column1 FROM {TABLE} WHERE id = {}",
        rec.id.get()
    ))
    .all()
    .on(db)
    .await?;
    assert_eq!(row, [(Some("RAILS".into()), Some(11), Some(9))]);

    // The model has no setter for a generated column; a copy leaves it for the database.
    let copy = VirtualColumn::new_from(&read).create().on(db).await?;
    // Rails' SQLite adapter does not read a generated column back after an insert (nil until a
    // reload); PostgreSQL returns it (D1904).
    let created = if db.dialect() == Dialect::Sqlite {
        None
    } else {
        Some("RAILS")
    };
    assert_eq!(copy.upper_name.as_deref(), created);
    assert_eq!(
        VirtualColumn::find(copy.id)
            .on(db)
            .await?
            .upper_name
            .as_deref(),
        Some("RAILS")
    );
    // A write to a generated column is refused by the database.
    for col in ["upper_name", "column2"] {
        let write = raw::execute(&format!("UPDATE {TABLE} SET {col} = NULL"))
            .run()
            .on(db)
            .await;
        assert!(write.is_err(), "{col} is read-only");
    }

    // Reflection: stored or virtual, with the expression.
    let table = db.schema().table(TABLE).await?.unwrap();
    let col = |n: &str| table.columns.iter().find(|c| c.name == n).unwrap().clone();
    let upper = col("upper_name");
    assert_eq!(
        upper
            .generated
            .as_deref()
            .map(str::to_lowercase)
            .as_deref()
            .map(|s| s.contains("upper")),
        Some(true)
    );
    assert!(!upper.generated_virtual);
    assert!(col("decr_column1").generated.is_some() && !col("decr_column1").generated_virtual);
    assert!(col("name").generated.is_none());
    if virtuals {
        let lower = col("lower_name");
        assert!(lower.generated.is_some() && lower.generated_virtual);
        let mutated = col("mutated_name");
        assert!(
            mutated.generated.as_deref().unwrap().contains("'l'"),
            "a comma in the definition"
        );
        assert!(col("incr_column1").generated_virtual);
        let sel = raw::query::<(Option<String>, Option<String>, Option<i64>)>(&format!(
            "SELECT lower_name, mutated_name, incr_column1 FROM {TABLE} ORDER BY id LIMIT 1"
        ))
        .all()
        .on(db)
        .await?;
        assert_eq!(
            sel,
            [(Some("rails".into()), Some("RaiLs".into()), Some(11))]
        );
    }

    // The dump writes each as the DSL that made it.
    let dump = db
        .dump_schema(&DumpOptions::new().only(&[TABLE]))
        .await?
        .render();
    assert!(dump.contains(".generated("), "{dump}");
    assert!(dump.contains("t.integer(\"column2\")"), "{dump}");
    if virtuals {
        assert!(
            dump.contains(".virtual_as(\"LOWER(name)\")")
                || dump.contains(".virtual_as(\"lower(name)\")"),
            "{dump}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    assert_eq!(db.dialect(), Dialect::Sqlite);
    check(&db, true).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("generated_columns: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    // PostgreSQL 18 added VIRTUAL generated columns.
    let version = raw::query::<(i64,)>("SELECT current_setting('server_version_num')::bigint")
        .all()
        .on(&db)
        .await?[0]
        .0;
    check(&db, version >= 180_000).await
}
