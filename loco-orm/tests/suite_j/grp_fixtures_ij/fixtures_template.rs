//! Fixture rows beyond the five groups (D663): the template pass (ERB), database defaults and
//! datetimes, binary and serialized values, and the `_fixture: ignore` key. SQLite always,
//! PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

use super::common;

#[model(table_name = "fxt_devs")]
pub struct Dev {
    pub id: Id<Dev>,
    pub name: String,
    pub salary: i64,
}

#[model(table_name = "fxt_aircrafts")]
pub struct Aircraft {
    pub id: Id<Aircraft>,
    pub name: String,
    #[column(default)]
    pub wheels_count: i32,
    #[column(default)]
    pub manufactured_at: Timestamp,
}

#[model(table_name = "fxt_flowers")]
pub struct Flower {
    pub id: Id<Flower>,
    pub name: String,
    pub data: Vec<u8>,
}

#[model(table_name = "fxt_lights")]
pub struct Light {
    pub id: Id<Light>,
    pub name: String,
    pub state: serde_json::Value,
}

#[model(table_name = "prefix_topics_suffix")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: String,
    pub author_email_address: Option<String>,
}

async fn schema(db: &Db) -> Result<()> {
    let (pk, ts, bin, json, now) = match db.dialect() {
        Dialect::Sqlite => (
            "INTEGER PRIMARY KEY",
            "TIMESTAMP",
            "BLOB",
            "TEXT",
            "CURRENT_TIMESTAMP",
        ),
        _ => (
            "bigint PRIMARY KEY",
            "timestamptz",
            "bytea",
            "jsonb",
            "now()",
        ),
    };
    for t in [
        "fxt_devs",
        "fxt_aircrafts",
        "fxt_flowers",
        "fxt_lights",
        "prefix_topics_suffix",
    ] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await?;
    }
    for ddl in [
        format!("CREATE TABLE fxt_devs (id {pk}, name text NOT NULL, salary bigint NOT NULL)"),
        format!(
            "CREATE TABLE fxt_aircrafts (id {pk}, name text NOT NULL, \
             wheels_count integer NOT NULL DEFAULT 0, manufactured_at {ts} NOT NULL DEFAULT {now})"
        ),
        format!("CREATE TABLE fxt_flowers (id {pk}, name text NOT NULL, data {bin} NOT NULL)"),
        format!("CREATE TABLE fxt_lights (id {pk}, name text NOT NULL, state {json} NOT NULL)"),
        format!("CREATE TABLE prefix_topics_suffix (id {pk}, title text NOT NULL, author_email_address text)"),
    ] {
        raw::execute(&ddl).run().on(db).await?;
    }
    Ok(())
}

#[tokio::test]
async fn erb_in_fixtures() -> Result<()> {
    for db in common::dbs("fxt_erb_in_fixtures").await {
        schema(&db).await?;
        // Rails: `fixture_<%= 5 %>`; here a tag is answered by a Rust closure.
        let fx = Fixtures::new()
            .with_template(|expr| match expr {
                "five" => Ok("5".into()),
                "name" => Ok("fixture_5".into()),
                other => Err(Error::Configuration(format!(
                    "unknown expression `{other}`"
                ))),
            })
            .table::<Dev>("dev_5:\n  name: <%= name %>\n  salary: <%= five %>0\n")?;
        fx.load().on(&db).await?;
        let d: Dev = fx.get("dev_5").on(&db).await?;
        assert_eq!((d.name.as_str(), d.salary), ("fixture_5", 50));
        // $LABEL still works next to it
        let fx = Fixtures::new()
            .with_template(|_| Ok("1".into()))
            .table::<Dev>("a:\n  name: $LABEL-<%= x %>\n  salary: 1\n")?;
        fx.load().on(&db).await?;
        assert_eq!(fx.get::<Dev, _>("a").on(&db).await?.name, "a-1");
        // control flow and unknown tags are refused
        let none = Fixtures::new().with_template(|_| Ok(String::new()));
        assert!(none
            .clone()
            .table::<Dev>("<% if x %>\na:\n  name: x\n  salary: 1\n<% end %>")
            .is_err());
        assert!(none.table::<Dev>("a:\n  name: <%= x\n").is_err());
        // with no template set, an unknown tag is an error when the table is added
        assert!(Fixtures::new()
            .table::<Dev>("a:\n  name: <%= x %>\n  salary: 1\n")
            .is_err());
    }
    Ok(())
}

#[tokio::test]
async fn insert_with_default_value_and_function() -> Result<()> {
    for db in common::dbs("fxt_insert_with_default_").await {
        schema(&db).await?;
        let fx = Fixtures::new().table::<Aircraft>(
            "no_wheels:\n  name: boeing-with-no-wheels\n\
             no_time:\n  name: boeing-with-no-manufactured-at\n  wheels_count: 3\n",
        )?;
        let before = chrono::Utc::now();
        fx.load().on(&db).await?;
        let a: Aircraft = fx.get("no_wheels").on(&db).await?;
        assert_eq!(a.wheels_count, 0, "DB default for a left-out column");
        let b: Aircraft = fx.get("no_time").on(&db).await?;
        assert_eq!(b.wheels_count, 3);
        let secs = (b.manufactured_at - before).num_milliseconds().abs();
        assert!(secs < 5_000, "DB default function, got {} ms off", secs);
    }
    Ok(())
}

#[tokio::test]
async fn insert_with_datetime() -> Result<()> {
    for db in common::dbs("fxt_insert_with_datetime").await {
        schema(&db).await?;
        let at = chrono::DateTime::parse_from_rfc3339("2005-01-01T12:30:00Z")
            .unwrap()
            .to_utc();
        let fx = Fixtures::new()
            .at(at)
            .table::<Aircraft>("stamped:\n  name: s\n  manufactured_at: 2004-04-15 10:00:00\n")?;
        fx.load().on(&db).await?;
        let a: Aircraft = fx.get("stamped").on(&db).await?;
        assert_eq!(a.manufactured_at.to_rfc3339(), "2004-04-15T10:00:00+00:00");
    }
    Ok(())
}

#[tokio::test]
async fn inserts_with_null_and_pre_and_suffix() -> Result<()> {
    for db in common::dbs("fxt_inserts_with_null_an").await {
        schema(&db).await?;
        let fx = Fixtures::new().table::<Topic>(
            "first:\n  title: The First Topic\n  author_email_address: david@loudthinking.com\n\
             second:\n  title: The Second Topic\n",
        )?;
        fx.load().on(&db).await?;
        let rows = raw::query::<(String, Option<String>)>(
            "SELECT title, author_email_address FROM prefix_topics_suffix ORDER BY title",
        )
        .all()
        .on(&db)
        .await?;
        assert_eq!(rows[0].0, "The First Topic");
        assert_eq!(rows[1], ("The Second Topic".into(), None));
    }
    Ok(())
}

#[tokio::test]
async fn binary_and_serialized_fixtures() -> Result<()> {
    for db in common::dbs("fxt_binary_and_serialize").await {
        schema(&db).await?;
        // the bytes of a JPEG header, written as `!binary`
        let raw_bytes: Vec<u8> = vec![
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0, 1, 0xFE,
        ];
        let fx = Fixtures::new()
            .with_template(|e| match e {
                "flowers" => Ok("/9j/4AAQSkZJRgAB/g==".into()),
                other => Err(Error::Configuration(other.into())),
            })
            .table::<Flower>(
                "flowers:\n  name: flowers.jpg\n  data: !binary |\n    <%= flowers %>\n",
            )?
            .table::<Light>("uk:\n  name: uk\n  state: [Green, Red, Orange]\n")?;
        fx.load().on(&db).await?;
        let f: Flower = fx.get("flowers").on(&db).await?;
        assert_eq!(f.data, raw_bytes);
        let l: Light = fx.get("uk").on(&db).await?;
        assert_eq!(l.state, serde_json::json!(["Green", "Red", "Orange"]));
    }
    Ok(())
}

#[tokio::test]
async fn ignore_labels_are_not_rows() -> Result<()> {
    for db in common::dbs("fxt_ignore_labels_are_no").await {
        schema(&db).await?;
        let fx = Fixtures::new().table::<Dev>(
            "_fixture:\n  ignore:\n    - base\n    - other\n\
             base: &base\n  salary: 1\n\
             other: &other\n  salary: 2\n\
             david:\n  <<: *base\n  name: David\n\
             mary:\n  <<: *other\n  name: Mary\n",
        )?;
        assert_eq!(fx.labels::<Dev>(), ["david", "mary"]);
        fx.load().on(&db).await?;
        assert_eq!(Dev::count().on(&db).await?, 2);
        assert_eq!(fx.get::<Dev, _>("mary").on(&db).await?.salary, 2);
    }
    Ok(())
}
