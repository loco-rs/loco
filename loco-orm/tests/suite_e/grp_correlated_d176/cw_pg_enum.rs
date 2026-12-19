//! PostgreSQL native enum columns (`activerecord/test/cases/adapters/postgresql/enum_test.rb`),
//! the rows expressible with today's API. PostgreSQL only (SQLite has no enum types): runs when
//! `ORM_PG_URL` is set, else prints a skip.
//!
//! The typed rows use `#[db_enum(native = "..")]` (IN D782): writes cast to the type, reads
//! decode the label. `drop_enum`, schema scoping and the migrations are `pg_enum_ddl.rs`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::reflect::DbDefault;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::DbEnum;

/// Rails `enum :current_mood, { sad: "sad", okay: "ok", happy: "happy" }`.
#[db_enum]
pub enum Mood {
    #[stored("sad")]
    Sad,
    #[stored("ok")]
    Okay,
    #[stored("happy")]
    Happy,
}

/// The same enum on a native PostgreSQL `CREATE TYPE cw_mood_typed AS ENUM`.
#[db_enum(native = "cw_mood_typed")]
pub enum NativeMood {
    #[stored("sad")]
    Sad,
    #[stored("ok")]
    Okay,
    #[stored("happy")]
    Happy,
}

#[model(table_name = "cw_pg_enum_nil")]
pub struct NilMood {
    pub id: Id<NilMood>,
    pub current_mood: Option<Mood>,
}

#[model(table_name = "cw_pg_enum_typed")]
pub struct Typed {
    pub id: Id<Typed>,
    pub current_mood: Option<NativeMood>,
}

macro_rules! pg_db {
    () => {{
        let Ok(url) = crate::common::pg_url() else {
            eprintln!("cw_pg_enum: ORM_PG_URL is not set; the Postgres run is skipped");
            return;
        };
        Db::connect(&url).await.unwrap()
    }};
}

async fn exec(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

async fn setup(db: &Db, table: &str, ty: &str) {
    exec(db, &format!("DROP TABLE IF EXISTS {table} CASCADE")).await;
    exec(db, &format!("DROP TYPE IF EXISTS {ty} CASCADE")).await;
    exec(
        db,
        &format!("CREATE TYPE {ty} AS ENUM ('sad', 'ok', 'happy')"),
    )
    .await;
    exec(
        db,
        &format!("CREATE TABLE {table} (id bigserial PRIMARY KEY, current_mood {ty})"),
    )
    .await;
}

/// Rails `PostgresqlEnumTest#test_column` (`adapters/postgresql/enum_test.rb:39`): the column
/// reflects as the enum type by name, not an array.
#[tokio::test]
async fn test_column() {
    let db = pg_db!();
    setup(&db, "cw_pg_enum_column", "cw_mood_column").await;
    let cols = db.schema().columns("cw_pg_enum_column").await.unwrap();
    let col = cols.iter().find(|c| c.name == "current_mood").unwrap();
    assert_eq!(col.sql_type, "cw_mood_column");
    assert!(!col.array);
    assert!(col.null);
    exec(&db, "DROP TABLE cw_pg_enum_column").await;
    exec(&db, "DROP TYPE cw_mood_column").await;
}

/// Rails `test_enum_defaults` (`enum_test.rb:49`): the added column's default is `happy`. The
/// `new.good_mood` half needs a typed read (needs-API).
#[tokio::test]
async fn test_enum_defaults() {
    let db = pg_db!();
    setup(&db, "cw_pg_enum_defaults", "cw_mood_defaults").await;
    exec(
        &db,
        "ALTER TABLE cw_pg_enum_defaults ADD COLUMN good_mood cw_mood_defaults DEFAULT 'happy'",
    )
    .await;
    let cols = db.schema().columns("cw_pg_enum_defaults").await.unwrap();
    let col = cols.iter().find(|c| c.name == "good_mood").unwrap();
    assert_eq!(col.sql_type, "cw_mood_defaults");
    assert_eq!(col.default, Some(DbDefault::Literal("happy".to_owned())));
    exec(&db, "DROP TABLE cw_pg_enum_defaults").await;
    exec(&db, "DROP TYPE cw_mood_defaults").await;
}

/// Rails `test_invalid_enum_update` (`enum_test.rb:70`): an invalid value is rejected. The typed
/// `Mood` has no invalid variant (compile time), so the rejection is the database's (22P02) and
/// `from_db` of an unknown text is `None`; the row is unchanged.
#[tokio::test]
async fn test_invalid_enum_update() {
    let db = pg_db!();
    setup(&db, "cw_pg_enum_invalid", "cw_mood_invalid").await;
    exec(
        &db,
        "INSERT INTO cw_pg_enum_invalid (current_mood) VALUES ('sad')",
    )
    .await;
    let err = raw::execute("UPDATE cw_pg_enum_invalid SET current_mood = 'angry'")
        .run()
        .on(&db)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("invalid input value for enum"),
        "{err}"
    );
    assert_eq!(Mood::from_db("angry"), None);
    let left: Vec<String> =
        raw::query::<(String,)>("SELECT current_mood::text FROM cw_pg_enum_invalid")
            .all()
            .on(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.0)
            .collect();
    assert_eq!(left, ["sad"]);
    exec(&db, "DROP TABLE cw_pg_enum_invalid").await;
    exec(&db, "DROP TYPE cw_mood_invalid").await;
}

/// Rails `test_enum_type_cast` (`enum_test.rb:86`): assigning `:happy` reads back `"happy"`, and
/// the differently spelled variant (`okay` stored `ok`) maps both ways. In memory, no database.
#[tokio::test]
async fn test_enum_type_cast() {
    assert_eq!(Mood::Happy.as_db(), "happy");
    assert_eq!(Mood::Okay.as_db(), "ok");
    assert_eq!(Mood::from_db("ok"), Some(Mood::Okay));
    assert_eq!(<Mood as DbEnum>::VALUES, &["sad", "ok", "happy"]);
}

/// Rails `test_assigning_enum_to_nil` (`enum_test.rb:93`), the omitted-value half: a model with
/// no mood saves, reloads as `None`, and a typed read of a NULL native-enum cell works. An
/// explicit `.current_mood(None)` binds `text` and the database refuses it (needs-API).
#[tokio::test]
async fn test_assigning_enum_to_nil() {
    let db = pg_db!();
    exec(&db, "DROP TABLE IF EXISTS cw_pg_enum_nil CASCADE").await;
    exec(&db, "DROP TYPE IF EXISTS cw_mood_nil CASCADE").await;
    exec(
        &db,
        "CREATE TYPE cw_mood_nil AS ENUM ('sad', 'ok', 'happy')",
    )
    .await;
    exec(
        &db,
        "CREATE TABLE cw_pg_enum_nil (id bigserial PRIMARY KEY, current_mood cw_mood_nil)",
    )
    .await;
    let model = NilMood::new().create().on(&db).await.unwrap();
    assert_eq!(model.current_mood, None);
    assert_eq!(
        NilMood::find(model.id).on(&db).await.unwrap().current_mood,
        None
    );
    exec(&db, "DROP TABLE cw_pg_enum_nil").await;
    exec(&db, "DROP TYPE cw_mood_nil").await;
}

/// Rails `test_enum_mapping` (`enum_test.rb:55`) and `test_works_with_activerecord_enum`
/// (`enum_test.rb:97`): a typed write casts to the native type and a typed read decodes the label
/// (`okay` is stored `ok`); an explicit `None` writes NULL (`test_assigning_enum_to_nil`); `eq` and
/// `in_list` filters bind the type.
#[tokio::test]
async fn test_native_enum_typed_read_write() {
    let db = pg_db!();
    setup(&db, "cw_pg_enum_typed", "cw_mood_typed").await;
    let okay = Typed::new()
        .set(Typed::current_mood, Some(NativeMood::Okay))
        .create()
        .on(&db)
        .await
        .unwrap();
    let stored: Vec<String> =
        raw::query::<(String,)>("SELECT current_mood::text FROM cw_pg_enum_typed")
            .all()
            .on(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.0)
            .collect();
    assert_eq!(stored, ["ok"]);
    assert_eq!(
        Typed::find(okay.id).on(&db).await.unwrap().current_mood,
        Some(NativeMood::Okay)
    );

    exec(
        &db,
        "INSERT INTO cw_pg_enum_typed (current_mood) VALUES ('happy')",
    )
    .await;
    let happy = Typed::filter(Typed::current_mood.eq(NativeMood::Happy))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(happy.len(), 1);
    let either = Typed::filter(Typed::current_mood.in_list([NativeMood::Okay, NativeMood::Happy]))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(either.len(), 2);

    let nil = Typed::new()
        .set(Typed::current_mood, None)
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(nil.current_mood, None);
    let updated = Typed::find(okay.id)
        .on(&db)
        .await
        .unwrap()
        .change()
        .set(Typed::current_mood, None)
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(updated.current_mood, None);
    exec(&db, "DROP TABLE cw_pg_enum_typed").await;
    exec(&db, "DROP TYPE cw_mood_typed").await;
}
