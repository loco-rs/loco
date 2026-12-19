//! `bit` / `bit varying` operators and functions (D1608). PostgreSQL only; SQLite reports
//! `Unsupported`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::BitString;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d1608_flags")]
pub struct Flag {
    pub id: Id<Flag>,
    pub name: String,
    pub mask: Option<BitString>,
}

fn b(s: &str) -> BitString {
    BitString::parse(s).unwrap()
}

#[test]
fn sql_snapshots() -> Result<()> {
    let cases: [(&str, Query<Flag>, &str); 4] = [
        (
            "and",
            Flag::query().filter(Flag::mask.bit_and(b("1010")).eq(b("1000"))),
            r#""d1608_flags"."mask" & "#,
        ),
        (
            "xor",
            Flag::query().filter(Flag::mask.bit_xor(b("1010")).eq(b("0000"))),
            r#""d1608_flags"."mask" # "#,
        ),
        (
            "shift",
            Flag::query().filter(Flag::mask.shift_left(1i32).eq(b("0100"))),
            r#""d1608_flags"."mask" << "#,
        ),
        (
            "count",
            Flag::query().filter(Flag::mask.bit_count().gt(2i64)),
            r#"bit_count("d1608_flags"."mask")"#,
        ),
    ];
    for (name, q, want) in cases {
        let pg = q.clone().select(Flag::id).to_sql(Dialect::Postgres)?;
        assert!(pg.contains(want), "{name}: {pg}");
        assert!(
            q.select(Flag::id).to_sql(Dialect::Sqlite).is_err(),
            "{name}: sqlite must refuse"
        );
    }
    Ok(())
}

#[tokio::test]
async fn bit_ops() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1608_bit_ops: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1608_flags")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d1608_flags (id bigserial PRIMARY KEY, name text NOT NULL, mask bit(4))",
    )
    .run()
    .on(&db)
    .await?;
    for (n, m) in [("a", "1100"), ("b", "0110"), ("c", "1111")] {
        Flag::new()
            .set(Flag::name, n)
            .set(Flag::mask, b(m))
            .create()
            .on(&db)
            .await?;
    }
    let one = |n: &str| Flag::query().filter(Flag::name.eq(n.to_owned()));

    let r: (Option<BitString>,) = one("a")
        .select((Flag::mask.bit_and(b("1010")),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(b("1000")));
    let r: (Option<BitString>,) = one("a")
        .select((Flag::mask.bit_or(b("0011")),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(b("1111")));
    let r: (Option<BitString>,) = one("a")
        .select((Flag::mask.bit_xor(b("1010")),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(b("0110")));
    let r: (Option<BitString>,) = one("a")
        .select((Flag::mask.bit_not(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(b("0011")));
    let r: (Option<BitString>,) = one("a")
        .select((Flag::mask.shift_left(1i32),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(b("1000")));
    let r: (Option<BitString>,) = one("a")
        .select((Flag::mask.shift_right(2i32),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(b("0011")));
    let r: (Option<BitString>,) = one("a")
        .select((Flag::mask.concat_bits(b("01")),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(b("110001")));
    let r: (Option<i32>,) = one("a")
        .select((Flag::mask.bit_length(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(4));
    let r: (Option<i64>,) = one("c")
        .select((Flag::mask.bit_count(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(4));
    let r: (Option<i32>,) = one("a")
        .select((Flag::mask.get_bit(1i32),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(1));
    let r: (Option<BitString>,) = one("a")
        .select((Flag::mask.set_bit(3i32, 1i32),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(b("1101")));

    // As predicates: rows with the third bit set, rows sharing a bit with 0011.
    let third = Flag::query()
        .filter(Flag::mask.get_bit(2i32).eq(1i32))
        .count()
        .on(&db)
        .await?;
    assert_eq!(third, 2);
    let shares = Flag::query()
        .filter(Flag::mask.bit_and(b("0011")).ne(b("0000")))
        .order(Flag::name)
        .all()
        .on(&db)
        .await?
        .into_iter()
        .map(|f| f.name)
        .collect::<Vec<_>>();
    assert_eq!(shares, ["b", "c"]);
    Ok(())
}
