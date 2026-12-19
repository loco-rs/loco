//! Unit Q3 (D162): `#[model(implicit_order_column = [..])]` and `Composed` value objects. SQL
//! snapshots for SQLite and Postgres; the behaviour runs against SQLite always and Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §68 is `guide_page`.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{AggregateInfo, Composed, Dialect};

/// `implicit_order_column = ["title", "author"]`: `first` and `last` order by them, then the key.
#[model(table_name = "q3_notes", implicit_order_column = [title, author])]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
    pub author: String,
    pub street: Option<String>,
    pub city: Option<String>,
}

/// `[title, none]`: the key is not appended.
#[model(table_name = "q3_plain", implicit_order_column = [title, none])]
pub struct Plain {
    pub id: Id<Plain>,
    pub title: String,
}

/// Rails `composed_of :address, mapping: [%w(street street), %w(city city)], allow_nil: true`.
#[derive(Debug, PartialEq, Eq)]
pub struct Address {
    pub street: String,
    pub city: String,
}

impl Composed<Note> for Address {
    fn matches(&self) -> Cond<Note> {
        Cond::all_of([
            Note::street.eq(self.street.clone()),
            Note::city.eq(self.city.clone()),
        ])
    }
    fn blank() -> Cond<Note> {
        Cond::all_of([Note::street.is_null(), Note::city.is_null()])
    }
    fn compose(row: &Note) -> Option<Self> {
        Some(Self {
            street: row.street.clone()?,
            city: row.city.clone()?,
        })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Note, Self>("address")
            .map(Note::street, "street")
            .map(Note::city, "city")
            .allow_nil()
    }
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE q3_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
     author TEXT NOT NULL, street TEXT, city TEXT)",
    "CREATE TABLE q3_plain (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS q3_notes",
    "DROP TABLE IF EXISTS q3_plain",
    "CREATE TABLE q3_notes (id bigserial PRIMARY KEY, title text NOT NULL, author text NOT NULL, \
     street text, city text)",
    "CREATE TABLE q3_plain (id bigserial PRIMARY KEY, title text NOT NULL)",
];

#[test]
fn composed_sql() {
    let home = Address {
        street: "Hickory".into(),
        city: "Oslo".into(),
    };
    let expected = [
        (
            Dialect::Sqlite,
            r#"SELECT "q3_notes"."id" FROM "q3_notes" WHERE "q3_notes"."street" = ? AND "q3_notes"."city" = ?"#,
        ),
        (
            Dialect::Postgres,
            r#"SELECT "q3_notes"."id" FROM "q3_notes" WHERE "q3_notes"."street" = $1 AND "q3_notes"."city" = $2"#,
        ),
    ];
    for (d, want) in expected {
        let got = Note::query()
            .filter(home.matches())
            .select(Note::id)
            .to_sql(d)
            .unwrap();
        assert_eq!(got, want, "{d:?}");
    }
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let a = Note::new()
        .set(Note::title, "b")
        .set(Note::author, "x")
        .set(Note::street, "Hickory")
        .set(Note::city, "Oslo")
        .create()
        .on(db)
        .await?;
    let b = Note::new()
        .set(Note::title, "a")
        .set(Note::author, "y")
        .set(Note::street, "Elm")
        .set(Note::city, "Oslo")
        .create()
        .on(db)
        .await?;
    let c = Note::new()
        .set(Note::title, "a")
        .set(Note::author, "z")
        .set(Note::street, None)
        .set(Note::city, None)
        .create()
        .on(db)
        .await?;
    // `first` is `ORDER BY title, author, id`; `last` is that read backwards.
    assert_eq!(
        Note::query().first().on(db).await?.map(|n| n.id),
        Some(b.id)
    );
    assert_eq!(Note::query().last().on(db).await?.map(|n| n.id), Some(a.id));
    assert_eq!(Note::query().nth(1).on(db).await?.map(|n| n.id), Some(c.id));
    // An order of the query wins.
    assert_eq!(
        Note::query()
            .order(Note::id.desc())
            .first()
            .on(db)
            .await?
            .map(|n| n.id),
        Some(c.id)
    );

    let home = Address {
        street: "Hickory".into(),
        city: "Oslo".into(),
    };
    let elm = Address {
        street: "Elm".into(),
        city: "Oslo".into(),
    };
    assert_eq!(
        Note::query()
            .filter(home.matches())
            .all()
            .on(db)
            .await?
            .len(),
        1
    );
    let both = Note::query()
        .filter(Cond::any_of(
            [&home, &elm].into_iter().map(Composed::matches),
        ))
        .all()
        .on(db)
        .await?;
    assert_eq!(both.len(), 2);
    assert!(Note::query()
        .filter(Cond::any_of(
            Vec::<&Address>::new().into_iter().map(Composed::matches)
        ))
        .all()
        .on(db)
        .await?
        .is_empty());
    let blank = Note::query().filter(Address::blank()).all().on(db).await?;
    assert_eq!(
        blank.into_iter().map(|n| n.id).collect::<Vec<_>>(),
        vec![c.id]
    );
    assert_eq!(Address::compose(&a), Some(home));
    assert_eq!(Address::compose(&c), None);

    Plain::new().set(Plain::title, "m").create().on(db).await?;
    Plain::new().set(Plain::title, "a").create().on(db).await?;
    assert_eq!(
        Plain::query().first().on(db).await?.map(|n| n.title),
        Some("a".to_owned())
    );
    assert_eq!(
        Plain::query().last().on(db).await?.map(|n| n.title),
        Some("m".to_owned())
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d162_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE q3_notes", "DROP TABLE q3_plain"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
