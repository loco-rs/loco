//! Multirange columns and operators (D1612). sqlx cannot describe a multirange type, so the
//! renderer binds text under a cast and reads a multirange as an array of ranges. PostgreSQL
//! only; SQLite reports `Unsupported`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, Direction, Migrations, Migrator, Schema};
use loco_orm::pg::{PgMultirange, PgRange};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d1612_shifts")]
pub struct Shift {
    pub id: Id<Shift>,
    pub name: String,
    pub hours: Option<PgMultirange<i32>>,
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("d1612_shifts", |t| {
            t.id();
            t.string("name");
            t.int4multirange("hours").null();
        });
    }
}

fn one(r: std::ops::Range<i32>) -> PgMultirange<i32> {
    mr(&[r])
}

fn mr(parts: &[std::ops::Range<i32>]) -> PgMultirange<i32> {
    parts.iter().cloned().collect()
}

#[test]
fn sql_snapshots() -> Result<()> {
    let q = Shift::query().filter(Shift::hours.contains_value(5));
    let pg = q.clone().select(Shift::id).to_sql(Dialect::Postgres)?;
    assert!(pg.contains("@>"), "{pg}");
    assert!(q.select(Shift::id).to_sql(Dialect::Sqlite).is_err());

    let q = Shift::query().filter(Shift::hours.overlaps(one(1..3)));
    let pg = q.clone().select(Shift::id).to_sql(Dialect::Postgres)?;
    assert!(
        pg.contains("CAST(CAST($1 AS text) AS int4multirange)"),
        "{pg}"
    );
    assert!(q.select(Shift::id).to_sql(Dialect::Sqlite).is_err());

    // A model read never lets the driver see a multirange column.
    let pg = Shift::query().to_sql(Dialect::Postgres)?;
    assert!(pg.contains("ARRAY(SELECT unnest("), "{pg}");
    Ok(())
}

#[tokio::test]
async fn multirange_features() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1612_multirange: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1612_shifts")
        .run()
        .on(&db)
        .await?;
    let plan = Migrator::new(&db, Migrations::new().add(1, "d1612", Create))
        .plan(Direction::Up, Dialect::Postgres)?
        .join(";");
    assert!(plan.contains(r#""hours" int4multirange"#), "{plan}");
    raw::execute(
        "CREATE TABLE d1612_shifts (id bigserial PRIMARY KEY, name text NOT NULL, hours int4multirange)",
    )
    .run().on(&db)
    .await?;

    // Write and read back: overlapping and adjacent members merge, a NULL stays NULL.
    let a = Shift::new()
        .set(Shift::name, "a")
        .set(Shift::hours, mr(&[1..3, 2..5, 5..6, 10..12]))
        .create()
        .on(&db)
        .await?;
    assert_eq!(a.hours, Some(mr(&[1..6, 10..12])));
    let b = Shift::new()
        .set(Shift::name, "b")
        .set(Shift::hours, one(20..30))
        .create()
        .on(&db)
        .await?;
    let n = Shift::new().set(Shift::name, "n").create().on(&db).await?;
    assert_eq!(
        Shift::find(a.id).on(&db).await?.hours,
        Some(mr(&[1..6, 10..12]))
    );
    assert_eq!(Shift::find(n.id).on(&db).await?.hours, None);
    let empty = Shift::new()
        .set(Shift::name, "e")
        .set(Shift::hours, PgMultirange::new(Vec::new()))
        .create()
        .on(&db)
        .await?;
    assert_eq!(Shift::find(empty.id).on(&db).await?.hours, Some(mr(&[])));

    // Operators.
    let names = |rows: Vec<Shift>| rows.into_iter().map(|s| s.name).collect::<Vec<_>>();
    let rows = Shift::query()
        .filter(Shift::hours.contains_value(11))
        .order(Shift::id.asc())
        .all()
        .on(&db)
        .await?;
    assert_eq!(names(rows), ["a"]);
    let rows = Shift::query()
        .filter(Shift::hours.contains_range(PgRange::from(21..25)))
        .all()
        .on(&db)
        .await?;
    assert_eq!(names(rows), ["b"]);
    let rows = Shift::query()
        .filter(Shift::hours.overlaps(mr(&[4..7, 25..26])))
        .order(Shift::id.asc())
        .all()
        .on(&db)
        .await?;
    assert_eq!(names(rows), ["a", "b"]);
    let rows = Shift::query()
        .filter(Shift::hours.contained_by(one(0..100)))
        .order(Shift::id.asc())
        .all()
        .on(&db)
        .await?;
    assert_eq!(names(rows), ["a", "b", "e"]);
    let rows = Shift::query()
        .filter(Shift::hours.is_empty())
        .all()
        .on(&db)
        .await?;
    assert_eq!(names(rows), ["e"]);

    // Computed multiranges and scalars.
    let (u, i, d) = Shift::query()
        .filter(Shift::id.eq(a.id))
        .select((
            Shift::hours.union(one(6..8)),
            Shift::hours.intersection(one(4..11)),
            Shift::hours.difference(one(2..4)),
        ))
        .one()
        .on(&db)
        .await?;
    assert_eq!(u, Some(mr(&[1..8, 10..12])));
    assert_eq!(i, Some(mr(&[4..6, 10..11])));
    assert_eq!(d, Some(mr(&[1..2, 4..6, 10..12])));
    let (lo, hi, cnt, span) = Shift::query()
        .filter(Shift::id.eq(a.id))
        .select((
            Shift::hours.lower_bound(),
            Shift::hours.upper_bound(),
            Shift::hours.range_count(),
            Shift::hours.merged(),
        ))
        .one()
        .on(&db)
        .await?;
    assert_eq!((lo, hi, cnt), (Some(1), Some(12), Some(2)));
    assert_eq!(span, Some(PgRange::from(1..12)));

    // A bulk update binds the multirange as text.
    Shift::query()
        .filter(Shift::id.eq(b.id))
        .change()
        .set(Shift::hours, one(40..50))
        .update_all()
        .on(&db)
        .await?;
    assert_eq!(Shift::find(b.id).on(&db).await?.hours, Some(one(40..50)));
    Ok(())
}
