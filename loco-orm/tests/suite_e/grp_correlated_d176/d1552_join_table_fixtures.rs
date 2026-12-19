//! D1552: a fixture file for a join table that has no model (Rails' `categories_posts.yml`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::fixtures::{identify, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "jt_posts")]
#[has_and_belongs_to_many(cats: Cat, join_table = "jt_cats_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "jt_cats")]
pub struct Cat {
    pub id: Id<Cat>,
    pub name: String,
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let (pk, int) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY", "INTEGER"),
        _ => ("bigint PRIMARY KEY", "bigint"),
    };
    for t in ["jt_cats_posts", "jt_posts", "jt_cats"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await?;
    }
    for sql in [
        format!("CREATE TABLE jt_posts (id {pk}, title text NOT NULL)"),
        format!("CREATE TABLE jt_cats (id {pk}, name text NOT NULL)"),
        format!(
            "CREATE TABLE jt_cats_posts (cat_id {int} NOT NULL, post_id {int} NOT NULL, \
             created_at TIMESTAMP NOT NULL, updated_at TIMESTAMP NOT NULL)"
        ),
    ] {
        raw::execute(&sql).run().on(db).await?;
    }

    let at = "2023-11-14T22:13:20Z".parse::<Timestamp>().unwrap();
    let fx = Fixtures::new()
        .at(at)
        .table::<Post>("welcome:\n  title: Hi\nsecond:\n  title: Two\n")?
        .table::<Cat>("general:\n  name: General\n")?
        // Labels resolve to the ids the model fixtures got; a literal id is written as given.
        .join_table(
            Post::cats,
            "a:\n  cat: general\n  post: welcome\nb:\n  cat: general\n  post: second\n\
             c:\n  cat_id: 777\n  post_id: 888\n",
        )?
        .join_target_ref(Post::cats, "cat")
        .join_source_ref(Post::cats, "post");
    let tx = db.begin().await?;
    assert_eq!(
        fx.load().on(&tx).await?,
        2 + 1 + 3,
        "model rows plus join rows"
    );
    let welcome: Post = fx.get("welcome").on(&tx).await?;
    let cats = welcome.related(Post::cats).all().on(&tx).await?;
    assert_eq!(cats.len(), 1);
    assert_eq!(cats[0].id.into_inner(), identify("general"));
    let stamped = raw::query::<(i64,)>(
        "SELECT COUNT(*) FROM jt_cats_posts WHERE created_at IS NOT NULL AND updated_at IS NOT NULL",
    )
    .first().on(&tx)
    .await?
    .unwrap();
    assert_eq!(
        stamped.0, 3,
        "timestamp columns of the join table are filled"
    );
    let literal = raw::query::<(i64,)>("SELECT post_id FROM jt_cats_posts WHERE cat_id = 777")
        .first()
        .on(&tx)
        .await?
        .unwrap();
    assert_eq!(literal.0, 888);

    // `clear` empties the join table before the model tables.
    fx.clear().on(&tx).await?;
    let left = raw::query::<(i64,)>("SELECT COUNT(*) FROM jt_cats_posts")
        .first()
        .on(&tx)
        .await?
        .unwrap();
    assert_eq!(left.0, 0);
    drop(tx);

    // A file in a directory, and a non-scalar value is refused at load.
    let dir = scratch::path(match dialect {
        Dialect::Sqlite => "d1552_fixtures_sqlite",
        _ => "d1552_fixtures_pg",
    });
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("jt_cats_posts.yml"),
        "x:\n  cat_id: 1\n  post_id: 2\n",
    )
    .unwrap();
    let fx = Fixtures::new().join_table_in(Post::cats, &dir)?;
    let tx = db.begin().await?;
    assert_eq!(fx.load().on(&tx).await?, 1);
    drop(tx);
    let bad = Fixtures::new().join_table(Post::cats, "x:\n  cat_id: [1]\n")?;
    let tx = db.begin().await?;
    assert!(bad.load().on(&tx).await.is_err());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, Dialect::Postgres).await
}
