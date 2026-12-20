//! Insert chunking (D655, D3500): rows of one table share a multi-row INSERT (Rails' bulk insert), up to a
//! row or byte limit.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fxn_users")]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[model(table_name = "fxn_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub label: Option<String>,
}

#[allow(
    clippy::format_collect,
    reason = "test-only string building; fmt::Write would add an import for no gain"
)]
fn users_yaml(n: usize) -> String {
    (0..n)
        .map(|i| format!("u{i}:\n  name: User {i}\n"))
        .collect()
}

/// The rows a load wrote and the `INSERT` statements it sent.
async fn inserts(
    db: &Db,
    load: impl std::future::IntoFuture<Output = Result<usize>>,
) -> Result<(usize, usize)> {
    let (rows, captured) = loco_orm::query_assertions::capture_queries(load.into_future())
        .on(db)
        .await;
    // PostgreSQL may send several `INSERT`s in one multi-statement string: count each.
    let statements: usize = captured
        .all
        .iter()
        .map(|sql| sql.matches("INSERT INTO").count())
        .sum();
    Ok((rows?, statements))
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let pk = match dialect {
        Dialect::Sqlite => "INTEGER PRIMARY KEY",
        _ => "bigint PRIMARY KEY",
    };
    for t in ["fxn_users", "fxn_tags"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await?;
    }
    raw::execute(&format!(
        "CREATE TABLE fxn_users (id {pk}, name text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    raw::execute(&format!("CREATE TABLE fxn_tags (id {pk}, label text)"))
        .run()
        .on(db)
        .await?;

    let plain = Fixtures::new().table::<User>(&users_yaml(10))?;

    // Default: Rails' bulk insert, one statement for the table.
    let tx = db.begin().await?;
    assert_eq!(Box::pin(inserts(db, plain.load().on(&tx))).await?, (10, 1));
    drop(tx);

    // Row limit: 10 rows at 4 per statement -> 3 statements.
    let tx = db.begin().await?;
    assert_eq!(
        Box::pin(inserts(db, plain.clone().chunk_rows(4).load().on(&tx))).await?,
        (10, 3)
    );
    assert_eq!(User::query().all().on(&tx).await?.len(), 10);
    drop(tx);

    // Byte limit: a small cap splits further than a huge one.
    let tx = db.begin().await?;
    let (_, small) = Box::pin(inserts(db, plain.clone().chunk_bytes(100).load().on(&tx))).await?;
    drop(tx);
    let tx = db.begin().await?;
    let (_, big) = Box::pin(inserts(
        db,
        plain.clone().chunk_bytes(1_000_000).load().on(&tx),
    ))
    .await?;
    drop(tx);
    assert_eq!(big, 1);
    assert!(small > 1 && small < 10, "{small}");

    // Rows that fill different columns, and different tables, never share a statement.
    let mixed = Fixtures::new()
        .table::<User>("a:\n  name: A\nb:\n  name: B\n")?
        .table::<Tag>("t1:\n  label: x\nt2:\n  label: y\nt3: {}\n")?
        .chunk_rows(100);
    let tx = db.begin().await?;
    // users: 1 statement; tags: [t1,t2] share, t3 (no label) is its own.
    assert_eq!(Box::pin(inserts(db, mixed.load().on(&tx))).await?, (5, 3));
    assert_eq!(Tag::query().all().on(&tx).await?.len(), 3);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    Box::pin(every_check(&db, Dialect::Sqlite)).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(every_check(&db, Dialect::Postgres)).await
}
