//! Range functions and set operators (D963): `lower`, `upper`, `isempty`, `range_merge`, union,
//! intersection and difference over `PgRange<T>` columns.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::{PgRange, RangeOps};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d963_spans")]
pub struct Span {
    pub id: Id<Span>,
    pub name: String,
    pub r: Option<PgRange<i32>>,
}

#[test]
fn sql_snapshots() {
    let sql = |q: Query<Span>, d| q.select(Span::id).to_sql(d);
    let cases: [(&str, Query<Span>, &str); 4] = [
        (
            "isempty",
            Span::query().filter(Span::r.is_empty()),
            r#"WHERE isempty("d963_spans"."r")"#,
        ),
        (
            "lower",
            Span::query().filter(Span::r.lower_bound().eq(3)),
            r#"WHERE lower("d963_spans"."r") = $1"#,
        ),
        (
            "union",
            Span::query().filter(Span::r.union(PgRange::from(5..9)).eq(PgRange::from(1..9))),
            r#"WHERE ("d963_spans"."r" + CAST($1 AS int4range)) = CAST($2 AS int4range)"#,
        ),
        (
            "merge",
            Span::query().filter(Span::r.merge(PgRange::from(5..9)).is_empty()),
            r#"WHERE isempty(range_merge("d963_spans"."r", CAST($1 AS int4range)))"#,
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
async fn range_functions_and_set_operators() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d963_range: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d963_spans")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d963_spans (id bigserial PRIMARY KEY, name text NOT NULL, r int4range)",
    )
    .run()
    .on(&db)
    .await?;
    for (name, r) in [
        ("a", PgRange::from(1..5)),
        ("b", PgRange::from(5..9)),
        ("c", PgRange::empty()),
        ("d", PgRange::from(20..)),
    ] {
        Span::new()
            .set(Span::name, name)
            .set(Span::r, r)
            .create()
            .on(&db)
            .await?;
    }
    let names = |q: Query<Span>| async {
        let mut v: Vec<String> = q.all().on(&db).await?.into_iter().map(|s| s.name).collect();
        v.sort();
        Ok::<_, Error>(v)
    };
    assert_eq!(
        names(Span::query().filter(Span::r.is_empty())).await?,
        ["c"]
    );
    assert_eq!(
        names(Span::query().filter(Span::r.lower_bound().eq(5))).await?,
        ["b"]
    );
    // An unbounded upper bound is NULL.
    assert_eq!(
        names(Span::query().filter(Span::r.upper_bound().is_null())).await?,
        ["c", "d"]
    );
    // PostgreSQL refuses the union of ranges with a gap, so drop the far-off row first.
    raw::execute("DELETE FROM d963_spans WHERE name = 'd'")
        .run()
        .on(&db)
        .await?;
    // Empty + [5,9) is [5,9) too.
    assert_eq!(
        names(Span::query().filter(Span::r.union(PgRange::from(5..9)).eq(PgRange::from(5..9))))
            .await?,
        ["b", "c"]
    );
    assert_eq!(
        names(
            Span::query().filter(
                Span::r
                    .intersection(PgRange::from(3..7))
                    .eq(PgRange::from(3..5))
            )
        )
        .await?,
        ["a"]
    );
    assert_eq!(
        names(
            Span::query().filter(
                Span::r
                    .difference(PgRange::from(2..9))
                    .eq(PgRange::from(1..2))
            )
        )
        .await?,
        ["a"]
    );
    assert_eq!(
        names(Span::query().filter(Span::r.merge(PgRange::from(30..40)).lower_bound().eq(1)))
            .await?,
        ["a"]
    );
    Ok(())
}
