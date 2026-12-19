//! `Array::all` (`value = ALL(array)`) and `ArrayFuncs` (`array_append`, `array_prepend`,
//! `array_remove`, `array_cat`, `cardinality`), D1881. Rails writes these in SQL (`where("? = ALL(scores)")`,
//! `update_all("tags = array_append(tags, 'x')")`); PostgreSQL only, `Unsupported` on SQLite.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Array, ArrayFuncs, Dialect};

#[model(table_name = "xd_arrays")]
pub struct Bag {
    pub id: Id<Bag>,
    pub label: String,
    pub tags: Vec<String>,
    pub scores: Vec<i32>,
}

#[test]
fn sql_snapshots() {
    let cases: [(&str, Query<Bag>, &str); 2] = [
        (
            "all",
            Bag::filter(Bag::scores.all(2)),
            r#"$1 = ALL("xd_arrays"."scores")"#,
        ),
        (
            "cardinality",
            Bag::filter(Bag::tags.cardinality().gt(1)),
            r#"cardinality("xd_arrays"."tags") >"#,
        ),
    ];
    for (name, q, want) in cases {
        let pg = q.clone().select(Bag::id).to_sql(Dialect::Postgres).unwrap();
        assert!(pg.contains(want), "{name}: {pg}");
        assert!(
            q.select(Bag::id).to_sql(Dialect::Sqlite).is_err(),
            "{name}: sqlite must refuse"
        );
    }
}

#[tokio::test]
async fn postgres_behaviour() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xd_array_funcs: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for sql in [
        "DROP TABLE IF EXISTS xd_arrays",
        "CREATE TABLE xd_arrays (id bigserial PRIMARY KEY, label text NOT NULL, tags text[] NOT NULL, scores integer[] NOT NULL)",
    ] {
        raw::execute(sql).run().on(&db).await?;
    }
    let rows: [(&str, Vec<&str>, Vec<i32>); 3] = [
        ("a", vec!["x"], vec![2, 2]),
        ("b", vec!["x", "y"], vec![2, 3]),
        ("c", vec![], vec![]),
    ];
    for (l, t, s) in rows {
        Bag::new()
            .set(Bag::label, l)
            .set(
                Bag::tags,
                t.into_iter().map(str::to_owned).collect::<Vec<String>>(),
            )
            .set(Bag::scores, s)
            .create()
            .on(&db)
            .await?;
    }
    // `= ALL`: every element equals 2 (an empty array is vacuously true, as in PostgreSQL).
    let all: Vec<String> = Bag::filter(Bag::scores.all(2))
        .order(Bag::id)
        .select(Bag::label)
        .all()
        .on(&db)
        .await?;
    assert_eq!(all, ["a", "c"]);
    // The functions as the value of an update.
    Bag::filter(Bag::label.eq("a"))
        .change()
        .set(Bag::tags, Bag::tags.array_append("z"))
        .set(Bag::scores, Bag::scores.array_prepend(0))
        .update_all()
        .on(&db)
        .await?;
    Bag::filter(Bag::label.eq("b"))
        .change()
        .set(Bag::tags, Bag::tags.array_remove("x"))
        .set(Bag::scores, Bag::scores.array_cat(vec![7]))
        .update_all()
        .on(&db)
        .await?;
    let rows = Bag::query().order(Bag::id).all().on(&db).await?;
    assert_eq!(rows[0].tags, ["x", "z"]);
    assert_eq!(rows[0].scores, [0, 2, 2]);
    assert_eq!(rows[1].tags, ["y"]);
    assert_eq!(rows[1].scores, [2, 3, 7]);
    let sizes: Vec<i32> = Bag::query()
        .order(Bag::id)
        .select(Bag::tags.cardinality())
        .all()
        .on(&db)
        .await?;
    assert_eq!(sizes, [2, 1, 0]);
    raw::execute("DROP TABLE xd_arrays").run().on(&db).await?;
    Ok(())
}

/// Rails sets `intervalstyle = iso_8601` on every PostgreSQL connection (D1881): an interval cast
/// to text is ISO 8601, and typed reads (binary) are unchanged.
#[tokio::test]
async fn postgres_intervalstyle_is_iso_8601() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let text: (String,) = raw::query("SELECT ('1 year 2 mons 3 days 04:05:06'::interval)::text")
        .one()
        .on(&db)
        .await?;
    assert_eq!(text.0, "P1Y2M3DT4H5M6S");
    Ok(())
}
