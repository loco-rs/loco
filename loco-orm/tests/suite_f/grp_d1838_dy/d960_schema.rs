//! D960: PG value types as migration columns, plus the three schema features the type bucket
//! names: serial/identity keys, collations and generated columns. SQLite always, Postgres when
//! `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::migrate::{Change, Collation, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

struct Plain;
impl Change for Plain {
    fn change(&self, s: &mut Schema) {
        s.create_table("d960_s_people", |t| {
            t.id();
            t.string("given");
            t.string("family");
            t.string("handle").collation(Collation::NoCase).null();
            t.string("exact").collation(Collation::Binary).null();
            t.integer("qty").default(2);
            t.integer("price").default(5);
            t.integer("total").generated("qty * price").null();
            t.string("fullname")
                .generated("given || ' ' || family")
                .null();
        });
    }
}

struct Typed;
impl Change for Typed {
    fn change(&self, s: &mut Schema) {
        s.create_table("d960_s_typed", |t| {
            t.id();
            t.int4range("a").null();
            t.int8range("b").null();
            t.numrange("c").null();
            t.daterange("d").null();
            t.tsrange("e").null();
            t.tstzrange("f").null();
            t.point("g").null();
            t.line("h").null();
            t.lseg("i").null();
            t.box_("j").null();
            t.path("k").null();
            t.polygon("l").null();
            t.circle("m").null();
            t.money("n").null();
            t.inet("o").null();
            t.cidr("p").null();
            t.macaddr("q").null();
            t.interval("iv").null();
        });
    }
}

#[model(table_name = "d960_s_people")]
pub struct Person {
    pub id: Id<Person>,
    pub given: String,
    pub family: String,
    pub handle: Option<String>,
    pub exact: Option<String>,
    pub qty: i32,
    pub price: i32,
    pub total: Option<i32>,
    pub fullname: Option<String>,
}

async fn clean(db: &Db) -> Result<()> {
    for table in ["d960_s_people", "d960_s_typed"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(db)
            .await?;
    }
    raw::execute("DROP TABLE IF EXISTS schema_migrations")
        .run()
        .on(db)
        .await
        .ok();
    Ok(())
}

async fn serial_collation_generated(db: &Db) -> Result<()> {
    clean(db).await?;
    Migrator::new(
        db,
        Migrations::new().add(20_260_101_000_001, "plain", Plain),
    )
    .up()
    .await?;
    // Serial/identity: the database fills the key, in order.
    for (given, family, handle, exact) in [
        ("Ada", "Lovelace", "Ada", "Ada"),
        ("Alan", "Turing", "ALAN", "alan"),
    ] {
        raw::execute(&format!(
            "INSERT INTO d960_s_people (given, family, handle, exact) VALUES ('{given}', '{family}', '{handle}', '{exact}')"
        ))
        .run().on(db)
        .await?;
    }
    let people = Person::query().order(Person::id.asc()).all().on(db).await?;
    let (a, b) = (people[0].clone(), people[1].clone());
    assert_eq!(*b.id.get(), *a.id.get() + 1);
    let table = db.schema().table("d960_s_people").await?.unwrap();
    let id = table.columns.iter().find(|c| c.name == "id").unwrap();
    assert!(id.identity && id.primary_key);
    // Generated columns compute, are read-only and are reflected.
    assert_eq!(
        (b.total, a.fullname.as_deref()),
        (Some(10), Some("Ada Lovelace"))
    );
    let generated: Vec<_> = table
        .columns
        .iter()
        .filter(|c| c.generated.is_some())
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(generated, ["total", "fullname"]);
    let id_a = *a.id.get();
    let write = raw::execute(&format!(
        "UPDATE d960_s_people SET total = 1 WHERE id = {id_a}"
    ))
    .run()
    .on(db)
    .await;
    assert!(write.is_err(), "a generated column cannot be written");
    raw::execute(&format!(
        "UPDATE d960_s_people SET qty = 7 WHERE id = {id_a}"
    ))
    .run()
    .on(db)
    .await?;
    assert_eq!(Person::find(a.id).on(db).await?.total, Some(35));
    // Collation: NOCASE finds 'Ada' for 'ada' on SQLite; Postgres has no NOCASE (Unsupported),
    // so the typed column keeps its collation only where the dialect has one.
    let hits = Person::query()
        .filter(Person::handle.eq("alan"))
        .count()
        .on(db)
        .await?;
    assert_eq!(hits, 1, "NOCASE column compares case-insensitively");
    let exact = Person::query()
        .filter(Person::exact.eq("Alan"))
        .count()
        .on(db)
        .await?;
    assert_eq!(exact, 0, "BINARY column compares exactly");
    Ok(())
}

#[tokio::test]
async fn sqlite_schema_features() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    serial_collation_generated(&db).await?;
    // PG value types are refused as migration columns.
    let err = Migrator::new(
        &db,
        Migrations::new().add(20_260_101_000_002, "typed", Typed),
    )
    .up()
    .await
    .unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("unsupported")
            || err.to_string().contains("not supported"),
        "{err}"
    );
    Ok(())
}

#[tokio::test]
async fn postgres_schema_features() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    assert_eq!(db.dialect(), Dialect::Postgres);
    // Collation::NoCase has no PG spelling; the plain schema drops it for the PG run.
    clean(&db).await?;
    struct PgPlain;
    impl Change for PgPlain {
        fn change(&self, s: &mut Schema) {
            s.create_table("d960_s_people", |t| {
                t.id();
                t.string("given");
                t.string("family");
                t.string("handle")
                    .collation(Collation::Named("C".into()))
                    .null();
                t.string("exact").collation(Collation::Binary).null();
                t.integer("qty").default(2);
                t.integer("price").default(5);
                t.integer("total").generated("qty * price").null();
                t.string("fullname")
                    .generated("given || ' ' || family")
                    .null();
            });
        }
    }
    let err = Migrator::new(
        &db,
        Migrations::new().add(20_260_101_000_001, "plain", Plain),
    )
    .up()
    .await
    .unwrap_err();
    assert!(err.to_string().contains("NoCase"), "{err}");
    clean(&db).await?;
    Migrator::new(
        &db,
        Migrations::new().add(20_260_101_000_001, "plain", PgPlain),
    )
    .up()
    .await?;
    raw::execute("INSERT INTO d960_s_people (given, family, handle, exact) VALUES ('Ada', 'Lovelace', 'Ada', 'Ada')")
        .run().on(&db)
        .await?;
    let a = Person::query().all().on(&db).await?.remove(0);
    assert_eq!(a.total, Some(10));
    let id_a = *a.id.get();
    assert!(raw::execute(&format!(
        "UPDATE d960_s_people SET total = 1 WHERE id = {id_a}"
    ))
    .run()
    .on(&db)
    .await
    .is_err());
    // A "C"-collated column compares by bytes.
    assert_eq!(
        Person::query()
            .filter(Person::handle.eq("ada"))
            .count()
            .on(&db)
            .await?,
        0
    );
    // Every PG type is a migration column and reads back by name.
    Migrator::new(
        &db,
        Migrations::new().add(20_260_101_000_002, "typed", Typed),
    )
    .up()
    .await?;
    let table = db.schema().table("d960_s_typed").await?.unwrap();
    let names: Vec<_> = table.columns.iter().map(|c| c.sql_type.as_str()).collect();
    for expected in [
        "int4range",
        "int8range",
        "numrange",
        "daterange",
        "tsrange",
        "tstzrange",
        "point",
        "line",
        "lseg",
        "box",
        "path",
        "polygon",
        "circle",
        "money",
        "inet",
        "cidr",
        "macaddr",
    ] {
        assert!(names.contains(&expected), "{expected} in {names:?}");
    }
    clean(&db).await
}
