//! hstore key tests and edits (D969): `?&`, `?|`, `||`, `- key`, plus the `Hstore` helpers.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::{Hstore, HstoreEdit, HstoreOps};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d969_stores")]
pub struct Store {
    pub id: Id<Store>,
    pub name: String,
    pub attrs: Option<Hstore>,
}

#[test]
fn helpers() {
    let h: Hstore = [("a", "1"), ("b", "2")].into_iter().collect();
    assert_eq!(
        (h.len(), h.is_empty(), h.contains_key("a")),
        (2, false, true)
    );
    let h = h.without("a").merge(Hstore::new().with("c", "3"));
    assert_eq!(h.get("a"), None);
    assert_eq!((h.get("b"), h.get("c")), (Some("2"), Some("3")));
}

#[test]
fn sql_snapshots() {
    let sql = |q: Query<Store>, d| q.select(Store::id).to_sql(d);
    let cases: [(&str, Query<Store>, &str); 4] = [
        (
            "all",
            Store::query().filter(Store::attrs.has_all_keys(&["a", "b"])),
            r#"WHERE ("d969_stores"."attrs" ? $1) AND ("d969_stores"."attrs" ? $2)"#,
        ),
        (
            "any",
            Store::query().filter(Store::attrs.has_any_key(&["a", "b"])),
            r#"("d969_stores"."attrs" ? $1) OR ("d969_stores"."attrs" ? $2)"#,
        ),
        (
            "merge",
            Store::query().filter(
                Store::attrs
                    .merge(Hstore::new().with("k", "v"))
                    .has_key("k"),
            ),
            r#"("d969_stores"."attrs" || CAST($1 AS hstore)) ? $2"#,
        ),
        (
            "without",
            Store::query().filter(Store::attrs.without_key("k").has_key("a")),
            r#"("d969_stores"."attrs" - $1) ? $2"#,
        ),
    ];
    for (name, q, want) in cases {
        let pg = sql(q.clone(), Dialect::Postgres).unwrap();
        assert!(pg.contains(want), "{name}: {pg}");
        assert!(
            sql(q, Dialect::Sqlite).is_err(),
            "{name}: sqlite must refuse"
        );
    }
}

#[tokio::test]
async fn key_tests_and_edits() -> Result<()> {
    // Shares the database-wide hstore extension with the extension tests (they drop it).
    let _ext = crate::scratch::PG_EXTENSIONS.lock().await;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d969_hstore: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    if raw::execute("CREATE EXTENSION IF NOT EXISTS hstore")
        .run()
        .on(&db)
        .await
        .is_err()
    {
        eprintln!("d969_hstore: hstore extension unavailable; skipped");
        return Ok(());
    }
    raw::execute("DROP TABLE IF EXISTS d969_stores")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d969_stores (id bigserial PRIMARY KEY, name text NOT NULL, attrs hstore)",
    )
    .run()
    .on(&db)
    .await?;
    for (n, h) in [
        ("ab", Hstore::new().with("a", "1").with("b", "2")),
        ("a", Hstore::new().with("a", "1")),
        ("c", Hstore::new().with("c", "3")),
    ] {
        Store::new()
            .set(Store::name, n)
            .set(Store::attrs, h)
            .create()
            .on(&db)
            .await?;
    }
    let count = |c: Cond<Store>| {
        let db = &db;
        async move { Store::query().filter(c).count().on(db).await }
    };
    assert_eq!(count(Store::attrs.has_all_keys(&["a", "b"])).await?, 1);
    assert_eq!(count(Store::attrs.has_any_key(&["b", "c"])).await?, 2);
    assert_eq!(count(Store::attrs.has_all_keys(&[])).await?, 3);
    assert_eq!(count(Store::attrs.has_any_key(&[])).await?, 0);

    // Edit keys in place with update_all.
    let n = Store::filter(Store::name.eq("a"))
        .change()
        .set(
            Store::attrs,
            Store::attrs.merge(Hstore::new().with("z", "9")),
        )
        .update_all()
        .on(&db)
        .await?;
    assert_eq!(n, 1);
    let a = Store::filter(Store::name.eq("a")).sole().on(&db).await?;
    assert_eq!(a.attrs.unwrap().get("z"), Some("9"));
    Store::filter(Store::name.eq("ab"))
        .change()
        .set(Store::attrs, Store::attrs.without_key("b"))
        .update_all()
        .on(&db)
        .await?;
    let ab = Store::filter(Store::name.eq("ab")).sole().on(&db).await?;
    assert!(!ab.attrs.unwrap().contains_key("b"));
    raw::execute("DROP TABLE d969_stores").run().on(&db).await?;
    // Leave the shared database as found: the schema-dump tests expect no extensions.
    raw::execute("DROP EXTENSION IF EXISTS hstore")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
