//! Ranges over a user-defined subtype (D1615): `CREATE TYPE floatrange AS RANGE (subtype = float8)`
//! and `stringrange` (`subtype = varchar, collation = "C"`), Rails' `test_custom_range_values`
//! and the `string_range` parse rows: inclusive and exclusive bounds, quoting, the empty string,
//! endless, beginless, unbounded and empty ranges, and the migration DDL. PostgreSQL only; the
//! live run needs `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::ops::Bound;

use loco_orm::migrate::{Change, ColType, Direction, Migrations, Migrator, Schema};
use loco_orm::pg::{CustomRange, CustomRangeType, PgRange};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

pub struct FloatRange;
impl CustomRangeType for FloatRange {
    const NAME: &'static str = "d1615_floatrange";
    const MULTI_NAME: &'static str = "d1615_floatmultirange";
    type Subtype = f64;
}
pub struct StringRange;
impl CustomRangeType for StringRange {
    const NAME: &'static str = "d1615_stringrange";
    const MULTI_NAME: &'static str = "d1615_stringmultirange";
    type Subtype = String;
}

type Floats = PgRange<CustomRange<FloatRange>>;
type Strings = PgRange<CustomRange<StringRange>>;

#[model(table_name = "d1615_ranges")]
pub struct Rng {
    pub id: Id<Rng>,
    pub name: String,
    pub float_range: Option<Floats>,
    pub string_range: Option<Strings>,
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_range_type("d1615_floatrange", ColType::Double, Some("float8mi"), None);
        s.create_range_type("d1615_stringrange", ColType::String(None), None, Some("C"));
        s.create_table("d1615_ranges", |t| {
            t.id();
            t.string("name");
            t.composite("float_range", "d1615_floatrange").null();
            t.composite("string_range", "d1615_stringrange").null();
        });
    }
}

const fn f(v: f64) -> CustomRange<FloatRange> {
    CustomRange(v)
}
fn s(v: &str) -> CustomRange<StringRange> {
    CustomRange(v.to_owned())
}
fn strs(lower: Bound<&str>, upper: Bound<&str>) -> Strings {
    let m = |b: Bound<&str>| match b {
        Bound::Included(v) => Bound::Included(s(v)),
        Bound::Excluded(v) => Bound::Excluded(s(v)),
        Bound::Unbounded => Bound::Unbounded,
    };
    PgRange::new(m(lower), m(upper))
}

#[test]
fn sql_snapshots() -> Result<()> {
    let q = Rng::query().filter(Rng::float_range.eq(PgRange::new(
        Bound::Included(f(0.5)),
        Bound::Excluded(f(0.7)),
    )));
    let pg = q.clone().select(Rng::id).to_sql(Dialect::Postgres)?;
    assert!(
        pg.contains(r#"CAST($1 AS "d1615_floatrange")"#)
            || pg.contains("CAST($1 AS d1615_floatrange)"),
        "{pg}"
    );
    assert!(q.select(Rng::id).to_sql(Dialect::Sqlite).is_err());
    Ok(())
}

#[tokio::test]
async fn custom_range_rows() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1615_custom_range: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1615_ranges")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TYPE IF EXISTS d1615_floatrange, d1615_stringrange")
        .run()
        .on(&db)
        .await?;
    let plan = Migrator::new(&db, Migrations::new().add(1, "d1615", Create))
        .plan(Direction::Up, Dialect::Postgres)?
        .join(";");
    for want in [
        r#"CREATE TYPE "d1615_floatrange" AS RANGE (subtype = double precision, subtype_diff = float8mi)"#,
        r#"CREATE TYPE "d1615_stringrange" AS RANGE (subtype = varchar, collation = "C")"#,
        r#""float_range" d1615_floatrange"#,
    ] {
        assert!(plan.contains(want), "{want}: {plan}");
    }
    for stmt in plan.split(';').filter(|q| q.contains("CREATE TYPE")) {
        raw::execute(stmt).run().on(&db).await?;
    }
    raw::execute(
        "CREATE TABLE d1615_ranges (id bigserial PRIMARY KEY, name text NOT NULL, \
         float_range d1615_floatrange, string_range d1615_stringrange)",
    )
    .run()
    .on(&db)
    .await?;

    // test_custom_range_values: a float range keeps its bounds and their inclusivity.
    let row = Rng::new()
        .set(Rng::name, "float")
        .set(
            Rng::float_range,
            PgRange::new(Bound::Excluded(f(0.5)), Bound::Included(f(0.7))),
        )
        .create()
        .on(&db)
        .await?;
    let row = Rng::find(row.id).on(&db).await?;
    assert_eq!(
        row.float_range,
        Some(PgRange::new(
            Bound::Excluded(f(0.5)),
            Bound::Included(f(0.7))
        ))
    );
    let raw_row = Rng::new()
        .set(Rng::name, "raw")
        .set(
            Rng::float_range,
            PgRange::new(Bound::Included(f(-1.25)), Bound::Unbounded),
        )
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        raw_row.float_range,
        Some(PgRange::new(Bound::Included(f(-1.25)), Bound::Unbounded))
    );

    // The string_range parse rows.
    let cases: [(&str, Strings); 7] = [
        ("[a,z]", strs(Bound::Included("a"), Bound::Included("z"))),
        ("(a,z)", strs(Bound::Excluded("a"), Bound::Excluded("z"))),
        ("[a,)", strs(Bound::Included("a"), Bound::Unbounded)),
        ("(,z]", strs(Bound::Unbounded, Bound::Included("z"))),
        (
            r#"["a b","c,d"]"#,
            strs(Bound::Included("a b"), Bound::Included("c,d")),
        ),
        (
            r#"["","z"]"#,
            strs(Bound::Included(""), Bound::Included("z")),
        ),
        (
            r#"["a\"b","c\\d"]"#,
            strs(Bound::Included("a\"b"), Bound::Included("c\\d")),
        ),
    ];
    for (literal, want) in cases {
        // The typed value round-trips ...
        let id = Rng::new()
            .set(Rng::name, literal)
            .set(Rng::string_range, want.clone())
            .create()
            .on(&db)
            .await?
            .id;
        assert_eq!(
            Rng::find(id).on(&db).await?.string_range,
            Some(want.clone()),
            "{literal}"
        );
        // ... and the literal the server parses itself reads back as the same value.
        raw::execute(&format!(
            "INSERT INTO d1615_ranges (name, string_range) VALUES ('lit', '{}')",
            literal.replace('\'', "''")
        ))
        .run()
        .on(&db)
        .await?;
        let lit = Rng::query()
            .filter(Rng::name.eq("lit"))
            .order(Rng::id.desc())
            .first()
            .on(&db)
            .await?
            .unwrap();
        assert_eq!(lit.string_range, Some(want), "{literal}");
    }
    let id = Rng::new()
        .set(Rng::name, "empty")
        .set(Rng::string_range, PgRange::empty())
        .create()
        .on(&db)
        .await?
        .id;
    assert!(Rng::find(id)
        .on(&db)
        .await?
        .string_range
        .unwrap()
        .is_empty());

    // Equality finds a row by its range.
    let hit = Rng::query()
        .filter(Rng::float_range.eq(PgRange::new(
            Bound::Excluded(f(0.5)),
            Bound::Included(f(0.7)),
        )))
        .all()
        .on(&db)
        .await?;
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0].name, "float");

    raw::execute("DROP TABLE d1615_ranges")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TYPE d1615_floatrange, d1615_stringrange")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
