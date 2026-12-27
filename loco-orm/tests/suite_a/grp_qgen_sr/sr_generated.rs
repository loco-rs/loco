//! Generated columns and collation. A column the database computes is
//! declared in a migration (`generated`, `generated_virtual`) and on the model with
//! `#[column(generated)]`: the row reads it, the create shape and the changeset have no setter
//! for it. `sql::collate(expr, Collation)` compares, sorts and groups text under a collation
//! for one statement. SQLite always; Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md`
//! §183 is `guide_generated`, §184 is `guide_collate`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, Collation, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql;
use loco_orm::Dialect;

#[model(table_name = "srg_lines")]
pub struct Line {
    pub id: i32,
    pub price: i64,
    pub qty: i64,
    #[column(generated)]
    pub total: i64,
}

#[model(table_name = "srg_names")]
pub struct Name {
    pub id: i32,
    pub word: String,
}

struct Create {
    virtual_total: bool,
}

impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("srg_lines", |t| {
            t.integer("id").primary_key();
            t.bigint("price");
            t.bigint("qty");
            if self.virtual_total {
                t.bigint("total").virtual_as("price * qty");
            } else {
                t.bigint("total").generated("price * qty");
            }
        });
        s.create_table("srg_names", |t| {
            t.integer("id").primary_key();
            t.string("word");
        });
    }
}

/// A generated column: `Line.create!(price: 3, qty: 4).total` is 12, an update of `qty`
/// moves it, and `total` is not a setter.
async fn guide_generated(db: &Db) -> Result<()> {
    let line = Line::new()
        .set(Line::id, 1)
        .set(Line::price, 3)
        .set(Line::qty, 4)
        .create()
        .on(db)
        .await?;
    assert_eq!(line.total, 12);
    Line::filter(Line::id.eq(1))
        .change()
        .set(Line::qty, 10)
        .update_all()
        .on(db)
        .await?;
    assert_eq!(Line::find(1).on(db).await?.total, 30);
    Ok(())
}

/// `ORDER BY word COLLATE NOCASE`: the words sort without regard to case. PostgreSQL has no
/// `NOCASE` collation, so the same query there is an error that names the collation.
async fn guide_collate(db: &Db) -> Result<()> {
    for (id, word) in [(1, "b"), (2, "A"), (3, "c")] {
        Name::new()
            .set(Name::id, id)
            .set(Name::word, word)
            .create()
            .on(db)
            .await?;
    }
    let by_binary: Vec<String> = Name::query()
        .order(sql::collate(Name::word, Collation::Binary).asc())
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|n| n.word)
        .collect();
    assert_eq!(by_binary, ["A", "b", "c"]);
    if db.dialect() == Dialect::Sqlite {
        let by_nocase: Vec<String> = Name::query()
            .order(sql::collate(Name::word, Collation::NoCase).desc())
            .all()
            .on(db)
            .await?
            .into_iter()
            .map(|n| n.word)
            .collect();
        assert_eq!(by_nocase, ["c", "b", "A"]);
        let matched = Name::query()
            .filter(sql::collate(Name::word, Collation::NoCase).eq("a"))
            .count()
            .on(db)
            .await?;
        assert_eq!(matched, 1);
    } else {
        let refused = Name::query()
            .order(sql::collate(Name::word, Collation::NoCase).asc())
            .all()
            .on(db)
            .await;
        assert!(matches!(refused, Err(Error::Unsupported { .. })));
    }
    Ok(())
}

async fn drop_all(db: &Db) -> Result<()> {
    for table in ["srg_lines", "srg_names"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(db)
            .await?;
    }
    // The migration record outlives the tables on a shared PostgreSQL.
    raw::execute(
        "DELETE FROM schema_migrations WHERE version IN ('20240201000001', '20240201000002')",
    )
    .run()
    .on(db)
    .await
    .ok();
    Ok(())
}

async fn every_check(db: &Db) -> Result<()> {
    drop_all(db).await?;
    // SQLite computes the column when read (`virtual`); PostgreSQL stores it, and before 18 only that.
    let virtual_total = db.dialect() == Dialect::Sqlite;
    every_check_with(db, virtual_total).await
}

async fn every_check_with(db: &Db, virtual_total: bool) -> Result<()> {
    Migrator::new(
        db,
        Migrations::new().add(20_240_201_000_001, "create_lines", Create { virtual_total }),
    )
    .up()
    .await?;
    guide_generated(db).await?;
    guide_collate(db).await?;
    drop_all(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("skipped: ORM_PG_URL is not set");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db).await?;
    // PostgreSQL 18 added virtual generated columns.
    let version = raw::query::<(i64,)>("SELECT current_setting('server_version_num')::bigint")
        .one()
        .on(&db)
        .await?
        .0;
    if version >= 180_000 {
        every_check_with(&db, true).await
    } else {
        virtual_is_refused(&db).await
    }
}

/// A virtual generated column is refused on PostgreSQL before 18, not silently stored.
async fn virtual_is_refused(db: &Db) -> Result<()> {
    drop_all(db).await?;
    let outcome = Migrator::new(
        db,
        Migrations::new().add(
            20_240_201_000_002,
            "create_lines",
            Create {
                virtual_total: true,
            },
        ),
    )
    .up()
    .await;
    assert!(outcome.is_err());
    drop_all(db).await
}
