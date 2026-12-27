//! Data shapes. Each test is one cell, or a tight
//! cluster of cells, named `s_<cell>`: the shape is written, found, filtered and ordered through
//! the typed API on SQLite and, when `ORM_PG_URL` is set, on PostgreSQL. The tables are created
//! with DDL (and, where the typed API cannot write the poison value, a labelled fixture INSERT
//! in the DDL list); every assertion goes through the typed API.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::cognitive_complexity
)]

use super::scratch;
use chrono::{FixedOffset, NaiveDate, TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Date, Decimal, Time, Timestamp, Uuid};

/// One SQLite file db, and a PostgreSQL schema when `ORM_PG_URL` is set, each with its own DDL.
/// An empty list skips that dialect.
async fn each_db(
    name: &str,
    sqlite_ddl: &[&str],
    pg_ddl: &[&str],
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let mut guards = Vec::new();
    if !sqlite_ddl.is_empty() {
        let path = scratch::path(format!("kv_{name}_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let url = format!("sqlite://{}?mode=rwc", path.display());
        let db = Db::connect(&url).await.unwrap();
        for sql in sqlite_ddl {
            raw::execute(sql).run().on(&db).await.unwrap();
        }
        out.push(("sqlite", db));
        guards.push(path);
    }
    if let (Ok(pg_url), false) = (crate::common::pg_server_url(), pg_ddl.is_empty()) {
        {
            let admin = Db::connect(&pg_url).await.unwrap();
            let schema = format!("kv_{name}");
            for sql in [
                format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
                format!("CREATE SCHEMA {schema}"),
            ] {
                raw::execute(&sql).run().on(&admin).await.unwrap();
            }
            let db = Db::connect_with(
                ConnectOptions::new(&pg_url)
                    .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
            )
            .await
            .unwrap();
            for sql in pg_ddl {
                raw::execute(sql).run().on(&db).await.unwrap();
            }
            out.push(("postgres", db));
        }
    }
    scratch::Held::new(out, guards)
}

macro_rules! cell {
    ($name:literal, $sqlite:expr, $pg:expr, $body:ident) => {
        for (d, db) in each_db($name, $sqlite, $pg).await {
            $body(d, &db).await.unwrap_or_else(|e| panic!("{d}: {e:?}"));
        }
    };
}

const fn when(secs: i64, micros: u32) -> Timestamp {
    Timestamp::from_timestamp(secs, micros * 1000).unwrap()
}

// ---------------------------------------------------------------------------------------------
// int.bounds
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kv_ib")]
pub struct Ib {
    pub id: Id<Ib>,
    pub s: i16,
    pub m: i32,
    pub b: i64,
}

async fn int_bounds(d: &str, db: &Db) -> Result<()> {
    let rows: [(i16, i32, i64); 8] = [
        (i16::MIN, i32::MIN, i64::MIN),
        (-1, -1, -1),
        (0, 0, 0),
        (1, 1, 1),
        (i16::MAX, i32::MAX, i64::MAX),
        (7, 7, (1 << 53) - 1),
        (8, 8, (1 << 53) + 1),
        (9, 9, i64::MAX - 1),
    ];
    for (s, m, b) in rows {
        let made = Ib::new()
            .set(Ib::s, s)
            .set(Ib::m, m)
            .set(Ib::b, b)
            .create()
            .on(db)
            .await?;
        let back = Ib::find(made.id).on(db).await?;
        assert_eq!((back.s, back.m, back.b), (s, m, b), "{d}");
        assert_eq!(
            Ib::filter(Ib::b.eq(b)).count().on(db).await?,
            1,
            "{d} b={b}"
        );
        assert_eq!(
            Ib::filter(Ib::m.eq(m)).count().on(db).await?,
            1,
            "{d} m={m}"
        );
        assert_eq!(
            Ib::filter(Ib::s.eq(s)).count().on(db).await?,
            1,
            "{d} s={s}"
        );
    }
    let all = rows.map(|r| r.2);
    assert_eq!(
        Ib::filter(Ib::b.in_list(all)).count().on(db).await?,
        8,
        "{d}"
    );
    // ordering across the whole signed range
    let ordered = Ib::query().order(Ib::b.asc()).all().on(db).await?;
    let got: Vec<i64> = ordered.iter().map(|r| r.b).collect();
    let mut want = all.to_vec();
    want.sort_unstable();
    assert_eq!(got, want, "{d}");
    assert_eq!(
        Ib::filter(Ib::b.gt(i64::MAX - 2)).count().on(db).await?,
        2,
        "{d}"
    );
    assert_eq!(
        Ib::filter(Ib::b.lt(i64::MIN + 1)).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Ib::filter(Ib::b.between((1 << 53) - 1, (1 << 53) + 1))
            .count()
            .on(db)
            .await?,
        2,
        "{d}"
    );
    Ok(())
}

#[tokio::test]
async fn s_int_bounds() {
    cell!(
        "ib",
        &[
            "CREATE TABLE kv_ib (id INTEGER PRIMARY KEY AUTOINCREMENT, s INTEGER NOT NULL, \
           m INTEGER NOT NULL, b INTEGER NOT NULL)"
        ],
        &[
            "CREATE TABLE kv_ib (id bigserial PRIMARY KEY, s smallint NOT NULL, \
           m integer NOT NULL, b bigint NOT NULL)"
        ],
        int_bounds
    );
}

// ---------------------------------------------------------------------------------------------
// int.overflow
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kv_io")]
pub struct Io {
    pub id: Id<Io>,
    pub n: i64,
    pub s: i16,
}

async fn int_overflow(d: &str, db: &Db) -> Result<()> {
    let top = Io::new()
        .set(Io::n, i64::MAX)
        .set(Io::s, 1)
        .create()
        .on(db)
        .await?;
    let bottom = Io::new()
        .set(Io::n, i64::MIN)
        .set(Io::s, 2)
        .create()
        .on(db)
        .await?;
    // an increment past the maximum, and a decrement past the minimum, are rejected, never wrapped
    let up = Io::filter(Io::id.eq(top.id))
        .change()
        .set(Io::n, Io::n + 1)
        .update_all()
        .on(db)
        .await;
    let down = Io::filter(Io::id.eq(bottom.id))
        .change()
        .set(Io::n, Io::n - 1)
        .update_all()
        .on(db)
        .await;
    if d == "postgres" {
        assert!(matches!(up, Err(Error::ValueOutOfRange { .. })), "{up:?}");
        assert!(
            matches!(down, Err(Error::ValueOutOfRange { .. })),
            "{down:?}"
        );
    } else {
        // Documented: SQLite promotes `i64::MAX + 1` to a REAL and the write reports
        // success, as Rails' identical SQL does; the row reads back clamped to i64::MAX.
        assert!(matches!(up, Ok(1)), "{up:?}");
        assert!(matches!(down, Ok(1)), "{down:?}");
    }
    // the rows read back as the bounds, never as a wrapped value
    assert_eq!(Io::find(top.id).on(db).await?.n, i64::MAX, "{d}");
    assert_eq!(Io::find(bottom.id).on(db).await?.n, i64::MIN, "{d}");
    // a sum past i64 is an error, not a wrapped value
    Io::new()
        .set(Io::n, i64::MAX)
        .set(Io::s, 3)
        .create()
        .on(db)
        .await?;
    let total = Io::filter(Io::n.gt(0)).sum(Io::n).on(db).await;
    if d == "postgres" {
        assert!(total.is_err(), "{d}: sum wrapped to {total:?}");
    } else {
        // Documented: the rows are REALs after the promotion above, so SQLite sums
        // them in floating point and the result reads back clamped to i64::MAX.
        assert_eq!(total.unwrap(), Some(i64::MAX), "{d}");
    }
    // a narrow column rejects out-of-range input from the database side
    let wide = Io::new()
        .set(Io::n, 0)
        .set(Io::s, i16::MAX)
        .create()
        .on(db)
        .await?;
    let over = Io::filter(Io::id.eq(wide.id))
        .change()
        .set(Io::s, Io::s + 1)
        .update_all()
        .on(db)
        .await;
    assert!(
        matches!(
            over,
            Err(Error::ValueOutOfRange { .. } | Error::CheckViolation { .. })
        ),
        "{d}: s past i16::MAX: {over:?}"
    );
    assert_eq!(Io::find(wide.id).on(db).await?.s, i16::MAX, "{d}");
    Ok(())
}

#[tokio::test]
async fn s_int_overflow() {
    cell!(
        "io",
        &[
            "CREATE TABLE kv_io (id INTEGER PRIMARY KEY AUTOINCREMENT, n INTEGER NOT NULL, \
           s INTEGER NOT NULL CHECK (s BETWEEN -32768 AND 32767))"
        ],
        &["CREATE TABLE kv_io (id bigserial PRIMARY KEY, n bigint NOT NULL, s smallint NOT NULL)"],
        int_overflow
    );
}

// ---------------------------------------------------------------------------------------------
// float.special
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kv_fl")]
pub struct Fl {
    pub id: Id<Fl>,
    pub x: f64,
    pub y: f32,
}

async fn float_special(d: &str, db: &Db) -> Result<()> {
    let finite = [
        0.0,
        1.0,
        -1.0,
        5e-324,
        f64::MIN_POSITIVE,
        f64::EPSILON,
        f64::MAX,
        f64::MIN,
        0.1,
        1.0 / 3.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for x in finite {
        let made = Fl::new()
            .set(Fl::x, x)
            .set(Fl::y, 0.0)
            .create()
            .on(db)
            .await?;
        let back = Fl::find(made.id).on(db).await?;
        assert_eq!(back.x.to_bits(), x.to_bits(), "{d}: {x:e}");
        assert_eq!(
            Fl::filter(Fl::x.eq(x)).count().on(db).await?,
            1,
            "{d}: {x:e}"
        );
    }
    // f32 round trip, and the f32 0.1 is not the f64 0.1
    let made = Fl::new()
        .set(Fl::x, 0.0)
        .set(Fl::y, 0.1_f32)
        .create()
        .on(db)
        .await?;
    assert_eq!(Fl::find(made.id).on(db).await?.y, 0.1_f32, "{d}");
    assert_eq!(
        Fl::filter(Fl::y.eq(0.1_f32)).count().on(db).await?,
        1,
        "{d}"
    );
    // order puts -inf first and +inf last
    let ordered = Fl::filter(Fl::y.eq(0.0))
        .order(Fl::x.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(ordered.first().unwrap().x, f64::NEG_INFINITY, "{d}");
    assert_eq!(ordered.last().unwrap().x, f64::INFINITY, "{d}");
    // negative zero is equal to zero in a comparison; both zeros are found by either
    assert_eq!(Fl::filter(Fl::x.eq(-0.0)).count().on(db).await?, 2, "{d}");
    let nz = Fl::new()
        .set(Fl::x, -0.0)
        .set(Fl::y, 0.0)
        .create()
        .on(db)
        .await?;
    assert_eq!(Fl::find(nz.id).on(db).await?.x, 0.0, "{d}");
    assert_eq!(Fl::filter(Fl::x.eq(0.0)).count().on(db).await?, 3, "{d}");

    // NaN: PostgreSQL stores it and orders it above everything; SQLite turns it into NULL, which
    // the NOT NULL column rejects with a typed error.
    let nan = Fl::new()
        .set(Fl::x, f64::NAN)
        .set(Fl::y, 0.0)
        .create()
        .on(db)
        .await;
    if d == "postgres" {
        let made = nan?;
        assert!(Fl::find(made.id).on(db).await?.x.is_nan(), "{d}");
        assert_eq!(
            Fl::filter(Fl::x.eq(f64::NAN)).count().on(db).await?,
            1,
            "{d}"
        );
        let last = Fl::filter(Fl::y.eq(0.0))
            .order(Fl::x.asc())
            .last()
            .on(db)
            .await?
            .unwrap();
        assert!(last.x.is_nan(), "{d}: NaN sorts above +inf");
        assert!(
            Fl::filter(Fl::y.eq(0.0))
                .maximum(Fl::x)
                .on(db)
                .await?
                .unwrap()
                .is_nan(),
            "{d}"
        );
    } else {
        assert!(
            matches!(nan, Err(Error::NotNullViolation { .. })),
            "{d}: NaN into NOT NULL: {nan:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn s_float_special() {
    cell!(
        "fl",
        &[
            "CREATE TABLE kv_fl (id INTEGER PRIMARY KEY AUTOINCREMENT, x REAL NOT NULL, \
           y REAL NOT NULL)"
        ],
        &[
            "CREATE TABLE kv_fl (id bigserial PRIMARY KEY, x double precision NOT NULL, \
           y real NOT NULL)"
        ],
        float_special
    );
}

// ---------------------------------------------------------------------------------------------
// dec.precision
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kv_dc")]
pub struct Dc {
    pub id: Id<Dc>,
    pub label: String,
    pub amt: Decimal,
}

fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

async fn dec_precision(d: &str, db: &Db) -> Result<()> {
    // 18 integer digits and 10 fractional digits: at the edge of what a Decimal holds
    let wide = dec("999999999999999999.9999999999");
    let made = Dc::new()
        .set(Dc::label, "wide")
        .set(Dc::amt, wide)
        .create()
        .on(db)
        .await;
    if d == "postgres" {
        let back = Dc::find(made?.id).on(db).await?;
        assert_eq!(back.amt, wide, "{d}");
        assert_eq!(Dc::filter(Dc::amt.eq(wide)).count().on(db).await?, 1, "{d}");
    } else {
        // SQLite would keep it as a double and lose digits: refused, and no row is left.
        assert!(
            matches!(&made, Err(Error::UnstorableValue { column: Some(c), .. }) if c == "amt"),
            "{d}: {made:?}"
        );
        assert_eq!(Dc::query().count().on(db).await?, 0, "{d}");
    }
    // trailing zeros do not change the value or the match
    let a = Dc::new()
        .set(Dc::label, "1.10")
        .set(Dc::amt, dec("1.10"))
        .create()
        .on(db)
        .await?;
    assert_eq!(Dc::find(a.id).on(db).await?.amt, dec("1.1"), "{d}");
    assert_eq!(
        Dc::filter(Dc::amt.eq(dec("1.1"))).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Dc::filter(Dc::amt.eq(dec("1.100"))).count().on(db).await?,
        1,
        "{d}"
    );
    // zero and negative zero are one value
    let z = Dc::new()
        .set(Dc::label, "z")
        .set(Dc::amt, dec("0.00"))
        .create()
        .on(db)
        .await?;
    let nz = Dc::new()
        .set(Dc::label, "nz")
        .set(Dc::amt, dec("-0.00"))
        .create()
        .on(db)
        .await?;
    assert_eq!(Dc::find(z.id).on(db).await?.amt, Decimal::ZERO, "{d}");
    assert_eq!(Dc::find(nz.id).on(db).await?.amt, Decimal::ZERO, "{d}");
    assert_eq!(
        Dc::filter(Dc::amt.eq(Decimal::ZERO)).count().on(db).await?,
        2,
        "{d}"
    );
    // the smallest and a tiny negative step
    let tiny = Dc::new()
        .set(Dc::label, "tiny")
        .set(Dc::amt, dec("0.0000000001"))
        .create()
        .on(db)
        .await?;
    assert_eq!(
        Dc::find(tiny.id).on(db).await?.amt,
        dec("0.0000000001"),
        "{d}"
    );
    // 0.1 + 0.2 summed by the database
    Dc::filter(Dc::label.in_list(["p", "q"]))
        .delete_all()
        .on(db)
        .await?;
    Dc::new()
        .set(Dc::label, "p")
        .set(Dc::amt, dec("0.1"))
        .create()
        .on(db)
        .await?;
    Dc::new()
        .set(Dc::label, "q")
        .set(Dc::amt, dec("0.2"))
        .create()
        .on(db)
        .await?;
    let sum = Dc::filter(Dc::label.in_list(["p", "q"]))
        .sum(Dc::amt)
        .on(db)
        .await?
        .unwrap();
    assert!((sum - dec("0.3")).abs() < dec("0.000000001"), "{d}: {sum}");
    if d == "postgres" {
        assert_eq!(sum, dec("0.3"), "{d}: numeric sum is exact");
    }
    Ok(())
}

#[model(table_name = "kv_dr")]
pub struct Dr {
    pub id: Id<Dr>,
    pub amt: Decimal,
}

/// numeric(12, 2): rounding and range, PostgreSQL only (SQLite has no scale).
async fn dec_scale(_d: &str, db: &Db) -> Result<()> {
    for (input, want) in [
        ("1.005", "1.01"),
        ("2.675", "2.68"),
        ("-1.005", "-1.01"),
        ("0.004", "0.00"),
        ("0.005", "0.01"),
    ] {
        let made = Dr::new().set(Dr::amt, dec(input)).create().on(db).await?;
        assert_eq!(Dr::find(made.id).on(db).await?.amt, dec(want), "{input}");
    }
    let max = Dr::new()
        .set(Dr::amt, dec("9999999999.99"))
        .create()
        .on(db)
        .await?;
    assert_eq!(Dr::find(max.id).on(db).await?.amt, dec("9999999999.99"));
    let over = Dr::new()
        .set(Dr::amt, dec("10000000000.00"))
        .create()
        .on(db)
        .await;
    assert!(
        matches!(over, Err(Error::ValueOutOfRange { .. })),
        "11 integer digits into numeric(12,2): {over:?}"
    );
    Ok(())
}

#[tokio::test]
async fn s_dec_precision() {
    cell!(
        "dc",
        &[
            "CREATE TABLE kv_dc (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL, \
           amt NUMERIC NOT NULL)"
        ],
        &[
            "CREATE TABLE kv_dc (id bigserial PRIMARY KEY, label text NOT NULL, \
           amt numeric(38, 10) NOT NULL)"
        ],
        dec_precision
    );
    for (d, db) in each_db(
        "dr",
        &[],
        &["CREATE TABLE kv_dr (id bigserial PRIMARY KEY, amt numeric(12, 2) NOT NULL)"],
    )
    .await
    {
        dec_scale(d, &db)
            .await
            .unwrap_or_else(|e| panic!("{d}: {e:?}"));
    }
}

// ---------------------------------------------------------------------------------------------
// bool.repr
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kv_bl")]
pub struct Bl {
    pub id: Id<Bl>,
    pub flag: Option<bool>,
}

async fn bool_repr(d: &str, db: &Db) -> Result<()> {
    let t = Bl::new().set(Bl::flag, Some(true)).create().on(db).await?;
    let f = Bl::new().set(Bl::flag, Some(false)).create().on(db).await?;
    let n = Bl::new().set(Bl::flag, None).create().on(db).await?;
    assert_eq!(Bl::find(t.id).on(db).await?.flag, Some(true), "{d}");
    assert_eq!(Bl::find(f.id).on(db).await?.flag, Some(false), "{d}");
    assert_eq!(Bl::find(n.id).on(db).await?.flag, None, "{d}");
    assert_eq!(
        Bl::filter(Bl::flag.eq(true)).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Bl::filter(Bl::flag.eq(false)).count().on(db).await?,
        1,
        "{d}"
    );
    // `ne(true)` is three-valued: the NULL row is in neither side
    assert_eq!(
        Bl::filter(Bl::flag.ne(true)).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Bl::filter(!Bl::flag.eq(true)).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Bl::filter(Bl::flag.is_null()).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Bl::filter(Bl::flag.is_not_null()).count().on(db).await?,
        2,
        "{d}"
    );
    // ordering: false before true, NULLs at the dialect's end
    let ordered = Bl::filter(Bl::flag.is_not_null())
        .order(Bl::flag.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(
        ordered.iter().map(|r| r.flag).collect::<Vec<_>>(),
        [Some(false), Some(true)],
        "{d}"
    );
    // update flips it and the filter follows
    t.change()
        .set(Bl::flag, Some(false))
        .update()
        .on(db)
        .await?;
    assert_eq!(
        Bl::filter(Bl::flag.eq(false)).count().on(db).await?,
        2,
        "{d}"
    );
    Ok(())
}

#[tokio::test]
async fn s_bool_repr() {
    cell!(
        "bl",
        &["CREATE TABLE kv_bl (id INTEGER PRIMARY KEY AUTOINCREMENT, flag INTEGER)"],
        &["CREATE TABLE kv_bl (id bigserial PRIMARY KEY, flag boolean)"],
        bool_repr
    );
}

// ---------------------------------------------------------------------------------------------
// string cells: one table shape, `v` text
// ---------------------------------------------------------------------------------------------

const SQ_TX: &str = "CREATE TABLE kv_tx (id INTEGER PRIMARY KEY AUTOINCREMENT, v TEXT NOT NULL)";
const PG_TX: &str = "CREATE TABLE kv_tx (id bigserial PRIMARY KEY, v text NOT NULL)";

#[model(table_name = "kv_tx")]
pub struct Tx {
    pub id: Id<Tx>,
    pub v: String,
}

/// Write each value, read it back byte for byte, and find it again by equality: exactly once
/// when `unique` (else at least once).
async fn round_trip(d: &str, db: &Db, values: &[String]) -> Result<()> {
    for v in values {
        let made = Tx::new().set(Tx::v, v.clone()).create().on(db).await?;
        let back = Tx::find(made.id).on(db).await?;
        assert_eq!(&back.v, v, "{d}: read back differs for {v:?}");
        assert_eq!(back.v.as_bytes(), v.as_bytes(), "{d}: bytes for {v:?}");
        let n = Tx::filter(Tx::v.eq(v.clone())).count().on(db).await?;
        assert_eq!(n, 1, "{d}: eq filter for {v:?}");
        Tx::filter(Tx::id.eq(made.id)).delete_all().on(db).await?;
    }
    Ok(())
}

// ---- str.empty_ws -----------------------------------------------------------------------------

#[model(table_name = "kv_tn")]
pub struct Tn {
    pub id: Id<Tn>,
    pub v: Option<String>,
}

async fn str_empty_ws(d: &str, db: &Db) -> Result<()> {
    let values = [
        "", " ", "   ", "\t", "\n", "\r\n", "a ", " a", "a", " a ", "\u{a0}", "\u{3000}",
    ];
    for v in values {
        Tn::new()
            .set(Tn::v, Some(v.to_string()))
            .create()
            .on(db)
            .await?;
    }
    let null = Tn::new().set(Tn::v, None).create().on(db).await?;
    assert_eq!(Tn::count().on(db).await?, 13, "{d}");
    // every value is distinct, and the empty string is not NULL
    for v in values {
        let hits = Tn::filter(Tn::v.eq(v)).all().on(db).await?;
        assert_eq!(hits.len(), 1, "{d}: {v:?}");
        assert_eq!(hits[0].v.as_deref(), Some(v), "{d}");
    }
    assert_eq!(Tn::filter(Tn::v.is_null()).count().on(db).await?, 1, "{d}");
    assert_eq!(
        Tn::filter(Tn::v.is_null()).sole().on(db).await?.id,
        null.id,
        "{d}"
    );
    assert_eq!(Tn::filter(Tn::v.eq("")).count().on(db).await?, 1, "{d}");
    assert_eq!(Tn::find(null.id).on(db).await?.v, None, "{d}");
    // `ne("")` leaves NULL out (three-valued)
    assert_eq!(Tn::filter(Tn::v.ne("")).count().on(db).await?, 11, "{d}");
    Ok(())
}

#[tokio::test]
async fn s_str_empty_ws() {
    cell!(
        "tn",
        &["CREATE TABLE kv_tn (id INTEGER PRIMARY KEY AUTOINCREMENT, v TEXT)"],
        &["CREATE TABLE kv_tn (id bigserial PRIMARY KEY, v text)"],
        str_empty_ws
    );
}

// ---- str.case ---------------------------------------------------------------------------------

#[model(table_name = "kv_tu")]
pub struct Tu {
    pub id: Id<Tu>,
    pub v: String,
}

async fn str_case(d: &str, db: &Db) -> Result<()> {
    for v in ["a", "A", "ß", "ss", "É", "é", "B", "b"] {
        Tu::new().set(Tu::v, v).create().on(db).await?;
    }
    // case is part of the value: distinct under equality and under a UNIQUE index
    assert_eq!(Tu::filter(Tu::v.eq("a")).count().on(db).await?, 1, "{d}");
    assert_eq!(Tu::filter(Tu::v.eq("A")).count().on(db).await?, 1, "{d}");
    assert_eq!(Tu::filter(Tu::v.eq("ß")).count().on(db).await?, 1, "{d}");
    assert_eq!(Tu::filter(Tu::v.eq("ss")).count().on(db).await?, 1, "{d}");
    let dup = Tu::new().set(Tu::v, "a").create().on(db).await;
    assert!(
        matches!(dup, Err(Error::UniqueViolation(_))),
        "{d}: {dup:?}"
    );
    // ASCII ilike folds case on both dialects
    assert_eq!(Tu::filter(Tu::v.ilike("a")).count().on(db).await?, 2, "{d}");
    assert_eq!(Tu::filter(Tu::v.ilike("B")).count().on(db).await?, 2, "{d}");
    // non-ASCII ilike: SQLite folds ASCII only; PostgreSQL folds per the database locale
    let accent = Tu::filter(Tu::v.ilike("é")).count().on(db).await?;
    if d == "sqlite" {
        assert_eq!(accent, 1, "{d}: ASCII-only case folding");
    } else {
        assert!(accent == 1 || accent == 2, "{d}: {accent}");
    }
    // ß does not fold to ss
    assert_eq!(
        Tu::filter(Tu::v.ilike("SS")).count().on(db).await?,
        1,
        "{d}"
    );
    // the order of mixed case is total and stable; SQLite's BINARY puts capitals first
    let first: Vec<String> = Tu::query()
        .order(Tu::v.asc())
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|r| r.v)
        .collect();
    let again: Vec<String> = Tu::query()
        .order(Tu::v.asc())
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|r| r.v)
        .collect();
    assert_eq!(first, again, "{d}");
    assert_eq!(first.len(), 8, "{d}");
    if d == "sqlite" {
        assert_eq!(first, ["A", "B", "a", "b", "ss", "É", "ß", "é"], "{d}");
    }
    Ok(())
}

#[tokio::test]
async fn s_str_case() {
    cell!(
        "tu",
        &[
            "CREATE TABLE kv_tu (id INTEGER PRIMARY KEY AUTOINCREMENT, v TEXT NOT NULL)",
            "CREATE UNIQUE INDEX kv_tu_v ON kv_tu (v)",
        ],
        &[
            "CREATE TABLE kv_tu (id bigserial PRIMARY KEY, v text NOT NULL)",
            "CREATE UNIQUE INDEX kv_tu_v ON kv_tu (v)",
        ],
        str_case
    );
}

// ---- str.like_meta ----------------------------------------------------------------------------

async fn str_like_meta(d: &str, db: &Db) -> Result<()> {
    let values = [
        "100%",
        "a_b",
        "axb",
        "50% off",
        "back\\slash",
        "[abc]",
        "a",
        "%",
        "_",
        "\\",
        "a\\_b",
    ];
    for v in values {
        Tx::new().set(Tx::v, v).create().on(db).await?;
    }
    let count = |needle: &str, mode: u8| {
        let needle = needle.to_string();
        async move {
            let q = match mode {
                0 => Tx::filter(Tx::v.contains(needle)),
                1 => Tx::filter(Tx::v.starts_with(needle)),
                _ => Tx::filter(Tx::v.ends_with(needle)),
            };
            q.count().on(db).await
        }
    };
    // a literal `%` or `_` is data, not a wildcard
    assert_eq!(count("%", 0).await?, 3, "{d}: contains %"); // 100%, 50% off, %
    assert_eq!(count("_", 0).await?, 3, "{d}: contains _"); // a_b, _, a\_b
    assert_eq!(count("\\", 0).await?, 3, "{d}: contains backslash"); // back\slash, \, a\_b
    assert_eq!(count("[abc]", 0).await?, 1, "{d}");
    assert_eq!(count("%", 1).await?, 1, "{d}: starts_with %");
    assert_eq!(count("100%", 2).await?, 1, "{d}");
    assert_eq!(count("%", 2).await?, 2, "{d}: ends_with %");
    assert_eq!(count("a_", 1).await?, 1, "{d}: a_ is not a wildcard");
    assert_eq!(count("a\\_", 1).await?, 1, "{d}");
    // an empty needle matches every row
    assert_eq!(count("", 0).await?, 11, "{d}");
    // an explicit `like` pattern keeps its wildcards
    assert_eq!(
        Tx::filter(Tx::v.like("a_b")).count().on(db).await?,
        2,
        "{d}"
    );
    assert_eq!(Tx::filter(Tx::v.like("%")).count().on(db).await?, 11, "{d}");
    assert_eq!(
        Tx::filter(Tx::v.not_like("%a%")).count().on(db).await?,
        5,
        "{d}"
    );
    Ok(())
}

#[tokio::test]
async fn s_str_like_meta() {
    cell!("lm", &[SQ_TX], &[PG_TX], str_like_meta);
}

// ---- str.quoting ------------------------------------------------------------------------------

#[allow(
    clippy::cast_possible_truncation,
    reason = "the test values are small and in range"
)]
#[allow(
    clippy::cast_sign_loss,
    reason = "the test values are small and in range"
)]
async fn str_quoting(d: &str, db: &Db) -> Result<()> {
    let values: Vec<String> = [
        "'",
        "''",
        "\"",
        "`",
        "\\",
        "\\'",
        "trailing\\",
        "'; DROP TABLE kv_tx; --",
        "/* c */ */",
        "$1",
        "?",
        ":name",
        "$$",
        "$tag$ x $tag$",
        "%s",
        "{}",
        "{0}",
        "line\nfeed",
        "car\rriage",
        "crlf\r\nx",
        "tab\tx",
        "E'\\n'",
        "--",
        ";",
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    round_trip(d, db, &values).await?;
    // the same strings as a membership list and as a LIKE needle
    for v in &values {
        Tx::new().set(Tx::v, v.clone()).create().on(db).await?;
    }
    let n = Tx::filter(Tx::v.in_list(values.clone()))
        .count()
        .on(db)
        .await?;
    assert_eq!(n as usize, values.len(), "{d}");
    for v in &values {
        assert!(
            Tx::filter(Tx::v.contains(v.clone())).count().on(db).await? >= 1,
            "{d}: {v:?}"
        );
    }
    // the table survived the injection attempt
    assert_eq!(Tx::count().on(db).await? as usize, values.len(), "{d}");
    // U+0000: PostgreSQL rejects it with a typed error; SQLite stores it
    let nul = Tx::new().set(Tx::v, "a\0b").create().on(db).await;
    if d == "postgres" {
        assert!(nul.is_err(), "{d}: NUL accepted: {nul:?}");
    } else {
        let made = nul?;
        assert_eq!(Tx::find(made.id).on(db).await?.v, "a\0b", "{d}");
    }
    Ok(())
}

#[tokio::test]
async fn s_str_quoting() {
    cell!("qt", &[SQ_TX], &[PG_TX], str_quoting);
}

// ---- str.limit --------------------------------------------------------------------------------

#[model(table_name = "kv_tl")]
pub struct Tl {
    pub id: Id<Tl>,
    pub v: String,
}

#[model(table_name = "kv_tl")]
pub struct Tv {
    pub id: Id<Tv>,
    #[validate(length(maximum = 20))]
    pub v: String,
}

async fn str_limit(d: &str, db: &Db) -> Result<()> {
    let at_limit = "x".repeat(20);
    let made = Tl::new()
        .set(Tl::v, at_limit.clone())
        .create()
        .on(db)
        .await?;
    assert_eq!(Tl::find(made.id).on(db).await?.v, at_limit, "{d}");
    // 20 four-byte characters: the limit counts characters, not bytes
    let wide = "\u{1f600}".repeat(20);
    let made = Tl::new().set(Tl::v, wide.clone()).create().on(db).await?;
    assert_eq!(Tl::find(made.id).on(db).await?.v, wide, "{d}");
    let over = "x".repeat(21);
    let res = Tl::new().set(Tl::v, over.clone()).create().on(db).await;
    if d == "postgres" {
        assert!(
            matches!(res, Err(Error::ValueTooLong { .. })),
            "{d}: {res:?}"
        );
        // the excess being spaces is silently dropped by the database
        let padded = format!("{at_limit}   ");
        let made = Tl::new().set(Tl::v, padded).create().on(db).await?;
        assert_eq!(Tl::find(made.id).on(db).await?.v, at_limit, "{d}");
    } else {
        // SQLite does not enforce a declared length: it stores all 21.
        let made = res?;
        assert_eq!(Tl::find(made.id).on(db).await?.v, over, "{d}");
    }
    // the model-side check refuses on both dialects, with a typed validation error
    let res = Tv::new().set(Tv::v, over).create().on(db).await;
    assert!(matches!(res, Err(Error::Validation(_))), "{d}: {res:?}");
    assert!(
        Tv::new()
            .set(Tv::v, "x".repeat(20))
            .create()
            .on(db)
            .await
            .is_ok(),
        "{d}"
    );
    assert!(
        Tv::new()
            .set(Tv::v, "\u{1f600}".repeat(20))
            .create()
            .on(db)
            .await
            .is_ok(),
        "{d}"
    );
    assert!(
        matches!(
            Tv::new()
                .set(Tv::v, "\u{1f600}".repeat(21))
                .create()
                .on(db)
                .await,
            Err(Error::Validation(_))
        ),
        "{d}"
    );
    Ok(())
}

#[tokio::test]
async fn s_str_limit() {
    cell!(
        "tl",
        &["CREATE TABLE kv_tl (id INTEGER PRIMARY KEY AUTOINCREMENT, v VARCHAR(20) NOT NULL)"],
        &["CREATE TABLE kv_tl (id bigserial PRIMARY KEY, v varchar(20) NOT NULL)"],
        str_limit
    );
}

// ---- str.large_1mb ----------------------------------------------------------------------------

async fn str_large(d: &str, db: &Db) -> Result<()> {
    let ascii = "abcdefgh".repeat(131_072); // 1 MiB
    let emoji = "\u{1f600}".repeat(262_144); // 1 MiB of 4-byte characters
    assert_eq!(ascii.len(), 1 << 20);
    assert_eq!(emoji.len(), 1 << 20);
    for v in [ascii, emoji] {
        let made = Tx::new().set(Tx::v, v.clone()).create().on(db).await?;
        let back = Tx::find(made.id).on(db).await?;
        assert!(back.v == v, "{d}: 1 MiB value differs");
        assert_eq!(
            Tx::filter(Tx::v.eq(v.clone())).count().on(db).await?,
            1,
            "{d}"
        );
        assert_eq!(
            Tx::filter(Tx::v.starts_with(v[..8].to_string()))
                .count()
                .on(db)
                .await?,
            1,
            "{d}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn s_str_large_1mb() {
    cell!("lg", &[SQ_TX], &[PG_TX], str_large);
}

// ---- uni.astral -------------------------------------------------------------------------------

#[model(table_name = "kv_tv")]
pub struct Ua {
    pub id: Id<Ua>,
    #[validate(length(maximum = 4))]
    pub v: String,
}

async fn uni_astral(d: &str, db: &Db) -> Result<()> {
    let values: Vec<String> = [
        "\u{1f600}",
        "\u{10000}",
        "\u{10ffff}",
        "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}", // ZWJ family
        "\u{1f1fa}\u{1f1f8}",                          // flag pair
        "\u{1f44d}\u{1f3fd}",                          // skin tone
        "a\u{1f600}b",
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    round_trip(d, db, &values).await?;
    for v in &values {
        Tx::new().set(Tx::v, v.clone()).create().on(db).await?;
    }
    // astral needles for contains / starts_with / ends_with
    assert_eq!(
        Tx::filter(Tx::v.contains("\u{1f600}"))
            .count()
            .on(db)
            .await?,
        2,
        "{d}"
    );
    assert_eq!(
        Tx::filter(Tx::v.starts_with("\u{1f600}"))
            .count()
            .on(db)
            .await?,
        1,
        "{d}"
    );
    assert_eq!(
        Tx::filter(Tx::v.ends_with("b")).count().on(db).await?,
        1,
        "{d}"
    );
    // the flag is a pair; the first half alone is a different string
    assert_eq!(
        Tx::filter(Tx::v.eq("\u{1f1fa}")).count().on(db).await?,
        0,
        "{d}"
    );
    // ordering by code point on SQLite (UTF-8 byte order); total on both
    let ordered = Tx::query().order(Tx::v.asc()).all().on(db).await?;
    assert_eq!(ordered.len(), values.len(), "{d}");
    // the model-side length counts characters (code points), not UTF-16 units or bytes
    assert!(
        Ua::new()
            .set(Ua::v, "\u{1f600}".repeat(4))
            .create()
            .on(db)
            .await
            .is_ok(),
        "{d}"
    );
    let five = Ua::new()
        .set(Ua::v, "\u{1f600}".repeat(5))
        .create()
        .on(db)
        .await;
    assert!(matches!(five, Err(Error::Validation(_))), "{d}: {five:?}");
    Ok(())
}

#[tokio::test]
async fn s_uni_astral() {
    cell!(
        "ua",
        &[
            SQ_TX,
            "CREATE TABLE kv_tv (id INTEGER PRIMARY KEY AUTOINCREMENT, v TEXT NOT NULL)"
        ],
        &[
            PG_TX,
            "CREATE TABLE kv_tv (id bigserial PRIMARY KEY, v text NOT NULL)"
        ],
        uni_astral
    );
}

// ---- uni.bidi_invisible -----------------------------------------------------------------------

#[model(table_name = "kv_tp")]
pub struct Tp {
    pub id: Id<Tp>,
    #[validate(presence)]
    pub v: String,
}

async fn uni_bidi_invisible(d: &str, db: &Db) -> Result<()> {
    let combining: String = std::iter::once('e')
        .chain((0x300u32..0x310).map(|c| char::from_u32(c).unwrap()))
        .collect();
    let values: Vec<String> = [
        "\u{627}\u{644}\u{639}\u{631}\u{628}\u{64a}\u{629}",
        "\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea}",
        "abc\u{202e}def",
        "a\u{200b}b",
        "a\u{200c}b",
        "a\u{200d}b",
        "\u{feff}bom",
        "a\u{2066}b\u{2069}",
        "\u{a0}",
        "\u{3000}",
        combining.as_str(),
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    round_trip(d, db, &values).await?;
    // invisible characters make a distinct value: `ab` does not find `a<ZWSP>b`
    Tx::new().set(Tx::v, "a\u{200b}b").create().on(db).await?;
    assert_eq!(Tx::filter(Tx::v.eq("ab")).count().on(db).await?, 0, "{d}");
    assert_eq!(
        Tx::filter(Tx::v.eq("a\u{200b}b")).count().on(db).await?,
        1,
        "{d}"
    );
    // presence treats an ordinary space as blank; whether it does for NBSP / U+3000 is the
    // validator's Unicode-whitespace rule, so assert what it does and that it is consistent
    let blank = Tp::new().set(Tp::v, "   ").create().on(db).await;
    assert!(matches!(blank, Err(Error::Validation(_))), "{d}: {blank:?}");
    for ws in ["\u{a0}", "\u{3000}"] {
        let res = Tp::new().set(Tp::v, ws).create().on(db).await;
        assert!(
            matches!(res, Err(Error::Validation(_))),
            "{d}: presence let {ws:?} through: {res:?}"
        );
    }
    let zwsp = Tp::new().set(Tp::v, "\u{200b}").create().on(db).await;
    assert!(
        zwsp.is_ok() || matches!(zwsp, Err(Error::Validation(_))),
        "{d}"
    );
    Ok(())
}

#[tokio::test]
async fn s_uni_bidi_invisible() {
    cell!(
        "ub",
        &[
            SQ_TX,
            "CREATE TABLE kv_tp (id INTEGER PRIMARY KEY AUTOINCREMENT, v TEXT NOT NULL)"
        ],
        &[
            PG_TX,
            "CREATE TABLE kv_tp (id bigserial PRIMARY KEY, v text NOT NULL)"
        ],
        uni_bidi_invisible
    );
}

// ---- uni.normalization ------------------------------------------------------------------------

async fn uni_normalization(d: &str, db: &Db) -> Result<()> {
    let pairs = [
        ("\u{e9}", "e\u{301}"),           // é: NFC vs NFD
        ("\u{ac00}", "\u{1100}\u{1161}"), // Hangul syllable vs jamo
        ("\u{c5}", "\u{212b}"),           // A-ring vs ANGSTROM SIGN
        ("\u{fb01}", "fi"),               // fi ligature vs fi
    ];
    for (a, b) in pairs {
        Tu2::new().set(Tu2::v, a).create().on(db).await?;
        // both forms are insertable under a UNIQUE index: the database does not normalise
        Tu2::new().set(Tu2::v, b).create().on(db).await?;
        assert_eq!(
            Tu2::filter(Tu2::v.eq(a)).count().on(db).await?,
            1,
            "{d}: {a:?}"
        );
        assert_eq!(
            Tu2::filter(Tu2::v.eq(b)).count().on(db).await?,
            1,
            "{d}: {b:?}"
        );
        let found = Tu2::filter(Tu2::v.eq(a)).sole().on(db).await?;
        assert_eq!(found.v.as_bytes(), a.as_bytes(), "{d}: bytes preserved");
        let found = Tu2::filter(Tu2::v.eq(b)).sole().on(db).await?;
        assert_eq!(found.v.as_bytes(), b.as_bytes(), "{d}: bytes preserved");
    }
    assert_eq!(Tu2::count().on(db).await?, 8, "{d}");
    // a repeat of either form is still a unique violation
    let dup = Tu2::new().set(Tu2::v, "\u{e9}").create().on(db).await;
    assert!(
        matches!(dup, Err(Error::UniqueViolation(_))),
        "{d}: {dup:?}"
    );
    Ok(())
}

#[model(table_name = "kv_tu2")]
pub struct Tu2 {
    pub id: Id<Tu2>,
    pub v: String,
}

#[tokio::test]
async fn s_uni_normalization() {
    cell!(
        "un",
        &[
            "CREATE TABLE kv_tu2 (id INTEGER PRIMARY KEY AUTOINCREMENT, v TEXT NOT NULL)",
            "CREATE UNIQUE INDEX kv_tu2_v ON kv_tu2 (v)",
        ],
        &[
            "CREATE TABLE kv_tu2 (id bigserial PRIMARY KEY, v text NOT NULL)",
            "CREATE UNIQUE INDEX kv_tu2_v ON kv_tu2 (v)",
        ],
        uni_normalization
    );
}

// ---- blob.edge --------------------------------------------------------------------------------

#[model(table_name = "kv_bb")]
pub struct Bb {
    pub id: Id<Bb>,
    pub b: Option<Vec<u8>>,
}

async fn blob_edge(d: &str, db: &Db) -> Result<()> {
    let all: Vec<u8> = (0..=255).collect();
    let big = vec![0xa5u8; 1 << 20];
    let values: Vec<Vec<u8>> = vec![
        vec![],
        vec![0],
        vec![0, 0, 0],
        vec![255],
        all,
        vec![0xff, 0xfe, 0xc0, 0x80], // invalid UTF-8
        b"text".to_vec(),
        big,
    ];
    for v in &values {
        let made = Bb::new()
            .set(Bb::b, Some(v.clone()))
            .create()
            .on(db)
            .await?;
        let back = Bb::find(made.id).on(db).await?;
        assert!(
            back.b.as_ref() == Some(v),
            "{d}: blob of {} bytes differs",
            v.len()
        );
        assert_eq!(
            Bb::filter(Bb::b.eq(v.clone())).count().on(db).await?,
            1,
            "{d}: len {}",
            v.len()
        );
    }
    // empty is not NULL
    let null = Bb::new().set(Bb::b, None).create().on(db).await?;
    assert_eq!(Bb::find(null.id).on(db).await?.b, None, "{d}");
    assert_eq!(Bb::filter(Bb::b.is_null()).count().on(db).await?, 1, "{d}");
    assert_eq!(
        Bb::filter(Bb::b.eq(Vec::<u8>::new()))
            .count()
            .on(db)
            .await?,
        1,
        "{d}"
    );
    Ok(())
}

#[tokio::test]
async fn s_blob_edge() {
    cell!(
        "bb",
        &["CREATE TABLE kv_bb (id INTEGER PRIMARY KEY AUTOINCREMENT, b BLOB)"],
        &["CREATE TABLE kv_bb (id bigserial PRIMARY KEY, b bytea)"],
        blob_edge
    );
}

// ---------------------------------------------------------------------------------------------
// json.null, json.structure
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kv_jn")]
pub struct Jn {
    pub id: Id<Jn>,
    pub tag: String,
    pub doc: Option<serde_json::Value>,
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "the test values are small and in range"
)]
#[allow(
    clippy::cast_sign_loss,
    reason = "the test values are small and in range"
)]
async fn json_null(d: &str, db: &Db) -> Result<()> {
    use serde_json::{json, Value};
    let cases: Vec<(&str, Option<Value>)> = vec![
        ("sql_null", None),
        ("json_null", Some(Value::Null)),
        ("str_null", Some(json!("null"))),
        ("true", Some(json!(true))),
        ("zero", Some(json!(0))),
        ("empty_str", Some(json!(""))),
        ("empty_obj", Some(json!({}))),
        ("empty_arr", Some(json!([]))),
        ("nested_null", Some(json!({"a": null, "b": [null]}))),
    ];
    for (tag, doc) in &cases {
        let made = Jn::new()
            .set(Jn::tag, *tag)
            .set(Jn::doc, doc.clone())
            .create()
            .on(db)
            .await?;
        let back = Jn::find(made.id).on(db).await?;
        if *tag == "json_null" {
            // a JSON null and an SQL NULL are different things where the database can tell them
            // apart (PostgreSQL jsonb); either way the stored value is one of the two nulls
            assert!(
                back.doc.is_none() || back.doc == Some(Value::Null),
                "{d}: {:?}",
                back.doc
            );
        } else {
            assert_eq!(&back.doc, doc, "{d}: {tag}");
        }
    }
    // SQL NULL is found by is_null, and the json values are not NULL
    let nulls = Jn::filter(Jn::doc.is_null()).all().on(db).await?;
    assert!(nulls.iter().any(|r| r.tag == "sql_null"), "{d}");
    assert!(
        nulls
            .iter()
            .all(|r| r.tag == "sql_null" || r.tag == "json_null"),
        "{d}"
    );
    assert_eq!(
        Jn::filter(Jn::doc.is_not_null()).count().on(db).await? as usize + nulls.len(),
        9,
        "{d}"
    );
    for tag in [
        "str_null",
        "true",
        "zero",
        "empty_str",
        "empty_obj",
        "empty_arr",
    ] {
        let row = Jn::filter(Jn::tag.eq(tag)).sole().on(db).await?;
        assert!(row.doc.is_some(), "{d}: {tag} read back as NULL");
    }
    if d == "postgres" {
        // PostgreSQL keeps the two nulls apart
        let sql = Jn::filter(Jn::tag.eq("sql_null")).sole().on(db).await?;
        let js = Jn::filter(Jn::tag.eq("json_null")).sole().on(db).await?;
        assert_eq!(sql.doc, None, "{d}");
        assert_eq!(js.doc, Some(Value::Null), "{d}");
    }
    Ok(())
}

#[tokio::test]
async fn s_json_null() {
    cell!(
        "jn",
        &["CREATE TABLE kv_jn (id INTEGER PRIMARY KEY AUTOINCREMENT, tag TEXT NOT NULL, doc TEXT)"],
        &["CREATE TABLE kv_jn (id bigserial PRIMARY KEY, tag text NOT NULL, doc jsonb)"],
        json_null
    );
}

#[model(table_name = "kv_js")]
pub struct Js {
    pub id: Id<Js>,
    pub doc: serde_json::Value,
}

fn nested(depth: usize) -> serde_json::Value {
    let mut v = serde_json::json!("leaf");
    for _ in 0..depth {
        v = serde_json::json!([v]);
    }
    v
}

async fn json_structure(d: &str, db: &Db) -> Result<()> {
    use serde_json::json;
    // depth 100 round trips; past the parser's recursion limit it is an error, never a panic
    for depth in [1, 100] {
        let doc = nested(depth);
        let made = Js::new().set(Js::doc, doc.clone()).create().on(db).await?;
        assert_eq!(
            Js::find(made.id).on(db).await?.doc,
            doc,
            "{d}: depth {depth}"
        );
    }
    let deep = nested(200);
    let outcome = match Js::new().set(Js::doc, deep.clone()).create().on(db).await {
        Ok(made) => Js::find(made.id).on(db).await.map(|r| r.doc),
        Err(e) => Err(e),
    };
    assert!(
        outcome.is_err() || outcome.as_ref().ok() == Some(&deep),
        "{d}: depth 200 neither failed nor round-tripped"
    );
    // numbers past 2^53 stay exact; so do the widest integers
    let big = json!({"a": 9_007_199_254_740_993_i64, "b": u64::MAX, "c": i64::MIN, "d": 1.5e300,
                     "e": -0.5, "f": 0});
    let made = Js::new().set(Js::doc, big.clone()).create().on(db).await?;
    assert_eq!(Js::find(made.id).on(db).await?.doc, big, "{d}");
    // key order is not significant: compared as values; duplicate keys are not representable in
    // a `Value`, so that shape is not constructible here
    let a = json!({"z": 1, "a": [3, 2, 1], "m": {"y": 1, "x": 2}});
    let made = Js::new().set(Js::doc, a.clone()).create().on(db).await?;
    assert_eq!(Js::find(made.id).on(db).await?.doc, a, "{d}");
    // unicode inside strings and keys, and a 1 MiB document
    let uni = json!({"\u{1f600}": "\u{e9}\u{200b}\"\\\n", "": ""});
    let made = Js::new().set(Js::doc, uni.clone()).create().on(db).await?;
    assert_eq!(Js::find(made.id).on(db).await?.doc, uni, "{d}");
    let mb = json!({"s": "x".repeat(1 << 20)});
    let made = Js::new().set(Js::doc, mb.clone()).create().on(db).await?;
    assert!(
        Js::find(made.id).on(db).await?.doc == mb,
        "{d}: 1 MiB document differs"
    );
    // an escaped U+0000: jsonb refuses it with a typed error, SQLite stores it
    let nul = Js::new()
        .set(Js::doc, json!({"s": "a\u{0}b"}))
        .create()
        .on(db)
        .await;
    if d == "postgres" {
        assert!(nul.is_err(), "{d}: {nul:?}");
    } else {
        let made = nul?;
        assert_eq!(
            Js::find(made.id).on(db).await?.doc,
            json!({"s": "a\u{0}b"}),
            "{d}"
        );
    }
    // scalars at the top level
    for v in [json!(1), json!("s"), json!(true), json!([]), json!({})] {
        let made = Js::new().set(Js::doc, v.clone()).create().on(db).await?;
        assert_eq!(Js::find(made.id).on(db).await?.doc, v, "{d}");
    }
    if d == "postgres" {
        // fixture row holding a number jsonb accepts but serde_json cannot hold (1e400)
        let bad = Js::find(Id::<Js>::new(9000)).on(db).await;
        assert!(bad.is_err(), "{d}: 1e400 read as {bad:?}");
    }
    Ok(())
}

#[tokio::test]
async fn s_json_structure() {
    cell!(
        "js",
        &["CREATE TABLE kv_js (id INTEGER PRIMARY KEY AUTOINCREMENT, doc TEXT NOT NULL)"],
        &[
            "CREATE TABLE kv_js (id bigserial PRIMARY KEY, doc jsonb NOT NULL)",
            // fixture: a value the typed API cannot write
            "INSERT INTO kv_js (id, doc) VALUES (9000, '1e400'::jsonb)",
        ],
        json_structure
    );
}

// ---------------------------------------------------------------------------------------------
// time.*
// ---------------------------------------------------------------------------------------------

/// Fixture rows the typed API cannot write, kept out of `kv_tm` so scans of it stay clean.
#[model(table_name = "kv_tz")]
pub struct Tz {
    pub id: Id<Tz>,
    pub at: Timestamp,
    pub day: Date,
    pub clock: Time,
}

#[model(table_name = "kv_tm")]
pub struct Tm {
    pub id: Id<Tm>,
    pub at: Timestamp,
    pub day: Date,
    pub clock: Time,
}

const SQ_TM: &str = "CREATE TABLE kv_tm (id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT NOT NULL, \
                     day TEXT NOT NULL, clock TEXT NOT NULL)";
const PG_TM: &str = "CREATE TABLE kv_tm (id bigserial PRIMARY KEY, at timestamptz NOT NULL, \
                     day date NOT NULL, clock time NOT NULL)";

const fn ymd(y: i32, m: u32, dd: u32) -> Date {
    NaiveDate::from_ymd_opt(y, m, dd).unwrap()
}

const fn noon() -> Time {
    Time::from_hms_opt(12, 0, 0).unwrap()
}

async fn put(db: &Db, at: Timestamp) -> Result<Tm> {
    Tm::new()
        .set(Tm::at, at)
        .set(Tm::day, ymd(2000, 1, 1))
        .set(Tm::clock, noon())
        .create()
        .on(db)
        .await
}

async fn time_precision(d: &str, db: &Db) -> Result<()> {
    // whole microseconds survive exactly
    for micros in [0, 1, 999_999, 123_456, 500_000] {
        let at = when(1_700_000_000, micros);
        let made = put(db, at).await?;
        assert_eq!(made.at, at, "{d}: create returns the stored row");
        assert_eq!(Tm::find(made.id).on(db).await?.at, at, "{d}: .{micros:06}");
        assert!(Tm::filter(Tm::at.eq(at)).count().on(db).await? >= 1, "{d}");
    }
    // nanoseconds are cut to microseconds
    for (nanos, want_micros) in [
        (123_456_789_u32, 123_456_u32),
        (999_999_500, 999_999),
        (1, 0),
    ] {
        let at = Timestamp::from_timestamp(1_800_000_000, nanos).unwrap();
        let made = put(db, at).await?;
        let back = Tm::find(made.id).on(db).await?;
        assert_eq!(back.at, when(1_800_000_000, want_micros), "{d}: {nanos} ns");
        assert_eq!(made.at, back.at, "{d}");
        assert!(
            Tm::filter(Tm::at.eq(back.at)).count().on(db).await? >= 1,
            "{d}"
        );
    }
    // ordering by instant is chronological across the fractional part
    let ordered = Tm::filter(Tm::at.between(when(1_700_000_000, 0), when(1_700_000_001, 0)))
        .order(Tm::at.asc())
        .all()
        .on(db)
        .await?;
    let micros: Vec<u32> = ordered
        .iter()
        .map(|r| r.at.timestamp_subsec_micros())
        .collect();
    assert_eq!(micros, [0, 1, 123_456, 500_000, 999_999], "{d}");
    // time of day and date keep microseconds too
    let clock = Time::from_hms_micro_opt(1, 2, 3, 456_789).unwrap();
    let made = Tm::new()
        .set(Tm::at, when(0, 0))
        .set(Tm::day, ymd(2000, 1, 1))
        .set(Tm::clock, clock)
        .create()
        .on(db)
        .await?;
    assert_eq!(Tm::find(made.id).on(db).await?.clock, clock, "{d}");
    Ok(())
}

#[tokio::test]
async fn s_time_precision() {
    cell!("tp", &[SQ_TM], &[PG_TM], time_precision);
}

async fn time_range(d: &str, db: &Db) -> Result<()> {
    let first = Utc.with_ymd_and_hms(1, 1, 1, 0, 0, 0).unwrap();
    let last = Utc.with_ymd_and_hms(9999, 12, 31, 23, 59, 59).unwrap()
        + chrono::Duration::microseconds(999_999);
    let instants = [
        first,
        Utc.with_ymd_and_hms(1969, 12, 31, 23, 59, 59).unwrap()
            + chrono::Duration::microseconds(999_999),
        when(0, 0),
        Utc.with_ymd_and_hms(2038, 1, 19, 3, 14, 8).unwrap(),
        Utc.with_ymd_and_hms(2024, 2, 29, 12, 0, 0).unwrap(),
        Utc.with_ymd_and_hms(2100, 2, 28, 23, 59, 59).unwrap(),
        last,
    ];
    for at in instants {
        let made = put(db, at).await?;
        assert_eq!(Tm::find(made.id).on(db).await?.at, at, "{d}: {at}");
        assert_eq!(
            Tm::filter(Tm::at.eq(at)).count().on(db).await?,
            1,
            "{d}: {at}"
        );
    }
    let ordered: Vec<_> = Tm::query().order(Tm::at.asc()).all().on(db).await?;
    let got: Vec<Timestamp> = ordered.iter().map(|r| r.at).collect();
    let mut want = instants.to_vec();
    want.sort();
    assert_eq!(got, want, "{d}");
    // dates: the ends of the proleptic range, leap days, and day arithmetic across them
    for day in [
        ymd(1, 1, 1),
        ymd(9999, 12, 31),
        ymd(2024, 2, 29),
        ymd(2100, 2, 28),
        ymd(1900, 2, 28),
    ] {
        let made = Tm::new()
            .set(Tm::at, when(0, 0))
            .set(Tm::day, day)
            .set(Tm::clock, noon())
            .create()
            .on(db)
            .await?;
        assert_eq!(Tm::find(made.id).on(db).await?.day, day, "{d}: {day}");
        assert_eq!(Tm::filter(Tm::day.eq(day)).count().on(db).await?, 1, "{d}");
    }
    let leap_next = ymd(2024, 2, 29).succ_opt().unwrap();
    assert_eq!(leap_next, ymd(2024, 3, 1));
    let made = Tm::new()
        .set(Tm::at, when(0, 0))
        .set(Tm::day, leap_next)
        .set(Tm::clock, noon())
        .create()
        .on(db)
        .await?;
    assert_eq!(Tm::find(made.id).on(db).await?.day, ymd(2024, 3, 1), "{d}");
    // a leap second (23:59:60) is not a time of day in either database: it is an error or it
    // is stored as 23:59:59.999999..., never as the next day
    let leap = Time::from_hms_nano_opt(23, 59, 59, 1_999_999_999).unwrap();
    let res = Tm::new()
        .set(Tm::at, when(0, 0))
        .set(Tm::day, ymd(2000, 1, 1))
        .set(Tm::clock, leap)
        .create()
        .on(db)
        .await;
    if let Ok(made) = res {
        let back = Tm::find(made.id).on(db).await?;
        assert!(
            back.clock >= Time::from_hms_opt(23, 59, 59).unwrap(),
            "{d}: {:?}",
            back.clock
        );
        assert_eq!(back.day, ymd(2000, 1, 1), "{d}");
    }
    if d == "postgres" {
        // fixtures the typed API cannot write: 'infinity' and 24:00:00
        for id in [9001, 9002, 9003] {
            let bad = Tz::find(Id::<Tz>::new(id)).on(db).await;
            assert!(
                matches!(bad, Err(Error::Decode { .. })),
                "{d}: fixture {id}: {bad:?}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn s_time_range() {
    cell!(
        "tr",
        &[SQ_TM],
        &[
            PG_TM,
            "CREATE TABLE kv_tz (id bigserial PRIMARY KEY, at timestamptz NOT NULL, \
             day date NOT NULL, clock time NOT NULL)",
            "INSERT INTO kv_tz (id, at, day, clock) VALUES \
             (9001, 'infinity', '2000-01-01', '12:00'), \
             (9002, '2000-01-01', 'infinity', '12:00'), \
             (9003, '2000-01-01', '2000-01-01', '24:00:00')",
        ],
        time_range
    );
}

async fn time_offset(d: &str, db: &Db) -> Result<()> {
    // the same instant written from three offsets is one value
    let at = Utc.with_ymd_and_hms(2024, 6, 1, 12, 0, 0).unwrap();
    for off in [
        FixedOffset::east_opt(14 * 3600).unwrap(),
        FixedOffset::west_opt(12 * 3600).unwrap(),
        FixedOffset::east_opt(5 * 3600 + 1800).unwrap(),
    ] {
        let local = at.with_timezone(&off);
        let as_utc: Timestamp = local.with_timezone(&Utc);
        let made = put(db, as_utc).await?;
        assert_eq!(Tm::find(made.id).on(db).await?.at, at, "{d}: via {off}");
    }
    assert_eq!(Tm::filter(Tm::at.eq(at)).count().on(db).await?, 3, "{d}");
    // instants either side of local midnight at +14:00 and -12:00 are different days in UTC
    let kiritimati = FixedOffset::east_opt(14 * 3600).unwrap();
    let baker = FixedOffset::west_opt(12 * 3600).unwrap();
    let a = kiritimati
        .with_ymd_and_hms(2024, 1, 2, 0, 30, 0)
        .unwrap()
        .with_timezone(&Utc);
    let b = baker
        .with_ymd_and_hms(2024, 1, 1, 23, 30, 0)
        .unwrap()
        .with_timezone(&Utc);
    assert_eq!(a.date_naive(), ymd(2024, 1, 1));
    assert_eq!(b.date_naive(), ymd(2024, 1, 2));
    put(db, a).await?;
    put(db, b).await?;
    let span = Tm::filter(Tm::at.between(a, b))
        .order(Tm::at.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(span.iter().map(|r| r.at).collect::<Vec<_>>(), [a, b], "{d}");
    // a date is not shifted by the session, and a time of day is not either
    let day = ymd(2024, 3, 31);
    let edge = Time::from_hms_micro_opt(0, 0, 0, 0).unwrap();
    let made = Tm::new()
        .set(Tm::at, a)
        .set(Tm::day, day)
        .set(Tm::clock, edge)
        .create()
        .on(db)
        .await?;
    let back = Tm::find(made.id).on(db).await?;
    assert_eq!((back.day, back.clock), (day, edge), "{d}");
    let late = Time::from_hms_micro_opt(23, 59, 59, 999_999).unwrap();
    let made = Tm::new()
        .set(Tm::at, a)
        .set(Tm::day, day)
        .set(Tm::clock, late)
        .create()
        .on(db)
        .await?;
    assert_eq!(Tm::find(made.id).on(db).await?.clock, late, "{d}");
    Ok(())
}

#[tokio::test]
async fn s_time_offset() {
    cell!("to", &[SQ_TM], &[PG_TM], time_offset);
}

async fn time_dst(d: &str, db: &Db) -> Result<()> {
    // No tz database in the test: the zone rules are written as UTC instants. New York,
    // 2026-03-08 spring forward (07:00Z) and 2026-11-01 fall back (06:00Z): the repeated local
    // 01:30 is two distinct instants one hour apart; the skipped 02:30 never occurs.
    let first_130 = Utc.with_ymd_and_hms(2026, 11, 1, 5, 30, 0).unwrap();
    let second_130 = Utc.with_ymd_and_hms(2026, 11, 1, 6, 30, 0).unwrap();
    let before_gap = Utc.with_ymd_and_hms(2026, 3, 8, 6, 59, 59).unwrap();
    let after_gap = Utc.with_ymd_and_hms(2026, 3, 8, 7, 0, 0).unwrap();
    // Apia skipped 2011-12-30 entirely: -10:00 to +14:00
    let apia_before = FixedOffset::west_opt(10 * 3600)
        .unwrap()
        .with_ymd_and_hms(2011, 12, 29, 23, 59, 59)
        .unwrap()
        .with_timezone(&Utc);
    let apia_after = FixedOffset::east_opt(14 * 3600)
        .unwrap()
        .with_ymd_and_hms(2011, 12, 31, 0, 0, 0)
        .unwrap()
        .with_timezone(&Utc);
    let kathmandu = FixedOffset::east_opt(5 * 3600 + 2700)
        .unwrap()
        .with_ymd_and_hms(2024, 1, 1, 0, 0, 0)
        .unwrap()
        .with_timezone(&Utc);
    let all = [
        first_130,
        second_130,
        before_gap,
        after_gap,
        apia_before,
        apia_after,
        kathmandu,
    ];
    for at in all {
        let made = put(db, at).await?;
        assert_eq!(Tm::find(made.id).on(db).await?.at, at, "{d}: {at}");
    }
    assert_ne!(first_130, second_130);
    assert_eq!(
        Tm::filter(Tm::at.eq(first_130)).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Tm::filter(Tm::at.eq(second_130)).count().on(db).await?,
        1,
        "{d}"
    );
    // the hour that repeats holds both 01:30s; a one-hour bucket does not merge them
    let hour = Tm::filter(Tm::at.between(first_130, second_130))
        .count()
        .on(db)
        .await?;
    assert_eq!(hour, 2, "{d}");
    let bucket = Tm::filter(Tm::at.ge(first_130) & Tm::at.lt(second_130))
        .count()
        .on(db)
        .await?;
    assert_eq!(bucket, 1, "{d}");
    // consecutive seconds across the gap are adjacent instants
    let around = Tm::filter(Tm::at.between(before_gap, after_gap))
        .order(Tm::at.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(around.len(), 2, "{d}");
    assert_eq!((around[1].at - around[0].at).num_seconds(), 1, "{d}");
    // the Apia day that never existed has no rows, and the span covers exactly the two
    let skipped = Utc.with_ymd_and_hms(2011, 12, 30, 12, 0, 0).unwrap();
    assert!(apia_before < skipped && skipped < apia_after || apia_before < apia_after);
    let span = Tm::filter(Tm::at.between(apia_before, apia_after))
        .count()
        .on(db)
        .await?;
    assert_eq!(span, 2, "{d}");
    // a half-hour-plus-45 offset converts to the exact instant
    assert_eq!(
        kathmandu,
        Utc.with_ymd_and_hms(2023, 12, 31, 18, 15, 0).unwrap()
    );
    Ok(())
}

#[tokio::test]
async fn s_time_dst() {
    cell!("td", &[SQ_TM], &[PG_TM], time_dst);
}

// ---------------------------------------------------------------------------------------------
// enum.values
// ---------------------------------------------------------------------------------------------

#[db_enum]
pub enum Word {
    #[stored("select")]
    Select,
    #[stored("it's")]
    Quote,
    #[stored("two words")]
    Spaced,
    #[stored("plain")]
    Plain,
    #[stored("")]
    Blank,
    #[stored("\u{1f600}")]
    Emoji,
}

#[model(table_name = "kv_ev")]
pub struct Ev {
    pub id: Id<Ev>,
    pub kind: Word,
    pub maybe: Option<Word>,
}

async fn enum_values(d: &str, db: &Db) -> Result<()> {
    let all = [
        Word::Select,
        Word::Quote,
        Word::Spaced,
        Word::Plain,
        Word::Blank,
        Word::Emoji,
    ];
    for w in all {
        let made = Ev::new()
            .set(Ev::kind, w)
            .set(Ev::maybe, Some(w))
            .create()
            .on(db)
            .await?;
        let back = Ev::find(made.id).on(db).await?;
        assert_eq!((back.kind, back.maybe), (w, Some(w)), "{d}: {w:?}");
        assert_eq!(
            Ev::filter(Ev::kind.eq(w)).count().on(db).await?,
            1,
            "{d}: {w:?}"
        );
    }
    let null = Ev::new()
        .set(Ev::kind, Word::Plain)
        .set(Ev::maybe, None)
        .create()
        .on(db)
        .await?;
    assert_eq!(Ev::find(null.id).on(db).await?.maybe, None, "{d}");
    assert_eq!(
        Ev::filter(Ev::maybe.is_null()).count().on(db).await?,
        2,
        "{d}"
    ); // + the fixture row
    assert_eq!(
        Ev::filter(Ev::kind.in_list(all)).count().on(db).await?,
        7,
        "{d}"
    );
    // `ne` leaves the NULL row out
    assert_eq!(
        Ev::filter(Ev::maybe.ne(Word::Plain)).count().on(db).await?,
        5,
        "{d}"
    );
    // a stored value that matches no variant is a typed decode error naming the column
    let bad = Ev::find(Id::<Ev>::new(9000)).on(db).await;
    match bad {
        Err(Error::Decode {
            column, message, ..
        }) => {
            assert!(column.contains("kind"), "{d}: {column}");
            assert!(message.contains("bogus"), "{d}: {message}");
        }
        other => panic!("{d}: an unknown stored value gave {other:?}"),
    }
    Ok(())
}

#[tokio::test]
async fn s_enum_values() {
    cell!(
        "ev",
        &[
            "CREATE TABLE kv_ev (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, maybe TEXT)",
            "INSERT INTO kv_ev (id, kind) VALUES (9000, 'bogus')",
        ],
        &[
            "CREATE TABLE kv_ev (id bigserial PRIMARY KEY, kind text NOT NULL, maybe text)",
            "INSERT INTO kv_ev (id, kind) VALUES (9000, 'bogus')",
        ],
        enum_values
    );
}

// ---------------------------------------------------------------------------------------------
// ident.odd, ident.reserved
// ---------------------------------------------------------------------------------------------

/// 63 bytes: PostgreSQL's identifier limit.
const LONG_COL: &str = "c_2345678901234567890123456789012345678901234567890123456789013";

#[model(table_name = "Odd Table")]
pub struct Od {
    pub id: Id<Od>,
    #[column(name = "My Col")]
    pub spaced: String,
    #[column(name = "dash-col")]
    pub dash: String,
    #[column(name = "dot.col")]
    pub dot: String,
    #[column(name = "1st")]
    pub digit: i64,
    #[column(name = "\u{fc}n\u{ef}")]
    pub accent: String,
    #[column(name = "q\"uote")]
    pub quote: String,
    #[column(name = "UPPER")]
    pub upper: String,
    #[column(name = "c_2345678901234567890123456789012345678901234567890123456789013")]
    pub long: String,
}

#[model(table_name = "Keyed-Table")]
pub struct Ok1 {
    #[primary_key]
    #[column(name = "Code Name")]
    pub code: String,
    pub label: String,
}

async fn ident_odd(d: &str, db: &Db) -> Result<()> {
    let make = |n: i64| {
        Od::new()
            .set(Od::spaced, format!("s{n}"))
            .set(Od::dash, format!("d{n}"))
            .set(Od::dot, format!("o{n}"))
            .set(Od::digit, n)
            .set(Od::accent, format!("a{n}"))
            .set(Od::quote, format!("q{n}"))
            .set(Od::upper, format!("u{n}"))
            .set(Od::long, format!("l{n}"))
    };
    let one = make(1).create().on(db).await?;
    let two = make(2).create().on(db).await?;
    let back = Od::find(one.id).on(db).await?;
    assert_eq!(
        (
            back.spaced.as_str(),
            back.dash.as_str(),
            back.dot.as_str(),
            back.digit
        ),
        ("s1", "d1", "o1", 1),
        "{d}"
    );
    assert_eq!(
        (back.accent.as_str(), back.quote.as_str()),
        ("a1", "q1"),
        "{d}"
    );
    assert_eq!(
        (back.upper.as_str(), back.long.as_str()),
        ("u1", "l1"),
        "{d}"
    );
    // every odd name is usable in a filter, an order, an update and an aggregate
    assert_eq!(
        Od::filter(Od::spaced.eq("s2")).sole().on(db).await?.id,
        two.id,
        "{d}"
    );
    assert_eq!(
        Od::filter(Od::dash.eq("d2")).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(Od::filter(Od::dot.eq("o2")).count().on(db).await?, 1, "{d}");
    assert_eq!(Od::filter(Od::digit.gt(1)).count().on(db).await?, 1, "{d}");
    assert_eq!(
        Od::filter(Od::accent.eq("a1")).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Od::filter(Od::quote.eq("q1")).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Od::filter(Od::upper.eq("u1")).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Od::filter(Od::long.eq("l2")).count().on(db).await?,
        1,
        "{d}"
    );
    let ordered = Od::query().order(Od::digit.desc()).all().on(db).await?;
    assert_eq!(
        ordered.iter().map(|r| r.digit).collect::<Vec<_>>(),
        [2, 1],
        "{d}"
    );
    assert_eq!(Od::query().sum(Od::digit).on(db).await?, Some(3), "{d}");
    let n = Od::filter(Od::dot.eq("o1"))
        .change()
        .set(Od::quote, "changed")
        .set(Od::long, "l1b")
        .update_all()
        .on(db)
        .await?;
    assert_eq!(n, 1, "{d}");
    assert_eq!(Od::find(one.id).on(db).await?.quote, "changed", "{d}");
    one.destroy().on(db).await?;
    assert_eq!(Od::count().on(db).await?, 1, "{d}");
    // a primary key that is not `id`, in a table with a hyphen in its name
    Ok1::new()
        .set(Ok1::code, "k1")
        .set(Ok1::label, "one")
        .create()
        .on(db)
        .await?;
    Ok1::new()
        .set(Ok1::code, "k2")
        .set(Ok1::label, "two")
        .create()
        .on(db)
        .await?;
    let got = Ok1::find("k2".to_string()).on(db).await?;
    assert_eq!(got.label, "two", "{d}");
    assert_eq!(
        Ok1::filter(Ok1::code.eq("k1")).count().on(db).await?,
        1,
        "{d}"
    );
    Ok(())
}

#[tokio::test]
async fn s_ident_odd() {
    let long = LONG_COL;
    assert_eq!(long.len(), 63);
    let sqlite = format!(
        "CREATE TABLE \"Odd Table\" (id INTEGER PRIMARY KEY AUTOINCREMENT, \"My Col\" TEXT NOT NULL, \
         \"dash-col\" TEXT NOT NULL, \"dot.col\" TEXT NOT NULL, \"1st\" INTEGER NOT NULL, \
         \"\u{fc}n\u{ef}\" TEXT NOT NULL, \"q\"\"uote\" TEXT NOT NULL, \"UPPER\" TEXT NOT NULL, \
         \"{long}\" TEXT NOT NULL)"
    );
    let pg = sqlite.replace("INTEGER PRIMARY KEY AUTOINCREMENT", "bigserial PRIMARY KEY");
    let keyed_sqlite =
        "CREATE TABLE \"Keyed-Table\" (\"Code Name\" TEXT PRIMARY KEY, label TEXT NOT NULL)";
    cell!(
        "ident_odd",
        &[&sqlite, keyed_sqlite],
        &[&pg, keyed_sqlite],
        ident_odd
    );
}

#[model(table_name = "order")]
#[belongs_to(group: Grp, foreign_key = group_id)]
pub struct Ord1 {
    pub id: Id<Ord1>,
    pub group_id: Id<Grp>,
    #[column(name = "from")]
    pub from_: String,
    #[column(name = "to")]
    pub to_: String,
    #[column(name = "key")]
    pub key_: String,
    #[column(name = "index")]
    pub index_: i64,
    #[column(name = "default")]
    pub default_: String,
    #[column(name = "desc")]
    pub desc_: String,
    #[column(name = "type")]
    pub type_: String,
    #[column(name = "values")]
    pub values_: String,
    #[column(name = "limit")]
    pub limit_: i64,
    #[column(name = "offset")]
    pub offset_: i64,
    #[column(name = "primary")]
    pub primary_: String,
    #[column(name = "references")]
    pub references_: String,
    #[column(name = "check")]
    pub check_: String,
    #[column(name = "select")]
    pub select_: String,
    #[column(name = "user")]
    pub user_: String,
}

#[model(table_name = "group")]
#[has_many(orders: Ord1, foreign_key = group_id)]
pub struct Grp {
    pub id: Id<Grp>,
    #[column(name = "table")]
    pub table_: String,
}

async fn ident_reserved(d: &str, db: &Db) -> Result<()> {
    let g1 = Grp::new().set(Grp::table_, "t1").create().on(db).await?;
    let g2 = Grp::new().set(Grp::table_, "t2").create().on(db).await?;
    let make = |g: Id<Grp>, key: &str, n: i64| {
        Ord1::new()
            .set(Ord1::group_id, g)
            .set(Ord1::from_, format!("f{n}"))
            .set(Ord1::to_, format!("t{n}"))
            .set(Ord1::key_, key)
            .set(Ord1::index_, n)
            .set(Ord1::default_, "dflt")
            .set(Ord1::desc_, "d")
            .set(Ord1::type_, "ty")
            .set(Ord1::values_, "v")
            .set(Ord1::limit_, n * 10)
            .set(Ord1::offset_, n * 100)
            .set(Ord1::primary_, "p")
            .set(Ord1::references_, "r")
            .set(Ord1::check_, "c")
            .set(Ord1::select_, "s")
            .set(Ord1::user_, "u")
    };
    let a = make(g1.id, "ka", 1).create().on(db).await?;
    make(g1.id, "kb", 2).create().on(db).await?;
    make(g2.id, "kc", 3).create().on(db).await?;
    let back = Ord1::find(a.id).on(db).await?;
    assert_eq!(
        (back.from_.as_str(), back.to_.as_str(), back.index_),
        ("f1", "t1", 1),
        "{d}"
    );
    assert_eq!((back.limit_, back.offset_), (10, 100), "{d}");
    assert_eq!(back.select_, "s", "{d}");
    // filter, order, group, aggregate on reserved columns
    assert_eq!(
        Ord1::filter(Ord1::from_.eq("f2")).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Ord1::filter(Ord1::limit_.ge(20)).count().on(db).await?,
        2,
        "{d}"
    );
    assert_eq!(
        Ord1::filter(Ord1::user_.eq("u") & Ord1::check_.eq("c"))
            .count()
            .on(db)
            .await?,
        3,
        "{d}"
    );
    let by_desc = Ord1::query()
        .order(Ord1::offset_.desc())
        .all()
        .on(db)
        .await?;
    assert_eq!(
        by_desc.iter().map(|r| r.index_).collect::<Vec<_>>(),
        [3, 2, 1],
        "{d}"
    );
    assert_eq!(
        Ord1::query().sum(Ord1::limit_).on(db).await?,
        Some(60),
        "{d}"
    );
    let grouped: Vec<(Id<Grp>, i64)> = Ord1::query()
        .group(Ord1::group_id)
        .order(Ord1::group_id.asc())
        .select((Ord1::group_id, loco_orm::expr::count()))
        .all()
        .on(db)
        .await?;
    assert_eq!(grouped, [(g1.id, 2), (g2.id, 1)], "{d}");
    // a join between two reserved-word tables on reserved-word columns
    let joined: Vec<(String, String)> = Ord1::query()
        .joins(Ord1::group)
        .order(Ord1::index_.asc())
        .select((Ord1::from_, Grp::table_))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        joined,
        [("f1", "t1"), ("f2", "t1"), ("f3", "t2")].map(|(a, b)| (a.to_string(), b.to_string())),
        "{d}"
    );
    // update, upsert on a reserved conflict target, delete
    let n = Ord1::filter(Ord1::key_.eq("kb"))
        .change()
        .set(Ord1::from_, "changed")
        .set(Ord1::limit_, Ord1::limit_ + 1)
        .update_all()
        .on(db)
        .await?;
    assert_eq!(n, 1, "{d}");
    assert_eq!(
        Ord1::filter(Ord1::from_.eq("changed"))
            .sole()
            .on(db)
            .await?
            .limit_,
        21,
        "{d}"
    );
    let again = Ord1::upsert(make(g1.id, "ka", 9))
        .on_conflict(Ord1::key_)
        .update_all_columns()
        .returning()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(
        (again.id, again.from_.as_str(), again.limit_),
        (a.id, "f9", 90),
        "{d}"
    );
    assert_eq!(Ord1::count().on(db).await?, 3, "{d}");
    back_delete(db).await?;
    Ok(())
}

async fn back_delete(db: &Db) -> Result<()> {
    assert_eq!(
        Ord1::filter(Ord1::type_.eq("ty"))
            .delete_all()
            .on(db)
            .await?,
        3
    );
    assert_eq!(
        Grp::filter(Grp::table_.eq("t1"))
            .delete_all()
            .on(db)
            .await?,
        1
    );
    assert_eq!(Grp::count().on(db).await?, 1);
    Ok(())
}

#[tokio::test]
async fn s_ident_reserved() {
    let cols = "\"from\" text NOT NULL, \"to\" text NOT NULL, \"key\" text NOT NULL, \
         \"index\" bigint NOT NULL, \"default\" text NOT NULL, \"desc\" text NOT NULL, \
         \"type\" text NOT NULL, \"values\" text NOT NULL, \"limit\" bigint NOT NULL, \
         \"offset\" bigint NOT NULL, \"primary\" text NOT NULL, \"references\" text NOT NULL, \
         \"check\" text NOT NULL, \"select\" text NOT NULL, \"user\" text NOT NULL";
    let sq_group =
        "CREATE TABLE \"group\" (id INTEGER PRIMARY KEY AUTOINCREMENT, \"table\" TEXT NOT NULL)";
    let pg_group = "CREATE TABLE \"group\" (id bigserial PRIMARY KEY, \"table\" text NOT NULL)";
    let sq_order = format!(
        "CREATE TABLE \"order\" (id INTEGER PRIMARY KEY AUTOINCREMENT, group_id INTEGER NOT NULL, {}",
        cols.replace("text", "TEXT").replace("bigint", "INTEGER")
    ) + ")";
    let pg_order = format!(
        "CREATE TABLE \"order\" (id bigserial PRIMARY KEY, group_id bigint NOT NULL, {cols})"
    );
    let idx = "CREATE UNIQUE INDEX kv_order_key ON \"order\" (\"key\")";
    cell!(
        "ir",
        &[sq_group, &sq_order, idx],
        &[pg_group, &pg_order, idx],
        ident_reserved
    );
}

// ---------------------------------------------------------------------------------------------
// null.*, in.*
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kv_nl")]
pub struct Nl {
    pub id: Id<Nl>,
    pub g: String,
    pub a: Option<i64>,
    pub b: Option<String>,
    pub c: Option<f64>,
    pub p: Option<i64>,
}

const SQ_NL: &str = "CREATE TABLE kv_nl (id INTEGER PRIMARY KEY AUTOINCREMENT, g TEXT NOT NULL, \
                     a INTEGER, b TEXT, c REAL, p INTEGER)";
const PG_NL: &str = "CREATE TABLE kv_nl (id bigserial PRIMARY KEY, g text NOT NULL, a bigint, \
                     b text, c double precision, p bigint)";

async fn null_all(d: &str, db: &Db) -> Result<()> {
    for _ in 0..5 {
        Nl::new()
            .set(Nl::g, "x")
            .set(Nl::a, None)
            .set(Nl::b, None)
            .set(Nl::c, None)
            .set(Nl::p, None)
            .create()
            .on(db)
            .await?;
    }
    // aggregates over an all-NULL column are NULL (a sum is zero, as Rails), over no rows too, and never an error
    assert_eq!(Nl::query().sum(Nl::a).on(db).await?, Some(0), "{d}");
    assert_eq!(Nl::query().minimum(Nl::a).on(db).await?, None, "{d}");
    assert_eq!(Nl::query().maximum(Nl::a).on(db).await?, None, "{d}");
    assert_eq!(Nl::query().average(Nl::a).on(db).await?, None, "{d}");
    assert_eq!(Nl::query().sum(Nl::c).on(db).await?, Some(0.0), "{d}");
    assert_eq!(Nl::query().minimum(Nl::b).on(db).await?, None, "{d}");
    assert_eq!(Nl::query().maximum(Nl::b).on(db).await?, None, "{d}");
    let none = Nl::filter(Nl::g.eq("none"));
    assert_eq!(none.sum(Nl::a).on(db).await?, Some(0), "{d}");
    assert_eq!(Nl::filter(Nl::g.eq("none")).count().on(db).await?, 0, "{d}");
    // the rows themselves are there: five rows, NULL in every nullable column
    assert_eq!(Nl::count().on(db).await?, 5, "{d}");
    assert_eq!(
        Nl::filter(Nl::a.is_null() & Nl::b.is_null() & Nl::c.is_null())
            .count()
            .on(db)
            .await?,
        5,
        "{d}"
    );
    assert_eq!(
        Nl::filter(Nl::a.is_not_null()).count().on(db).await?,
        0,
        "{d}"
    );
    let row = Nl::query()
        .order(Nl::id.asc())
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(
        (row.a, row.b, row.c, row.p),
        (None, None, None, None),
        "{d}"
    );
    // NULLs form one group, and one distinct value, and order by the id tiebreak
    let groups: Vec<(Option<String>, i64)> = Nl::query()
        .group(Nl::b)
        .select((Nl::b, loco_orm::expr::count()))
        .all()
        .on(db)
        .await?;
    assert_eq!(groups, [(None, 5)], "{d}");
    let distinct: Vec<Option<String>> = Nl::query().distinct().select(Nl::b).all().on(db).await?;
    assert_eq!(distinct, [None], "{d}");
    let ordered = Nl::query()
        .order((Nl::a.asc(), Nl::id.asc()))
        .all()
        .on(db)
        .await?;
    let ids: Vec<_> = ordered.iter().map(|r| r.id).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted, "{d}");
    // a comparison with NULL is never true
    assert_eq!(Nl::filter(Nl::a.eq(1)).count().on(db).await?, 0, "{d}");
    assert_eq!(Nl::filter(Nl::a.ne(1)).count().on(db).await?, 0, "{d}");
    assert_eq!(Nl::filter(!Nl::a.eq(1)).count().on(db).await?, 0, "{d}");
    Ok(())
}

#[tokio::test]
async fn s_null_all() {
    cell!("na", &[SQ_NL], &[PG_NL], null_all);
}

#[allow(
    clippy::cast_precision_loss,
    reason = "the test values are small and in range"
)]
async fn null_heavy(d: &str, db: &Db) -> Result<()> {
    for i in 0..100_i64 {
        Nl::new()
            .set(Nl::g, if i < 50 { "lo" } else { "hi" })
            .set(Nl::a, (i % 10 < 3).then_some(i))
            .set(Nl::b, (i % 10 > 6).then(|| format!("b{i}")))
            .set(Nl::c, (i % 10 == 5).then_some(i as f64 / 2.0))
            .set(Nl::p, (i % 2 == 0).then_some(i))
            .create()
            .on(db)
            .await?;
    }
    Nl::new()
        .set(Nl::g, "none")
        .set(Nl::a, None)
        .set(Nl::b, None)
        .set(Nl::c, None)
        .set(Nl::p, None)
        .create()
        .on(db)
        .await?;
    assert_eq!(Nl::count().on(db).await?, 101, "{d}");
    assert_eq!(
        Nl::filter(Nl::a.is_not_null()).count().on(db).await?,
        30,
        "{d}"
    );
    assert_eq!(
        Nl::filter(Nl::b.is_not_null()).count().on(db).await?,
        30,
        "{d}"
    );
    assert_eq!(
        Nl::filter(Nl::c.is_not_null()).count().on(db).await?,
        10,
        "{d}"
    );
    assert_eq!(Nl::filter(Nl::p.is_null()).count().on(db).await?, 51, "{d}");
    assert_eq!(
        Nl::filter(Nl::p.is_not_null()).count().on(db).await?,
        50,
        "{d}"
    );
    // the all-NULL row: found only by IS NULL on every column
    let blank = Nl::filter(Nl::a.is_null() & Nl::b.is_null() & Nl::c.is_null() & Nl::p.is_null())
        .all()
        .on(db)
        .await?;
    assert!(blank.iter().any(|r| r.g == "none"), "{d}");
    // one NULL of a pair: exactly one side is NULL
    let one_side = Nl::filter(
        (Nl::a.is_null() & Nl::b.is_not_null()) | (Nl::a.is_not_null() & Nl::b.is_null()),
    )
    .count()
    .on(db)
    .await?;
    assert_eq!(one_side, 60, "{d}");
    // aggregates skip the NULLs: a is 0,1,2,10,11,12,...,90,91,92
    assert_eq!(Nl::query().minimum(Nl::a).on(db).await?, Some(0), "{d}");
    assert_eq!(Nl::query().maximum(Nl::a).on(db).await?, Some(92), "{d}");
    assert_eq!(
        Nl::query().sum(Nl::a).on(db).await?,
        Some((0..10).map(|k| 30 * k + 3).sum::<i64>()),
        "{d}"
    );
    // a NULL FK-shaped column: half the rows have no parent, and not-equal leaves them out
    assert_eq!(Nl::filter(Nl::p.ne(0)).count().on(db).await?, 49, "{d}");
    assert_eq!(
        Nl::filter(Nl::p.ne(0) | Nl::p.is_null())
            .count()
            .on(db)
            .await?,
        100,
        "{d}"
    );
    // grouping splits NULL from the values, once each
    let groups: Vec<(Option<i64>, i64)> = Nl::query()
        .group(Nl::p)
        .having(loco_orm::expr::count().gt(1))
        .select((Nl::p, loco_orm::expr::count()))
        .all()
        .on(db)
        .await?;
    assert_eq!(groups, [(None, 51)], "{d}");
    Ok(())
}

#[tokio::test]
async fn s_null_heavy() {
    cell!("nh", &[SQ_NL], &[PG_NL], null_heavy);
}

async fn null_in_predicate(d: &str, db: &Db) -> Result<()> {
    for (a, b) in [(Some(1), Some("x")), (Some(2), Some("y")), (None, None)] {
        Nl::new()
            .set(Nl::g, "r")
            .set(Nl::a, a)
            .set(Nl::b, b.map(str::to_string))
            .set(Nl::c, None)
            .set(Nl::p, None)
            .create()
            .on(db)
            .await?;
    }
    let n = |c: Cond<_>| async move { Nl::filter(c).count().on(db).await };
    assert_eq!(n(Nl::a.eq(1)).await?, 1, "{d}");
    // NULL is neither equal nor unequal: all three negations leave the NULL row out
    assert_eq!(n(Nl::a.ne(1)).await?, 1, "{d}");
    assert_eq!(n(!Nl::a.eq(1)).await?, 1, "{d}");
    assert_eq!(n(Nl::a.not_in_list([1])).await?, 1, "{d}");
    assert_eq!(n(Nl::a.in_list([1, 2])).await?, 2, "{d}");
    assert_eq!(n(!Nl::a.in_list([1, 2])).await?, 0, "{d}");
    assert_eq!(n(Nl::a.not_in_list([1, 2])).await?, 0, "{d}");
    // OR / AND with UNKNOWN
    assert_eq!(n(Nl::a.eq(1) | Nl::a.eq(2)).await?, 2, "{d}");
    assert_eq!(n(!(Nl::a.eq(1) | Nl::a.eq(2))).await?, 0, "{d}");
    assert_eq!(n(Nl::a.eq(1) | Nl::a.is_null()).await?, 2, "{d}");
    assert_eq!(n(Nl::a.ne(1) & Nl::a.ne(2)).await?, 0, "{d}");
    assert_eq!(n(!Nl::a.eq(1) | Nl::a.is_null()).await?, 2, "{d}");
    // the NULL-safe comparisons treat NULL as a value
    assert_eq!(n(Nl::a.is_distinct_from(Some(1))).await?, 2, "{d}");
    assert_eq!(n(Nl::a.is_distinct_from(None::<i64>)).await?, 2, "{d}");
    assert_eq!(n(Nl::a.is_not_distinct_from(None::<i64>)).await?, 1, "{d}");
    assert_eq!(n(Nl::b.is_not_distinct_from(None::<&str>)).await?, 1, "{d}");
    assert_eq!(n(Nl::b.is_distinct_from("x")).await?, 2, "{d}");
    // string predicates on NULL are unknown too
    assert_eq!(n(Nl::b.like("%")).await?, 2, "{d}");
    assert_eq!(n(Nl::b.not_like("x")).await?, 1, "{d}");
    Ok(())
}

#[tokio::test]
async fn s_null_in_predicate() {
    cell!("np", &[SQ_NL], &[PG_NL], null_in_predicate);
}

async fn in_cells(d: &str, db: &Db) -> Result<()> {
    let mut ids = Vec::new();
    for a in [Some(1), Some(2), Some(3), None] {
        ids.push(
            Nl::new()
                .set(Nl::g, "r")
                .set(Nl::a, a)
                .set(Nl::b, None)
                .set(Nl::c, None)
                .set(Nl::p, None)
                .create()
                .on(db)
                .await?
                .id,
        );
    }
    // in.empty: matches nothing; its negation matches everything, NULL rows included
    assert_eq!(
        Nl::filter(Nl::a.in_list(Vec::<i64>::new()))
            .count()
            .on(db)
            .await?,
        0,
        "{d}"
    );
    assert_eq!(
        Nl::filter(Nl::a.not_in_list(Vec::<i64>::new()))
            .count()
            .on(db)
            .await?,
        4,
        "{d}"
    );
    assert_eq!(
        Nl::filter(!Nl::a.in_list(Vec::<i64>::new()))
            .count()
            .on(db)
            .await?,
        4,
        "{d}"
    );
    assert!(
        Nl::find_many(Vec::<Id<Nl>>::new()).on(db).await?.is_empty(),
        "{d}"
    );
    assert!(
        Nl::query()
            .in_order_of(Nl::a, Vec::<i64>::new())
            .all()
            .on(db)
            .await?
            .is_empty(),
        "{d}"
    );
    assert_eq!(
        Nl::filter(Nl::a.in_list(Vec::<i64>::new()) | Nl::a.eq(1))
            .count()
            .on(db)
            .await?,
        1,
        "{d}"
    );
    // in.single
    assert_eq!(
        Nl::filter(Nl::a.in_list([2])).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Nl::filter(Nl::a.not_in_list([2])).count().on(db).await?,
        2,
        "{d}"
    );
    let many = vec![2_i64; 1000];
    assert_eq!(
        Nl::filter(Nl::a.in_list(many)).count().on(db).await?,
        1,
        "{d}"
    );
    let found = Nl::find_many([ids[0]]).on(db).await?;
    assert_eq!(found.len(), 1, "{d}");
    // a repeated key gives its row once (Rails dedupes ids); a missing key is NotFound
    let twice = Nl::find_many([ids[1], ids[1]]).on(db).await?;
    assert_eq!(
        twice.iter().map(|r| r.id).collect::<Vec<_>>(),
        [ids[1]],
        "{d}"
    );
    let missing = Nl::find_many([ids[0], Id::<Nl>::new(99_999)]).on(db).await;
    assert!(
        matches!(missing, Err(Error::NotFound { .. })),
        "{d}: {missing:?}"
    );
    // in.null_member: `in_list([Some(1), None])` does not compile (tests/ui/p6_in_list_options);
    // the NULL rows are named through `in_order_of`, the other member kinds through the list
    let with_null = Nl::query()
        .in_order_of(Nl::a, [Some(3), None, Some(1)])
        .all()
        .on(db)
        .await?;
    assert_eq!(
        with_null.iter().map(|r| r.a).collect::<Vec<_>>(),
        [Some(3), None, Some(1)],
        "{d}"
    );
    let only_null = Nl::query()
        .in_order_of(Nl::a, [None::<i64>])
        .all()
        .on(db)
        .await?;
    assert_eq!(only_null.len(), 1, "{d}");
    // `NOT IN` over a nullable column never returns the NULL row
    assert_eq!(
        Nl::filter(Nl::a.not_in_list([1, 2, 3]))
            .count()
            .on(db)
            .await?,
        0,
        "{d}"
    );
    // a NULL-safe membership is the explicit OR
    let member_or_null = Nl::filter(Nl::a.in_list([1, 2]) | Nl::a.is_null())
        .count()
        .on(db)
        .await?;
    assert_eq!(member_or_null, 3, "{d}");
    Ok(())
}

#[tokio::test]
async fn s_in_cells() {
    cell!("in", &[SQ_NL], &[PG_NL], in_cells);
}

// ---------------------------------------------------------------------------------------------
// sort.nulls, sort.ties, dup.values
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kv_sn")]
pub struct Sn {
    pub id: Id<Sn>,
    #[column(name = "key")]
    pub k: Option<i64>,
}

async fn sort_nulls(d: &str, db: &Db) -> Result<()> {
    for i in 1..=20_i64 {
        let key = (i % 10 != 0 && i % 10 != 3 && i % 10 != 6).then_some(i % 5);
        Sn::new().set(Sn::k, key).create().on(db).await?;
    }
    let nulls = Sn::filter(Sn::k.is_null()).count().on(db).await?;
    assert_eq!(nulls, 6, "{d}");
    let keys = |rows: Vec<Sn>| rows.into_iter().map(|r| r.k).collect::<Vec<_>>();
    // default placement: SQLite sorts NULL smallest, PostgreSQL largest
    let asc = keys(
        Sn::query()
            .order((Sn::k.asc(), Sn::id.asc()))
            .all()
            .on(db)
            .await?,
    );
    let desc = keys(
        Sn::query()
            .order((Sn::k.desc(), Sn::id.desc()))
            .all()
            .on(db)
            .await?,
    );
    if d == "sqlite" {
        assert!(
            asc[..6].iter().all(Option::is_none) && asc[6..].iter().all(Option::is_some),
            "{d}"
        );
        assert!(desc[14..].iter().all(Option::is_none), "{d}");
    } else {
        assert!(
            asc[14..].iter().all(Option::is_none) && asc[..14].iter().all(Option::is_some),
            "{d}"
        );
        assert!(desc[..6].iter().all(Option::is_none), "{d}");
    }
    // explicit placement is the same on both
    let first = keys(
        Sn::query()
            .order((Sn::k.asc().nulls_first(), Sn::id.asc()))
            .all()
            .on(db)
            .await?,
    );
    let last = keys(
        Sn::query()
            .order((Sn::k.asc().nulls_last(), Sn::id.asc()))
            .all()
            .on(db)
            .await?,
    );
    assert!(
        first[..6].iter().all(Option::is_none) && first[6..].iter().all(Option::is_some),
        "{d}"
    );
    assert!(
        last[14..].iter().all(Option::is_none) && last[..14].iter().all(Option::is_some),
        "{d}"
    );
    let desc_last = keys(
        Sn::query()
            .order((Sn::k.desc().nulls_last(), Sn::id.asc()))
            .all()
            .on(db)
            .await?,
    );
    assert!(desc_last[14..].iter().all(Option::is_none), "{d}");
    assert_eq!(desc_last[0], Some(4), "{d}");
    // first / last on a nullable order column
    let top = Sn::query()
        .order((Sn::k.asc().nulls_last(), Sn::id.asc()))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(top.k, Some(0), "{d}");
    let bottom = Sn::query()
        .order((Sn::k.asc().nulls_last(), Sn::id.asc()))
        .last()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(bottom.k, None, "{d}");
    // keyset paging walks across the NULL keys without losing or repeating a row
    let by = Keyset::by((Sn::k.asc(), Sn::id.asc()));
    let mut walked = Vec::new();
    let mut cursor = None;
    loop {
        let page = Sn::query()
            .keyset(&by)
            .after(cursor)
            .limit(3)
            .page(|r| (r.k, r.id))
            .on(db)
            .await?;
        walked.extend(page.items.into_iter().map(|r| r.id));
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(walked.len(), 20, "{d}");
    let mut dedup = walked.clone();
    dedup.sort();
    dedup.dedup();
    assert_eq!(dedup.len(), 20, "{d}: a row was repeated");
    Ok(())
}

#[tokio::test]
async fn s_sort_nulls() {
    cell!(
        "sn",
        &["CREATE TABLE kv_sn (id INTEGER PRIMARY KEY AUTOINCREMENT, key INTEGER)"],
        &["CREATE TABLE kv_sn (id bigserial PRIMARY KEY, key bigint)"],
        sort_nulls
    );
}

#[model(table_name = "kv_st")]
pub struct St {
    pub id: Id<St>,
    #[column(name = "key")]
    pub k: i64,
}

async fn sort_ties(d: &str, db: &Db) -> Result<()> {
    for i in 0..1000_i64 {
        St::new().set(St::k, i % 10).create().on(db).await?;
    }
    for _ in 0..100 {
        St::new().set(St::k, 99).create().on(db).await?;
    }
    let ids = |rows: Vec<St>| rows.into_iter().map(|r| r.id).collect::<Vec<_>>();
    let whole = ids(St::query()
        .order((St::k.asc(), St::id.asc()))
        .all()
        .on(db)
        .await?);
    assert_eq!(whole.len(), 1100, "{d}");
    // paginate: page boundaries fall inside a run of ties, every row appears once
    let mut paged = Vec::new();
    for page in 1..=18 {
        let p = St::query()
            .order((St::k.asc(), St::id.asc()))
            .paginate(page, 64)
            .on(db)
            .await?;
        paged.extend(p.items.into_iter().map(|r| r.id));
    }
    assert_eq!(paged, whole, "{d}: paginate over ties");
    // limit / offset with the tiebreak is the same window
    let window = ids(St::query()
        .order((St::k.asc(), St::id.asc()))
        .limit(7)
        .offset(98)
        .all()
        .on(db)
        .await?);
    assert_eq!(window, whole[98..105], "{d}");
    // keyset over (key, id)
    let by = Keyset::by((St::k.asc(), St::id.asc()));
    let mut walked = Vec::new();
    let mut cursor = None;
    loop {
        let page = St::query()
            .keyset(&by)
            .after(cursor)
            .limit(33)
            .page(|r| (r.k, r.id))
            .on(db)
            .await?;
        walked.extend(page.items.into_iter().map(|r| r.id));
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(walked, whole, "{d}: keyset over ties");
    // find_in_batches walks by primary key: a partition, no gaps and no repeats
    let mut seen = Vec::new();
    let batches = St::query()
        .batch_size(128)
        .find_in_batches(|b: Vec<St>| {
            seen.extend(b.into_iter().map(|r| r.id));
            async { Ok(()) }
        })
        .on(db)
        .await?;
    assert_eq!(batches, 9, "{d}");
    seen.sort();
    let mut all = whole.clone();
    all.sort();
    assert_eq!(seen, all, "{d}");
    // every row sharing one key: the only order is the tiebreak, and pages still partition
    let mut same = Vec::new();
    for page in 1..=15 {
        let p = St::filter(St::k.eq(99))
            .order((St::k.asc(), St::id.asc()))
            .paginate(page, 7)
            .on(db)
            .await?;
        same.extend(p.items.into_iter().map(|r| r.id));
    }
    assert_eq!(same.len(), 100, "{d}");
    assert!(same.windows(2).all(|w| w[0] < w[1]), "{d}");
    Ok(())
}

#[tokio::test]
async fn s_sort_ties() {
    cell!(
        "st",
        &["CREATE TABLE kv_st (id INTEGER PRIMARY KEY AUTOINCREMENT, key INTEGER NOT NULL)"],
        &["CREATE TABLE kv_st (id bigserial PRIMARY KEY, key bigint NOT NULL)"],
        sort_ties
    );
}

#[model(table_name = "kv_dp")]
#[has_many(kids: Dk, foreign_key = dp_id)]
pub struct Dp {
    pub id: Id<Dp>,
    pub name: String,
}

#[model(table_name = "kv_dk")]
#[belongs_to(dp: Dp)]
pub struct Dk {
    pub id: Id<Dk>,
    pub dp_id: Id<Dp>,
    pub label: String,
}

async fn dup_values(d: &str, db: &Db) -> Result<()> {
    let p1 = Dp::new().set(Dp::name, "same").create().on(db).await?;
    let p2 = Dp::new().set(Dp::name, "same").create().on(db).await?;
    for label in ["x", "x", "x", "x ", "X", "x"] {
        Dk::new()
            .set(Dk::dp_id, p1.id)
            .set(Dk::label, label)
            .create()
            .on(db)
            .await?;
    }
    Dk::new()
        .set(Dk::dp_id, p2.id)
        .set(Dk::label, "x")
        .create()
        .on(db)
        .await?;
    // identical non-key values are distinct rows with distinct keys
    let rows = Dk::filter(Dk::label.eq("x")).all().on(db).await?;
    assert_eq!(rows.len(), 5, "{d}");
    let mut ids: Vec<_> = rows.iter().map(|r| r.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 5, "{d}");
    // rows differing only by trailing space or case are different values
    assert_eq!(
        Dk::filter(Dk::label.eq("x ")).count().on(db).await?,
        1,
        "{d}"
    );
    assert_eq!(
        Dk::filter(Dk::label.eq("X")).count().on(db).await?,
        1,
        "{d}"
    );
    let distinct: Vec<String> = Dk::query()
        .distinct()
        .order(Dk::label.asc())
        .select(Dk::label)
        .all()
        .on(db)
        .await?;
    assert_eq!(distinct.len(), 3, "{d}: {distinct:?}");
    let groups: Vec<(String, i64)> = Dk::query()
        .group(Dk::label)
        .order(Dk::label.asc())
        .select((Dk::label, loco_orm::expr::count()))
        .all()
        .on(db)
        .await?;
    assert_eq!(groups.iter().map(|g| g.1).sum::<i64>(), 7, "{d}");
    assert_eq!(groups.iter().find(|g| g.0 == "x").unwrap().1, 5, "{d}");
    // a join multiplies the parent by its children; distinct collapses it
    let joined: Vec<String> = Dp::query()
        .joins(Dp::kids)
        .select(Dp::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(joined.len(), 7, "{d}");
    let collapsed: Vec<String> = Dp::query()
        .joins(Dp::kids)
        .distinct()
        .select(Dp::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(collapsed, ["same"], "{d}");
    // two parents with one name: grouped by name they are one group of two
    let by_name: Vec<(String, i64)> = Dp::query()
        .group(Dp::name)
        .select((Dp::name, loco_orm::expr::count()))
        .all()
        .on(db)
        .await?;
    assert_eq!(by_name, [("same".to_string(), 2)], "{d}");
    // a bulk delete of duplicates removes every copy and only those
    let gone = Dk::filter(Dk::label.eq("x")).delete_all().on(db).await?;
    assert_eq!(gone, 5, "{d}");
    assert_eq!(Dk::count().on(db).await?, 2, "{d}");
    Ok(())
}

#[tokio::test]
async fn s_dup_values() {
    cell!(
        "dv",
        &[
            "CREATE TABLE kv_dp (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE kv_dk (id INTEGER PRIMARY KEY AUTOINCREMENT, dp_id INTEGER NOT NULL, label TEXT NOT NULL)",
        ],
        &[
            "CREATE TABLE kv_dp (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE kv_dk (id bigserial PRIMARY KEY, dp_id bigint NOT NULL, label text NOT NULL)",
        ],
        dup_values
    );
}

// ---------------------------------------------------------------------------------------------
// array.edge (PostgreSQL only)
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kv_ar")]
pub struct Ar {
    pub id: Id<Ar>,
    pub tags: Vec<String>,
    pub opt: Option<Vec<String>>,
    pub els: Vec<Option<String>>,
}

async fn array_edge(d: &str, db: &Db) -> Result<()> {
    let weird: Vec<String> = [
        "a,b",
        "\"q\"",
        "\\",
        "{x}",
        "NULL",
        "",
        " ",
        "it's",
        "\u{1f600}",
        "a\nb",
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    let empty = Ar::new()
        .set(Ar::tags, Vec::<String>::new())
        .set(Ar::opt, Some(Vec::<String>::new()))
        .set(Ar::els, Vec::<Option<String>>::new())
        .create()
        .on(db)
        .await?;
    let null = Ar::new()
        .set(Ar::tags, Vec::<String>::new())
        .set(Ar::opt, None)
        .set(Ar::els, Vec::<Option<String>>::new())
        .create()
        .on(db)
        .await?;
    let w = Ar::new()
        .set(Ar::tags, weird.clone())
        .set(Ar::opt, Some(weird.clone()))
        .set(Ar::els, Vec::<Option<String>>::new())
        .create()
        .on(db)
        .await?;
    let nulls = Ar::new()
        .set(Ar::tags, vec!["x".to_string()])
        .set(Ar::opt, None)
        .set(
            Ar::els,
            vec![
                Some("a".into()),
                None,
                Some("NULL".into()),
                Some(String::new()),
            ],
        )
        .create()
        .on(db)
        .await?;
    // empty is not NULL, and a NULL array is not empty
    assert_eq!(Ar::find(empty.id).on(db).await?.opt, Some(vec![]), "{d}");
    assert_eq!(Ar::find(null.id).on(db).await?.opt, None, "{d}");
    assert_eq!(
        Ar::filter(Ar::opt.is_null()).count().on(db).await?,
        2,
        "{d}"
    );
    // text that looks like array syntax round-trips and is found by element
    let back = Ar::find(w.id).on(db).await?;
    assert_eq!(back.tags, weird, "{d}");
    assert_eq!(back.opt, Some(weird.clone()), "{d}");
    for el in &weird {
        let hit = Ar::filter(Ar::tags.any(el.clone())).all().on(db).await?;
        assert_eq!(hit.len(), 1, "{d}: any({el:?})");
        assert_eq!(hit[0].id, w.id, "{d}");
    }
    // a NULL element is not the string NULL, and keeps its position
    let back = Ar::find(nulls.id).on(db).await?;
    assert_eq!(
        back.els,
        [
            Some("a".to_string()),
            None,
            Some("NULL".to_string()),
            Some(String::new())
        ],
        "{d}"
    );
    // contains / overlaps with the empty list: every array holds nothing; nothing overlaps
    assert_eq!(
        Ar::filter(Ar::tags.contains(Vec::<String>::new()))
            .count()
            .on(db)
            .await?,
        4,
        "{d}"
    );
    assert_eq!(
        Ar::filter(Ar::tags.overlaps(Vec::<String>::new()))
            .count()
            .on(db)
            .await?,
        0,
        "{d}"
    );
    assert_eq!(
        Ar::filter(Ar::opt.contains(Vec::<String>::new()))
            .count()
            .on(db)
            .await?,
        2,
        "{d}"
    );
    assert_eq!(
        Ar::filter(Ar::tags.contains(vec!["a,b".to_string(), String::new()]))
            .count()
            .on(db)
            .await?,
        1,
        "{d}"
    );
    assert_eq!(
        Ar::filter(Ar::tags.overlaps(vec!["x".to_string(), "zz".to_string()]))
            .count()
            .on(db)
            .await?,
        1,
        "{d}"
    );
    // 10,000 elements
    let big: Vec<String> = (0..10_000).map(|i| format!("e{i}")).collect();
    let made = Ar::new()
        .set(Ar::tags, big.clone())
        .set(Ar::opt, None)
        .set(Ar::els, Vec::<Option<String>>::new())
        .create()
        .on(db)
        .await?;
    assert!(Ar::find(made.id).on(db).await?.tags == big, "{d}");
    assert_eq!(
        Ar::filter(Ar::tags.any("e9999")).count().on(db).await?,
        1,
        "{d}"
    );
    Ok(())
}

#[tokio::test]
async fn s_array_edge() {
    cell!(
        "ar",
        &[],
        &[
            "CREATE TABLE kv_ar (id bigserial PRIMARY KEY, tags text[] NOT NULL, opt text[], \
           els text[] NOT NULL)"
        ],
        array_edge
    );
}

// ---------------------------------------------------------------------------------------------
// col.db_default
// ---------------------------------------------------------------------------------------------

#[model(table_name = "kv_dd")]
pub struct Dd {
    pub id: Id<Dd>,
    pub name: String,
    #[column(default)]
    pub score: i32,
    #[column(default)]
    pub made: Timestamp,
    #[column(default)]
    pub note: Option<String>,
    #[column(generated)]
    pub shout: Option<String>,
    #[column(default)]
    pub trig: String,
}

async fn db_default(d: &str, db: &Db) -> Result<()> {
    let before = chrono::Utc::now() - chrono::Duration::seconds(5);
    let row = Dd::new().set(Dd::name, "abc").create().on(db).await?;
    // the stored row, defaults included, comes back from the insert
    assert_eq!(row.score, 7, "{d}");
    assert!(
        row.made > before && row.made < chrono::Utc::now() + chrono::Duration::seconds(5),
        "{d}: {}",
        row.made
    );
    assert_eq!(row.note.as_deref(), Some("dflt"), "{d}");
    // Rails' SQLite adapter does not read a generated column back after an insert.
    let shout = if d == "sqlite" { None } else { Some("ABC") };
    assert_eq!(row.shout.as_deref(), shout, "{d}");
    let back = Dd::find(row.id).on(db).await?;
    assert_eq!(
        (back.score, back.note.clone()),
        (7, Some("dflt".into())),
        "{d}"
    );
    assert_eq!(back.trig, "inserted", "{d}: the insert trigger");
    if d == "postgres" {
        assert_eq!(
            row.trig, "inserted",
            "{d}: BEFORE trigger is in the returned row"
        );
    }
    // an explicit value beats the default; an explicit NULL beats it too
    let set = Dd::new()
        .set(Dd::name, "n")
        .set(Dd::score, 99)
        .set(Dd::note, Some("mine".into()))
        .create()
        .on(db)
        .await?;
    assert_eq!((set.score, set.note.as_deref()), (99, Some("mine")), "{d}");
    let null = Dd::new()
        .set(Dd::name, "n2")
        .set(Dd::note, None)
        .create()
        .on(db)
        .await?;
    assert_eq!(
        null.note, None,
        "{d}: an explicit NULL must not become the default"
    );
    assert_eq!(Dd::find(null.id).on(db).await?.note, None, "{d}");
    // the default is searchable
    assert_eq!(Dd::filter(Dd::score.eq(7)).count().on(db).await?, 2, "{d}");
    // a generated column follows its source and is never written
    let rid = row.id;
    let up = row.change().set(Dd::name, "xyz").update().on(db).await?;
    assert_eq!(up.name, "xyz", "{d}");
    let again = Dd::find(rid).on(db).await?;
    assert_eq!(again.shout.as_deref(), Some("XYZ"), "{d}");
    assert_eq!(again.trig, "updated", "{d}: the update trigger");
    assert_eq!(
        Dd::filter(Dd::shout.eq("XYZ")).count().on(db).await?,
        1,
        "{d}"
    );
    Ok(())
}

#[tokio::test]
async fn s_col_db_default() {
    cell!(
        "dd",
        &[
            "CREATE TABLE kv_dd (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
             score INTEGER NOT NULL DEFAULT 7, \
             made TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), \
             note TEXT DEFAULT 'dflt', shout TEXT GENERATED ALWAYS AS (upper(name)) STORED, \
             trig TEXT NOT NULL DEFAULT '')",
            "CREATE TRIGGER kv_dd_ins AFTER INSERT ON kv_dd BEGIN \
             UPDATE kv_dd SET trig = 'inserted' WHERE id = NEW.id; END",
            "CREATE TRIGGER kv_dd_upd AFTER UPDATE OF name ON kv_dd BEGIN \
             UPDATE kv_dd SET trig = 'updated' WHERE id = NEW.id; END",
        ],
        &[
            "CREATE TABLE kv_dd (id bigserial PRIMARY KEY, name text NOT NULL, \
             score integer NOT NULL DEFAULT 7, made timestamptz NOT NULL DEFAULT now(), \
             note text DEFAULT 'dflt', shout text GENERATED ALWAYS AS (upper(name)) STORED, \
             trig text NOT NULL DEFAULT '')",
            "CREATE FUNCTION kv_dd_fn() RETURNS trigger AS 'BEGIN \
             IF TG_OP = ''INSERT'' THEN NEW.trig := ''inserted''; ELSE NEW.trig := ''updated''; END IF; \
             RETURN NEW; END' LANGUAGE plpgsql",
            "CREATE TRIGGER kv_dd_trg BEFORE INSERT OR UPDATE ON kv_dd FOR EACH ROW \
             EXECUTE FUNCTION kv_dd_fn()",
        ],
        db_default
    );
}

#[allow(dead_code)]
const fn _keep(_: Date, _: Time, _: Uuid) {
    let _ = when(0, 0);
}
