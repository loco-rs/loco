//! Workload steps (data shapes). Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::{avg_decimal, coalesce, count, length, lower, sum};
use loco_orm::prelude::*;
use loco_orm::LikePattern;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::schema::{Moment, Num, Word};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("H01", |db| Box::pin(h01(db))),
    ("H02", |db| Box::pin(h02(db))),
    ("H03", |db| Box::pin(h03(db))),
    ("H04", |db| Box::pin(h04(db))),
    ("H05", |db| Box::pin(h05(db))),
    ("H06", |db| Box::pin(h06(db))),
    ("H07", |db| Box::pin(h07(db))),
    ("H08", |db| Box::pin(h08(db))),
    ("H09", |db| Box::pin(h09(db))),
    ("H10", |db| Box::pin(h10(db))),
    ("H11", |db| Box::pin(h11(db))),
    ("H12", |db| Box::pin(h12(db))),
    ("H13", |db| Box::pin(h13(db))),
    ("H14", |db| Box::pin(h14(db))),
];

fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

fn ts(s: &str) -> Timestamp {
    chrono::DateTime::parse_from_rfc3339(s)
        .unwrap()
        .with_timezone(&chrono::Utc)
}

fn fmt_ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn day(s: &str) -> Date {
    Date::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn bits(f: f64) -> String {
    format!("{:016x}", f.to_bits())
}

async fn word(db: &Db, name: &str, alt: Option<&str>, body: Option<&str>) -> Id<Word> {
    Word::new()
        .set(Word::name, name)
        .set(Word::alt, alt.map(str::to_string))
        .set(Word::body, body.map(str::to_string))
        .create(db)
        .await
        .unwrap()
        .id
}

fn err(e: Error) -> String {
    e.label().to_string()
}

/// H01 unicode round trip: emoji, ZWJ sequence, combining vs precomposed, RTL, CJK, fullwidth.
async fn h01(db: &Db) -> Value {
    let names = [
        "😀",
        "👨\u{200d}👩\u{200d}👧",
        "e\u{301}",
        "é",
        "שלום",
        "日本語",
        "Ａ",
        "a\u{200b}b",
        "🇸🇪",
        "\u{1F3FD}",
    ];
    let mut ids = vec![];
    for n in names {
        ids.push(word(db, n, None, None).await);
    }
    let rows = Word::filter(Word::id.in_list(ids.clone()))
        .order(Word::id)
        .all(db)
        .await
        .unwrap();
    let back: Vec<_> = rows
        .iter()
        .map(|w| json!([w.name, w.name.chars().count(), w.name.len()]))
        .collect();
    let pre = Word::filter(Word::name.eq("é")).count(db).await.unwrap();
    let dec_ = Word::filter(Word::name.eq("e\u{301}"))
        .count(db)
        .await
        .unwrap();
    json!({"rows": back, "precomposed": pre, "decomposed": dec_})
}

/// H02 case folding: lower/upper/ilike on ASCII and non-ASCII.
async fn h02(db: &Db) -> Value {
    let names = [
        "Apple",
        "apple",
        "APPLE",
        "Äpfel",
        "äpfel",
        "ÄPFEL",
        "İstanbul",
        "straße",
        "STRASSE",
    ];
    let mut ids = vec![];
    for n in names {
        ids.push(word(db, n, None, None).await);
    }
    let base = || Word::filter(Word::id.in_list(ids.clone()));
    let il = |pat: &'static str| {
        let q = base().filter(Word::name.ilike(pat));
        async move { q.order(Word::id).all(db).await.unwrap() }
    };
    let apple: Vec<_> = il("apple").await.iter().map(|w| w.name.clone()).collect();
    let apfel: Vec<_> = il("äpfel").await.iter().map(|w| w.name.clone()).collect();
    let low: Vec<String> = base()
        .order(Word::id)
        .select(lower(Word::name))
        .all(db)
        .await
        .unwrap();
    json!({"ilike_apple": apple, "ilike_apfel": apfel, "lower": low})
}

/// H03 ordering of mixed-case, accented, digit and punctuation names (collation-sensitive).
async fn h03(db: &Db) -> Value {
    let names = [
        "apple", "Apple", "APPLE", "banana", "Banana", "Äpfel", "apfel", "zebra", "Zebra",
        "éclair", "Eclair", "_x", "10", "9", "a b", "ab", "a-b", "",
    ];
    let mut ids = vec![];
    for n in names {
        ids.push(word(db, n, None, None).await);
    }
    let base = || Word::filter(Word::id.in_list(ids.clone()));
    let asc: Vec<String> = base()
        .order(Word::name)
        .order(Word::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|w| w.name)
        .collect();
    let desc: Vec<String> = base()
        .order(Word::name.desc())
        .order(Word::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|w| w.name)
        .collect();
    let ci: Vec<String> = base()
        .order(lower(Word::name))
        .order(Word::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|w| w.name)
        .collect();
    let min = base().minimum(Word::name, db).await.unwrap();
    let max = base().maximum(Word::name, db).await.unwrap();
    json!({"asc": asc, "desc": desc, "ci": ci, "min": min, "max": max})
}

/// H04 NULL versus empty versus blank.
async fn h04(db: &Db) -> Value {
    let rows: [(&str, Option<&str>); 6] = [
        ("n1", None),
        ("n2", None),
        ("e1", Some("")),
        ("e2", Some("")),
        ("b1", Some(" ")),
        ("x1", Some("x")),
    ];
    let mut ids = vec![];
    for (n, a) in rows {
        ids.push(word(db, n, a, None).await);
    }
    let base = || Word::filter(Word::id.in_list(ids.clone()));
    let nulls = base().filter(Word::alt.is_null()).count(db).await.unwrap();
    let empty = base().filter(Word::alt.eq("")).count(db).await.unwrap();
    let not_empty = base().filter(Word::alt.ne("")).count(db).await.unwrap();
    let not_null = base()
        .filter(Word::alt.is_not_null())
        .count(db)
        .await
        .unwrap();
    let groups: Vec<(Option<String>, i64)> = base()
        .group(Word::alt)
        .select((Word::alt, count()))
        .order(Word::alt.asc().nulls_first())
        .all(db)
        .await
        .unwrap();
    let filled: Vec<String> = base()
        .order(Word::id)
        .select(coalesce(Word::alt, "∅"))
        .all(db)
        .await
        .unwrap();
    json!({"nulls": nulls, "empty": empty, "not_empty": not_empty, "not_null": not_null,
           "groups": groups, "filled": filled})
}

/// H05 very long text, and a name past its varchar limit.
async fn h05(db: &Db) -> Value {
    let long = "ab😀".repeat(300_000);
    let id = word(db, "long", None, Some(&long)).await;
    let w = Word::find(id, db).await.unwrap();
    let body = w.body.unwrap();
    let sql_len: Vec<Option<i64>> = Word::filter(Word::id.eq(id))
        .select(length(Word::body))
        .all(db)
        .await
        .unwrap();
    let head: String = body.chars().take(6).collect();
    let tail: String = body
        .chars()
        .rev()
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let too_long = Word::new()
        .set(Word::name, "x".repeat(256))
        .create(db)
        .await
        .map(|_| "created".to_string())
        .unwrap_or_else(err);
    let exact = Word::new()
        .set(Word::name, "y".repeat(255))
        .create(db)
        .await
        .map(|w| w.name.len())
        .map_err(err);
    json!({"chars": body.chars().count(), "bytes": body.len(), "sql_len": sql_len,
           "head": head, "tail": tail, "too_long": too_long, "exact": exact.ok()})
}

macro_rules! num {
    ($tag:expr) => {
        Num::new().set(Num::tag, $tag).set(Num::tiny, 0)
    };
}

/// H06 integer extremes and overflow.
async fn h06(db: &Db) -> Value {
    let bigs = [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX];
    let mut ids = vec![];
    for b in bigs {
        ids.push(num!("big").set(Num::big, b).create(db).await.unwrap().id);
    }
    let a = Num::new()
        .set(Num::tag, "mid")
        .set(Num::mid, i32::MIN)
        .set(Num::tiny, i16::MIN)
        .create(db)
        .await
        .unwrap()
        .id;
    let b = Num::new()
        .set(Num::tag, "mid")
        .set(Num::mid, i32::MAX)
        .set(Num::tiny, i16::MAX)
        .create(db)
        .await
        .unwrap()
        .id;
    ids.push(a);
    ids.push(b);
    let base = || Num::filter(Num::id.in_list(ids.clone()));
    let bigs_back: Vec<Option<i64>> = base()
        .filter(Num::tag.eq("big"))
        .order(Num::big.desc())
        .select(Num::big)
        .all(db)
        .await
        .unwrap();
    let around = base()
        .filter(Num::big.between(i64::MAX - 1, i64::MAX))
        .count(db)
        .await
        .unwrap();
    let pair = base()
        .filter(Num::big.in_list(vec![i64::MIN, i64::MAX]))
        .sum(Num::big, db)
        .await
        .unwrap();
    let over = Num::filter(Num::id.eq(ids[6]))
        .change()
        .set(Num::big, Num::big + 1)
        .update_all(db)
        .await
        .map_err(err);
    let under = Num::filter(Num::id.eq(ids[0]))
        .change()
        .set(Num::big, Num::big - 1)
        .update_all(db)
        .await
        .map_err(err);
    let tiny_over = Num::filter(Num::id.eq(b))
        .change()
        .set(Num::tiny, Num::tiny + 1)
        .update_all(db)
        .await
        .map_err(err);
    let mid_over = Num::filter(Num::id.eq(b))
        .change()
        .set(Num::mid, Num::mid + 1)
        .update_all(db)
        .await
        .map_err(err);
    // SQLite keeps `tiny + 1` = 32768 in a smallint column (Rails reads it back): read the three columns at 64 bits, as a
    // typed `i16` cannot hold what the database held.
    let id_list = ids
        .iter()
        .map(|i| i.into_inner().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let after: Vec<Value> = if db.dialect() == loco_orm::Dialect::Sqlite {
        // `big + 1` past `i64::MAX` is a REAL in SQLite; Rails reads the float as an Integer (9223372036854775808), which no `i64`
        // holds, so a REAL is printed as the integer it is.
        type ShapeRow = (Option<i64>, i64, Option<i64>, String, Option<f64>);
        let rows: Vec<ShapeRow> = raw::query(&format!(
            "SELECT big, tiny, mid, typeof(big), CAST(big AS REAL) FROM nums WHERE id IN ({id_list}) ORDER BY id"
        ))
        .all(db)
        .await
        .unwrap();
        rows.into_iter()
            .map(|(big, tiny, mid, kind, real)| {
                let big = match (kind.as_str(), real) {
                    ("real", Some(f)) => serde_json::from_str::<Value>(&format!("{f:.0}")).unwrap(),
                    _ => json!(big),
                };
                json!([big, tiny, mid])
            })
            .collect()
    } else {
        let rows: Vec<(Option<i64>, i64, Option<i64>)> = raw::query(&format!(
            "SELECT big, tiny, mid FROM nums WHERE id IN ({id_list}) ORDER BY id"
        ))
        .all(db)
        .await
        .unwrap();
        rows.into_iter().map(|(a, b, c)| json!([a, b, c])).collect()
    };
    // The largest `big`: past `i64::MAX` SQLite holds a REAL, which Rails reads as the Integer 9223372036854775808 (no `i64` holds it).
    let big_ids = ids
        .iter()
        .map(|i| i.into_inner().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let (max_big, min_big): (Value, Value) = if db.dialect() != loco_orm::Dialect::Sqlite {
        (
            json!(base()
                .filter(Num::tag.eq("big"))
                .maximum(Num::big, db)
                .await
                .unwrap()),
            json!(base()
                .filter(Num::tag.eq("big"))
                .minimum(Num::big, db)
                .await
                .unwrap()),
        )
    } else {
        let rows: Vec<(Option<i64>, Option<String>, Option<f64>)> = raw::query(&format!(
            "SELECT MAX(big), typeof(MAX(big)), CAST(MAX(big) AS REAL) FROM nums WHERE tag = 'big' AND id IN ({big_ids})"
        ))
        .all(db)
        .await
        .unwrap();
        let (v, kind, real) = &rows[0];
        let max = match (kind.as_deref(), real) {
            (Some("real"), Some(f)) => serde_json::from_str::<Value>(&format!("{f:.0}")).unwrap(),
            _ => json!(v),
        };
        let min = base()
            .filter(Num::tag.eq("big"))
            .minimum(Num::big, db)
            .await
            .unwrap();
        (max, json!(min))
    };
    let ext = (max_big, min_big);
    json!({"bigs": bigs_back, "max": ext.0, "min": ext.1, "around": around,
           "pair_sum": pair.map(|v| v.to_string()),
           "over": over.err(), "under": under.err(),
           "tiny_over": tiny_over.err(), "mid_over": mid_over.err(), "after": after})
}

/// H07 decimals at the precision limit, rounding, exactness of sums.
async fn h07(db: &Db) -> Value {
    let amts = [
        "999999999999.999999",
        "-999999999999.999999",
        "0.000001",
        "0.0000005",
        "0.0000004",
        "-0.0000005",
        "0.1",
        "0.2",
        "0.3",
        "1234567.891234",
        "100",
        "0",
    ];
    let mut ids = vec![];
    for a in amts {
        ids.push(num!("amt").set(Num::amt, d(a)).create(db).await.unwrap().id);
    }
    let wides = [
        "123456789012345678.1234567891",
        "-0.0000000001",
        "0.0000000005",
        "999999999999999999.9999999999",
    ];
    for w in wides {
        ids.push(
            num!("wide")
                .set(Num::wide, d(w))
                .create(db)
                .await
                .unwrap()
                .id,
        );
    }
    let base = || Num::filter(Num::id.in_list(ids.clone()));
    let back: Vec<_> = base()
        .filter(Num::tag.eq("amt"))
        .order(Num::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|n| dec(n.amt.unwrap(), 6))
        .collect();
    let wide_back: Vec<_> = base()
        .filter(Num::tag.eq("wide"))
        .order(Num::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|n| dec(n.wide.unwrap(), 10))
        .collect();
    let small = base()
        .filter(Num::tag.eq("amt"))
        .filter(Num::amt.between(d("0.1"), d("0.3")));
    let in_range = small.clone().count(db).await.unwrap();
    let tenth_sum: Option<Decimal> = base()
        .filter(Num::amt.in_list(vec![d("0.1"), d("0.2")]))
        .select(sum(Num::amt))
        .one(db)
        .await
        .unwrap();
    let eq_third = base()
        .filter(Num::amt.eq(d("0.3")))
        .count(db)
        .await
        .unwrap();
    let avg: Option<Decimal> = base()
        .filter(Num::tag.eq("amt"))
        .filter(Num::amt.between(d("0"), d("1")))
        .select(avg_decimal(Num::amt))
        .one(db)
        .await
        .unwrap();
    let max = base().maximum(Num::amt, db).await.unwrap();
    let min = base().minimum(Num::amt, db).await.unwrap();
    json!({"amt": back, "wide": wide_back, "in_range": in_range,
           "tenth_sum": tenth_sum.map(|v| dec(v, 6)), "eq_third": eq_third,
           "avg": avg.map(|v| dec(v, 6)), "max": max.map(|v| dec(v, 6)), "min": min.map(|v| dec(v, 6))})
}

/// H08 floating point bit patterns.
async fn h08(db: &Db) -> Value {
    let ds = [
        0.1 + 0.2,
        1e308,
        -0.0,
        5e-324,
        1e-7,
        123_456_789.123_456_79,
        0.0,
        -1.5,
        9007199254740993.0,
    ];
    let mut ids = vec![];
    for x in ds {
        ids.push(num!("d").set(Num::d, x).create(db).await.unwrap().id);
    }
    let fs = [0.1_f32, 16777217.0, 3.4e38, 1e-45, -2.5];
    for x in fs {
        ids.push(num!("r").set(Num::r, x).create(db).await.unwrap().id);
    }
    let base = || Num::filter(Num::id.in_list(ids.clone()));
    let dd: Vec<String> = base()
        .filter(Num::tag.eq("d"))
        .order(Num::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|n| bits(n.d.unwrap()))
        .collect();
    let rr: Vec<String> = base()
        .filter(Num::tag.eq("r"))
        .order(Num::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|n| bits(f64::from(n.r.unwrap())))
        .collect();
    let eq = base().filter(Num::d.eq(0.1 + 0.2)).count(db).await.unwrap();
    let eq3 = base().filter(Num::d.eq(0.3)).count(db).await.unwrap();
    let neg_zero = base().filter(Num::d.eq(0.0)).count(db).await.unwrap();
    json!({"d": dd, "r": rr, "eq_sum": eq, "eq_third": eq3, "eq_zero": neg_zero})
}

/// H09 instants across DST, offsets, epoch edges, far past and future, sub-microsecond.
async fn h09(db: &Db) -> Value {
    let stamps = [
        "2026-03-08T01:59:59.999999-05:00",
        "2026-03-08T03:00:00-04:00",
        "2026-11-01T01:30:00-04:00",
        "2026-11-01T01:30:00-05:00",
        "0001-01-01T00:00:00Z",
        "9999-12-31T23:59:59.999999Z",
        "1969-12-31T23:59:59Z",
        "1970-01-01T00:00:00Z",
        "2038-01-19T03:14:08Z",
        "2100-02-28T23:59:59Z",
        "2024-02-29T12:00:00+14:00",
        "1900-01-01T00:00:00-12:00",
        "2026-01-01T00:00:00.123456789Z",
        "2026-01-01T00:00:00.9999996Z",
    ];
    let mut ids = vec![];
    for s in stamps {
        ids.push(
            Moment::new()
                .set(Moment::tag, "at")
                .set(Moment::at, ts(s))
                .create(db)
                .await
                .unwrap()
                .id,
        );
    }
    let base = || Moment::filter(Moment::id.in_list(ids.clone()));
    let back: Vec<String> = base()
        .order(Moment::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|m| fmt_ts(m.at.unwrap()))
        .collect();
    let sorted: Vec<String> = base()
        .order(Moment::at)
        .order(Moment::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|m| fmt_ts(m.at.unwrap()))
        .collect();
    let epoch = base()
        .filter(Moment::at.lt(ts("1970-01-01T00:00:00Z")))
        .count(db)
        .await
        .unwrap();
    let window = base()
        .filter(Moment::at.between(ts("2026-03-08T06:00:00Z"), ts("2026-11-01T06:00:00Z")))
        .count(db)
        .await
        .unwrap();
    let hit = base()
        .filter(Moment::at.eq(ts("2026-01-01T00:00:00.123456Z")))
        .count(db)
        .await
        .unwrap();
    json!({"back": back, "sorted": sorted, "before_epoch": epoch, "dst_window": window, "micro_hit": hit})
}

/// H10 wall-clock datetimes (including a skipped local time), dates at the calendar's ends, times.
async fn h10(db: &Db) -> Value {
    let locals = [
        "2026-03-08 02:30:00",
        "2026-11-01 01:30:00",
        "0001-01-01 00:00:00",
        "9999-12-31 23:59:59",
        "2026-06-15 12:00:00.5",
    ];
    let days = [
        "0001-01-01",
        "9999-12-31",
        "2024-02-29",
        "2100-03-01",
        "1900-02-28",
        "2000-02-29",
    ];
    let tods = ["00:00:00", "23:59:59.999999", "12:30:45", "24:00:00"];
    let mut ids = vec![];
    for l in locals {
        let v = chrono::NaiveDateTime::parse_from_str(l, "%Y-%m-%d %H:%M:%S%.f").unwrap();
        ids.push(
            Moment::new()
                .set(Moment::tag, "local")
                .set(Moment::local, v)
                .create(db)
                .await
                .unwrap()
                .id,
        );
    }
    for dd in days {
        ids.push(
            Moment::new()
                .set(Moment::tag, "day")
                .set(Moment::on_date, day(dd))
                .create(db)
                .await
                .unwrap()
                .id,
        );
    }
    for t in &tods[..3] {
        let v = chrono::NaiveTime::parse_from_str(t, "%H:%M:%S%.f").unwrap();
        ids.push(
            Moment::new()
                .set(Moment::tag, "tod")
                .set(Moment::tod, v)
                .create(db)
                .await
                .unwrap()
                .id,
        );
    }
    let base = || Moment::filter(Moment::id.in_list(ids.clone()));
    let l: Vec<String> = base()
        .filter(Moment::tag.eq("local"))
        .order(Moment::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|m| m.local.unwrap().format("%Y-%m-%d %H:%M:%S%.6f").to_string())
        .collect();
    let dys: Vec<String> = base()
        .filter(Moment::tag.eq("day"))
        .order(Moment::on_date)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|m| m.on_date.unwrap().to_string())
        .collect();
    let t: Vec<String> = base()
        .filter(Moment::tag.eq("tod"))
        .order(Moment::tod)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|m| m.tod.unwrap().format("%H:%M:%S%.6f").to_string())
        .collect();
    let leap = base()
        .filter(Moment::on_date.between(day("2024-02-28"), day("2024-03-01")))
        .count(db)
        .await
        .unwrap();
    let nonleap = base()
        .filter(Moment::on_date.eq(day("2100-03-01")))
        .count(db)
        .await
        .unwrap();
    json!({"local": l, "days": dys, "tods": t, "leap_window": leap, "nonleap": nonleap})
}

/// H11 awkward text: quotes, backslashes, percent, semicolons, CRLF, edge whitespace, LIKE escapes.
async fn h11(db: &Db) -> Value {
    let names = [
        "O'Brien",
        "say \"hi\"",
        "back\\slash",
        "100%",
        "a_b",
        "x; DROP TABLE words; --",
        "line1\r\nline2",
        " lead",
        "trail ",
        "tab\there",
        "%",
        "_",
        "\\",
        "ab",
    ];
    let mut ids = vec![];
    for n in names {
        ids.push(word(db, n, None, None).await);
    }
    let base = || Word::filter(Word::id.in_list(ids.clone()));
    let back: Vec<String> = base()
        .order(Word::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|w| w.name)
        .collect();
    let exact = |s: &'static str| {
        let q = base().filter(Word::name.eq(s));
        async move { q.count(db).await.unwrap() }
    };
    let pct = base()
        .filter(Word::name.contains("%"))
        .count(db)
        .await
        .unwrap();
    let under = base()
        .filter(Word::name.contains("_"))
        .count(db)
        .await
        .unwrap();
    let bs = base()
        .filter(Word::name.starts_with("\\"))
        .count(db)
        .await
        .unwrap();
    let lit = base()
        .filter(Word::name.like(LikePattern::new("a\\_b").escape('\\')))
        .count(db)
        .await
        .unwrap();
    json!({"back": back, "obrien": exact("O'Brien").await, "crlf": exact("line1\r\nline2").await,
           "lead": exact("lead").await, "trail": exact("trail").await,
           "contains_pct": pct, "contains_under": under, "starts_bs": bs, "like_lit": lit})
}

/// H12 NULL in numbers: aggregates, arithmetic, IN lists, empty IN, NOT IN with NULLs.
async fn h12(db: &Db) -> Value {
    let mut ids = vec![];
    for m in [Some(1), None, Some(3), None, Some(-5)] {
        let mut n = num!("nul");
        if let Some(v) = m {
            n = n.set(Num::mid, v);
        }
        ids.push(n.create(db).await.unwrap().id);
    }
    let base = || Num::filter(Num::id.in_list(ids.clone()));
    let total = base().count(db).await.unwrap();
    let non_null: Vec<i64> = base().select(count()).all(db).await.unwrap();
    let sum_: Option<i64> = base().select(sum(Num::mid)).one(db).await.unwrap();
    let max = base().maximum(Num::mid, db).await.unwrap();
    // Raw `SUM(mid)` as the Ruby side plucks it: NULL over only NULLs (Rails `sum` would be 0).
    let only_null: Option<i64> = base()
        .filter(Num::mid.is_null())
        .select(sum(Num::mid))
        .one(db)
        .await
        .unwrap();
    let plus: Vec<Option<i32>> = base()
        .order(Num::id)
        .select(Num::mid + 1)
        .all(db)
        .await
        .unwrap();
    let in_ = base()
        .filter(Num::mid.in_list(vec![1, 3]))
        .count(db)
        .await
        .unwrap();
    let in_empty = base()
        .filter(Num::mid.in_list(Vec::<i32>::new()))
        .count(db)
        .await
        .unwrap();
    let not_in = base()
        .filter(Num::mid.not_in_list(vec![1]))
        .count(db)
        .await
        .unwrap();
    let ordered: Vec<Option<i32>> = base()
        .order(Num::mid.desc().nulls_last())
        .order(Num::id)
        .select(Num::mid)
        .all(db)
        .await
        .unwrap();
    json!({"total": total, "count_star": non_null, "sum": sum_.map(|v| v.to_string()),
           "max": max, "only_null_sum": only_null.map(|v| v.to_string()), "plus": plus,
           "in": in_, "in_empty": in_empty, "not_in": not_in, "ordered": ordered})
}

/// H13 limit and offset at the edges.
async fn h13(db: &Db) -> Value {
    let mut ids = vec![];
    for i in 0..5 {
        ids.push(num!("page").set(Num::mid, i).create(db).await.unwrap().id);
    }
    let base = || Num::filter(Num::id.in_list(ids.clone())).order(Num::mid);
    let pick = |q: Vec<Num>| q.into_iter().map(|n| n.mid).collect::<Vec<_>>();
    let zero = pick(base().limit(0).all(db).await.unwrap());
    let past = pick(base().offset(10).all(db).await.unwrap());
    let tail = pick(base().limit(10).offset(3).all(db).await.unwrap());
    let huge = pick(
        base()
            .limit(i64::MAX as u64)
            .offset(4)
            .all(db)
            .await
            .unwrap(),
    );
    let first = base().first(db).await.unwrap().map(|n| n.mid);
    json!({"zero": zero, "past": past, "tail": tail, "huge": huge, "first": first})
}

/// H14 transitions: Some("") -> None -> Some("x") on one row, and set-to-NULL in bulk.
async fn h14(db: &Db) -> Value {
    let id = word(db, "mover", Some(""), Some("b")).await;
    let w = Word::find(id, db).await.unwrap();
    let step1 = Word::find(id, db).await.unwrap().alt;
    let w = w
        .change()
        .set(Word::alt, None::<String>)
        .update(db)
        .await
        .unwrap();
    let step2 = Word::find(id, db).await.unwrap().alt;
    let w = w
        .change()
        .set(Word::alt, Some("x".to_string()))
        .update(db)
        .await
        .unwrap();
    let step3 = Word::find(id, db).await.unwrap().alt;
    let _ = w;
    let n = Word::filter(Word::id.eq(id))
        .change()
        .set(Word::body, None::<String>)
        .update_all(db)
        .await
        .unwrap();
    let body = Word::find(id, db).await.unwrap().body;
    let totals = (
        Word::query().count(db).await.unwrap(),
        Num::query().count(db).await.unwrap(),
        Moment::query().count(db).await.unwrap(),
    );
    json!({"s1": step1, "s2": step2, "s3": step3, "bulk": n, "body": body,
           "counts": [totals.0, totals.1, totals.2]})
}
