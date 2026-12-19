//! The edge suites: one group of S member values per call, written through loco-orm into one
//! typed column of `edge_vals`, then read back and queried. Typed columns are checked against an
//! in-memory model of the members (their Rust ordering), text columns against the database's own
//! comparison through raw SQL, so collation stays the database's.

use std::cell::RefCell;
use std::cmp::Ordering;

use chrono::{NaiveDate, NaiveDateTime, TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::types::{Date, Timestamp};
use rust_decimal::Decimal;
use serde_json::{json, Value};

use crate::{dbg_short, Cx, Seen, Val};

/// One member value. `may_reject`: the database may refuse it (an error is a pass); storing it
/// altered is a fail either way.
#[derive(Clone)]
pub struct Mem<T> {
    pub v: Option<T>,
    pub may_reject: bool,
}

fn ok<T>(v: T) -> Mem<T> {
    Mem {
        v: Some(v),
        may_reject: false,
    }
}
fn may<T>(v: T) -> Mem<T> {
    Mem {
        v: Some(v),
        may_reject: true,
    }
}
fn null<T>() -> Mem<T> {
    Mem {
        v: None,
        may_reject: false,
    }
}

/// Which query families a group runs.
#[derive(Clone, Copy)]
pub struct Ops {
    pub cmp: bool,
    pub order: bool,
    pub agg: bool,
    pub text: bool,
}
const RT: Ops = Ops {
    cmp: false,
    order: false,
    agg: false,
    text: false,
};
const ALL: Ops = Ops {
    cmp: true,
    order: true,
    agg: true,
    text: false,
};
const TEXT: Ops = Ops {
    cmp: true,
    order: true,
    agg: true,
    text: true,
};

fn e<E: std::fmt::Display>(what: &'static str) -> impl Fn(E) -> String {
    move |err| format!("{what}: {err}")
}

fn sorted(mut v: Vec<i64>) -> Vec<i64> {
    v.sort_unstable();
    v
}

fn want(op: &str, got: &[i64], want: &[i64]) -> Result<Seen, String> {
    if got == want {
        Ok(Seen::Ok)
    } else {
        Err(format!("{op}: orm {got:?} != oracle {want:?}"))
    }
}

fn q(col: &str) -> String {
    format!("\"{col}\"")
}

/// The member rows that made it into the table: (id, stored value).
type Stored<T> = Vec<(i64, Option<T>)>;

/// Generates one suite function per column. `$same` decides whether a value read back is the
/// value written; `$cmp` is the semantic ordering (None: use the database's, via raw SQL).
macro_rules! kind {
    ($fname:ident, $col:ident, $ty:ty, $tyf:literal, $same:expr, $cmp:expr) => {
        pub async fn $fname(cx: &mut Cx, s: &str, vals: Vec<Mem<$ty>>, ops: Ops) {
            let same: fn(&$ty, &$ty) -> bool = $same;
            let cmp: Option<fn(&$ty, &$ty) -> Ordering> = $cmp;
            let colname = stringify!($col);
            if !cx.list_only {
                if let Err(err) = cx.reset().await {
                    cx.case(s, 0, "reset", &[], async { Err::<Seen, String>(err) }).await;
                    return;
                }
            }
            let stored: RefCell<Stored<$ty>> = RefCell::new(Vec::new());

            // Roundtrip: create through the ORM, read back by key, compare.
            for (m, mem) in vals.iter().enumerate() {
                let mut f = vec!["write.create", "find.by_key", $tyf];
                if mem.v.is_none() {
                    f.push("type.option");
                }
                let db = cx.db.clone();
                let mem = mem.clone();
                let stored = &stored;
                cx.case(s, m, "roundtrip", &f, async move {
                    let created = Val::new()
                        .set(Val::k, m as i32)
                        .set(Val::$col, mem.v.clone())
                        .skip_validation()
                        .create().on(&db)
                        .await;
                    let rec = match created {
                        Ok(r) => r,
                        Err(err) if mem.may_reject => return Ok(Seen::Rejected(err.to_string())),
                        Err(err) => return Err(format!("create: {err}")),
                    };
                    let id = rec.id.into_inner();
                    let back = Val::query().find(rec.id).on(&db).await.map_err(e("find"))?;
                    // The oracle models what the table holds, so the query cases test the
                    // queries even when the write altered the value (reported here).
                    stored.borrow_mut().push((id, back.$col.clone()));
                    let fine = match (&back.$col, &mem.v) {
                        (None, None) => true,
                        (Some(a), Some(b)) => same(a, b),
                        // A value the database cannot hold (SQLite stores NaN as NULL).
                        (None, Some(_)) if mem.may_reject => {
                            return Ok(Seen::Rejected("stored as NULL".into()));
                        }
                        _ => false,
                    };
                    if !fine {
                        return Err(format!(
                            "stored altered: wrote {} read {}",
                            dbg_short(&mem.v),
                            dbg_short(&back.$col)
                        ));
                    }
                    Ok(Seen::Ok)
                })
                .await;
            }
            let st: Stored<$ty> = stored.into_inner();
            let all_ids: Vec<i64> = st.iter().map(|(i, _)| *i).collect();

            if ops.cmp {
                // Pivot comparisons: each non-null stored member against every row.
                type Pred<T> = fn(Ordering, &T) -> bool;
                let fam: [(&str, &str, Pred<$ty>, &str); 6] = [
                    ("eq", "=", |o, _| o == Ordering::Equal, "filter.eq"),
                    ("ne", "<>", |o, _| o != Ordering::Equal, "filter.ne"),
                    ("lt", "<", |o, _| o == Ordering::Less, "filter.lt"),
                    ("le", "<=", |o, _| o != Ordering::Greater, "filter.lte"),
                    ("gt", ">", |o, _| o == Ordering::Greater, "filter.gt"),
                    ("ge", ">=", |o, _| o != Ordering::Less, "filter.gte"),
                ];
                for (m, (pid, pv)) in st.iter().enumerate() {
                    let Some(pv) = pv.clone() else { continue };
                    for (op, sqlop, pred, ftag) in fam {
                        let db = cx.db.clone();
                        let raw = cx.raw.clone();
                        let st = &st;
                        let pv = pv.clone();
                        let pid = *pid;
                        cx.case(s, m, op, &[ftag, $tyf], async move {
                            let qy = match op {
                                "eq" => Val::filter(Val::$col.eq(pv.clone())),
                                "ne" => Val::filter(Val::$col.ne(pv.clone())),
                                "lt" => Val::filter(Val::$col.lt(pv.clone())),
                                "le" => Val::filter(Val::$col.le(pv.clone())),
                                "gt" => Val::filter(Val::$col.gt(pv.clone())),
                                _ => Val::filter(Val::$col.ge(pv.clone())),
                            };
                            let got = sorted(
                                qy.ids().on(&db).await.map_err(e("orm"))?.into_iter().map(|i| i.into_inner()).collect(),
                            );
                            let exp = match cmp {
                                Some(c) => st
                                    .iter()
                                    .filter(|(_, v)| v.as_ref().is_some_and(|v| pred(c(v, &pv), v)))
                                    .map(|(i, _)| *i)
                                    .collect(),
                                None => {
                                    let c = q(colname);
                                    raw.ids(format!(
                                        "SELECT id FROM edge_vals WHERE {c} {sqlop} (SELECT {c} FROM edge_vals WHERE id = {pid}) ORDER BY id"
                                    ))
                                    .await?
                                }
                            };
                            want(op, &got, &sorted(exp))
                        })
                        .await;
                    }
                }
                // in_list / not_in_list over the non-null members, then is_null / is_not_null.
                let nn: Vec<(i64, $ty)> = st.iter().filter_map(|(i, v)| v.clone().map(|v| (*i, v))).collect();
                let half: Vec<$ty> = nn.iter().step_by(2).map(|(_, v)| v.clone()).collect();
                let null_ids: Vec<i64> = st.iter().filter(|(_, v)| v.is_none()).map(|(i, _)| *i).collect();
                for (op, ftag) in [("in", "filter.in"), ("not_in", "filter.not_in"), ("is_null", "filter.is_null"), ("is_not_null", "filter.is_not_null")] {
                    let db = cx.db.clone();
                    let raw = cx.raw.clone();
                    let (half, nn, null_ids, st) = (half.clone(), &nn, &null_ids, &st);
                    cx.case(s, 0, op, &[ftag, $tyf], async move {
                        let qy = match op {
                            "in" => Val::filter(Val::$col.in_list(half.clone())),
                            "not_in" => Val::filter(Val::$col.not_in_list(half.clone())),
                            "is_null" => Val::filter(Val::$col.is_null()),
                            _ => Val::filter(Val::$col.is_not_null()),
                        };
                        let got = sorted(qy.ids().on(&db).await.map_err(e("orm"))?.into_iter().map(|i| i.into_inner()).collect());
                        let exp: Vec<i64> = match op {
                            "is_null" => null_ids.clone(),
                            "is_not_null" => nn.iter().map(|(i, _)| *i).collect(),
                            // Rails: `where(x: [])` is no row, `where.not(x: [])` every row.
                            "in" if half.is_empty() => vec![],
                            _ if half.is_empty() => st.iter().map(|(i, _)| *i).collect(),
                            _ => {
                                let picked: Vec<i64> = nn.iter().step_by(2).map(|(i, _)| *i).collect();
                                match cmp {
                                    Some(c) => {
                                        let inside = |v: &$ty| half.iter().any(|h| c(v, h) == Ordering::Equal);
                                        nn.iter()
                                            .filter(|(_, v)| if op == "in" { inside(v) } else { !inside(v) })
                                            .map(|(i, _)| *i)
                                            .collect()
                                    }
                                    None => {
                                        let c = q(colname);
                                        let list = if picked.is_empty() { "NULL".to_owned() } else { picked.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",") };
                                        let neg = if op == "in" { "" } else { "NOT" };
                                        if picked.is_empty() {
                                            if op == "in" { vec![] } else { nn.iter().map(|(i, _)| *i).collect() }
                                        } else {
                                            raw.ids(format!(
                                                "SELECT id FROM edge_vals WHERE {c} {neg} IN (SELECT {c} FROM edge_vals WHERE id IN ({list})) ORDER BY id"
                                            ))
                                            .await?
                                        }
                                    }
                                }
                            }
                        };
                        let _ = st;
                        want(op, &got, &sorted(exp))
                    })
                    .await;
                }
            }

            if ops.order {
                for (op, desc, nulls_first) in [("order_asc_nf", false, true), ("order_asc_nl", false, false), ("order_desc_nf", true, true), ("order_desc_nl", true, false)] {
                    let db = cx.db.clone();
                    let raw = cx.raw.clone();
                    let st = &st;
                    cx.case(s, 0, op, &["order.by", "order.nulls", $tyf], async move {
                        let sort = match (desc, nulls_first) {
                            (false, true) => Val::query().order(Val::$col.asc().nulls_first()),
                            (false, false) => Val::query().order(Val::$col.asc().nulls_last()),
                            (true, true) => Val::query().order(Val::$col.desc().nulls_first()),
                            (true, false) => Val::query().order(Val::$col.desc().nulls_last()),
                        };
                        let got: Vec<i64> = sort.order(Val::id).ids().on(&db).await.map_err(e("orm"))?.into_iter().map(|i| i.into_inner()).collect();
                        let exp: Vec<i64> = match cmp {
                            Some(c) => {
                                let mut v = st.clone();
                                v.sort_by(|(ia, a), (ib, b)| {
                                    let o = match (a, b) {
                                        (None, None) => Ordering::Equal,
                                        (None, Some(_)) => if nulls_first { Ordering::Less } else { Ordering::Greater },
                                        (Some(_), None) => if nulls_first { Ordering::Greater } else { Ordering::Less },
                                        (Some(a), Some(b)) => if desc { c(b, a) } else { c(a, b) },
                                    };
                                    o.then(ia.cmp(ib))
                                });
                                v.into_iter().map(|(i, _)| i).collect()
                            }
                            None => {
                                let dir = if desc { "DESC" } else { "ASC" };
                                let nf = if nulls_first { "FIRST" } else { "LAST" };
                                raw.ids(format!("SELECT id FROM edge_vals ORDER BY {} {dir} NULLS {nf}, id", q(colname))).await?
                            }
                        };
                        want(op, &got, &exp)
                    })
                    .await;
                }
            }

            if ops.agg {
                // min / max: the ORM's value against the value of the oracle's arg-min row.
                for (op, ftag) in [("min", "agg.min"), ("max", "agg.max")] {
                    let db = cx.db.clone();
                    let raw = cx.raw.clone();
                    let st = &st;
                    cx.case(s, 0, op, &[ftag, $tyf], async move {
                        let got: Option<$ty> = if op == "min" {
                            Val::query().minimum(Val::$col).on(&db).await
                        } else {
                            Val::query().maximum(Val::$col).on(&db).await
                        }
                        .map_err(e("orm"))?
                        .into();
                        let exp: Option<$ty> = match cmp {
                            Some(c) => st.iter().filter_map(|(_, v)| v.clone()).reduce(|a, b| {
                                let o = c(&a, &b);
                                if (op == "min") == (o == Ordering::Greater) { b } else { a }
                            }),
                            None => {
                                let agg = if op == "min" { "MIN" } else { "MAX" };
                                let c = q(colname);
                                let ids = raw.ids(format!("SELECT id FROM edge_vals WHERE {c} = (SELECT {agg}({c}) FROM edge_vals) ORDER BY id")).await?;
                                st.iter().find(|(i, _)| Some(i) == ids.first()).and_then(|(_, v)| v.clone())
                            }
                        };
                        let fine = match (&got, &exp) {
                            (None, None) => true,
                            (Some(a), Some(b)) => same(a, b),
                            _ => false,
                        };
                        if fine { Ok(Seen::Ok) } else { Err(format!("{op}: orm {} != oracle {}", dbg_short(&got), dbg_short(&exp))) }
                    })
                    .await;
                }
                // pluck: the column alone, in key order, against the stored values.
                {
                    let db = cx.db.clone();
                    let st = &st;
                    cx.case(s, 0, "pluck", &["find.pluck", $tyf], async move {
                        let got: Vec<Option<$ty>> = Val::query().order(Val::id).pluck(Val::$col).on(&db).await.map_err(e("orm"))?;
                        let fine = got.len() == st.len()
                            && got.iter().zip(st.iter()).all(|(a, (_, b))| match (a, b) {
                                (None, None) => true,
                                (Some(a), Some(b)) => same(a, b),
                                _ => false,
                            });
                        if fine { Ok(Seen::Ok) } else { Err(format!("pluck: {} != {}", dbg_short(&got), dbg_short(st))) }
                    })
                    .await;
                }
                // count of non-null values against the members.
                {
                    let db = cx.db.clone();
                    let n = st.iter().filter(|(_, v)| v.is_some()).count() as i64;
                    let total = st.len() as i64;
                    cx.case(s, 0, "count", &["agg.count", "filter.is_not_null", $tyf], async move {
                        let got = Val::filter(Val::$col.is_not_null()).count().on(&db).await.map_err(e("orm"))?;
                        let all = Val::query().count().on(&db).await.map_err(e("orm"))?;
                        if got == n && all == total { Ok(Seen::Ok) } else { Err(format!("count: orm {got}/{all} != {n}/{total}")) }
                    })
                    .await;
                }
            }

            if ops.text {
                text_ops(cx, s, &st.iter().map(|(i, v)| (*i, v.as_ref().and_then(AsText::as_text))).collect::<Vec<_>>(), colname, $tyf).await;
            }
            let _ = all_ids;
        }
    };
}

/// The id set of rows the ORM returns, sorted.
macro_rules! ids_of {
    ($qy:expr, $db:expr) => {
        sorted(
            $qy.ids()
                .on($db)
                .await
                .map_err(e("orm"))?
                .into_iter()
                .map(|i| i.into_inner())
                .collect(),
        )
    };
}

/// The text of a value for the text predicates (only the string kinds have one).
pub trait AsText {
    fn as_text(&self) -> Option<String> {
        None
    }
}
impl AsText for String {
    fn as_text(&self) -> Option<String> {
        Some(self.clone())
    }
}
impl AsText for i16 {}
impl AsText for i32 {}
impl AsText for i64 {}
impl AsText for f32 {}
impl AsText for f64 {}
impl AsText for bool {}
impl AsText for Decimal {}
impl AsText for Timestamp {}
impl AsText for Date {}
impl AsText for Vec<u8> {}

fn f64_same(a: &f64, b: &f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b
}
fn f32_same(a: &f32, b: &f32) -> bool {
    (a.is_nan() && b.is_nan()) || a == b
}

kind!(k_s, s, String, "type.string", |a, b| a == b, None);
kind!(k_t, t, String, "type.text", |a, b| a == b, None);
kind!(
    k_i2,
    i2,
    i16,
    "type.i16",
    |a, b| a == b,
    Some(|a, b| a.cmp(b))
);
kind!(
    k_i4,
    i4,
    i32,
    "type.i32",
    |a, b| a == b,
    Some(|a, b| a.cmp(b))
);
kind!(
    k_i8,
    i8,
    i64,
    "type.i64",
    |a, b| a == b,
    Some(|a, b| a.cmp(b))
);
kind!(
    k_d,
    d,
    Decimal,
    "type.decimal",
    |a, b| a == b,
    Some(|a, b| a.cmp(b))
);
kind!(
    k_d2,
    d2,
    Decimal,
    "type.decimal",
    |a, b| a == b,
    Some(|a, b| a.cmp(b))
);
kind!(
    k_f8,
    f8,
    f64,
    "type.f64",
    f64_same,
    Some(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal))
);
kind!(
    k_f4,
    f4,
    f32,
    "type.f32",
    f32_same,
    Some(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal))
);
kind!(
    k_b,
    b,
    bool,
    "type.bool",
    |a, b| a == b,
    Some(|a, b| a.cmp(b))
);
kind!(
    k_ts,
    ts,
    Timestamp,
    "type.datetime",
    |a, b| a == b,
    Some(|a, b| a.cmp(b))
);
kind!(
    k_dt,
    dt,
    Date,
    "type.date",
    |a, b| a == b,
    Some(|a, b| a.cmp(b))
);
kind!(
    k_by,
    by,
    Vec<u8>,
    "type.bytes",
    |a, b| a == b,
    Some(|a, b| a.cmp(b))
);

/// Text predicates on the string column: like / not_like / ilike against the database's own LIKE
/// (raw SQL), starts_with / ends_with / contains against Rust's literal substring test.
async fn text_ops(
    cx: &mut Cx,
    s: &str,
    st: &[(i64, Option<String>)],
    colname: &str,
    tyf: &'static str,
) {
    let c = q(colname);
    for (m, (pid, pv)) in st.iter().enumerate() {
        let Some(pv) = pv.clone() else { continue };
        for op in [
            "like",
            "not_like",
            "ilike",
            "starts_with",
            "ends_with",
            "contains",
        ] {
            let ftag = match op {
                "like" => "filter.like",
                "not_like" => "filter.not_like",
                "ilike" => "filter.ilike",
                "starts_with" => "filter.starts_with",
                "ends_with" => "filter.ends_with",
                _ => "filter.contains",
            };
            let db = cx.db.clone();
            let raw = cx.raw.clone();
            let pg = cx.pg;
            let (pv, pid, c) = (pv.clone(), *pid, c.clone());
            let is_t = colname == "t";
            cx.case(s, m, op, &[ftag, tyf], async move {
                macro_rules! run {
                    ($cond_s:expr, $cond_t:expr) => {
                        if is_t {
                            ids_of!(Val::filter($cond_t), &db)
                        } else {
                            ids_of!(Val::filter($cond_s), &db)
                        }
                    };
                }
                let got: Result<Vec<i64>, String> = async {
                    Ok(match op {
                        "like" => run!(Val::s.like(pv.clone()), Val::t.like(pv.clone())),
                        "not_like" => {
                            run!(Val::s.not_like(pv.clone()), Val::t.not_like(pv.clone()))
                        }
                        "ilike" => run!(Val::s.ilike(pv.clone()), Val::t.ilike(pv.clone())),
                        "starts_with" => run!(
                            Val::s.starts_with(pv.clone()),
                            Val::t.starts_with(pv.clone())
                        ),
                        "ends_with" => {
                            run!(Val::s.ends_with(pv.clone()), Val::t.ends_with(pv.clone()))
                        }
                        _ => run!(Val::s.contains(pv.clone()), Val::t.contains(pv.clone())),
                    })
                }
                .await;
                let exp: Vec<i64> = match op {
                    "like" | "not_like" | "ilike" => {
                        let sub = format!("(SELECT {c} FROM edge_vals WHERE id = {pid})");
                        let pred = match (op, pg) {
                            ("like", _) => format!("{c} LIKE {sub}"),
                            ("not_like", _) => format!("{c} NOT LIKE {sub}"),
                            ("ilike", true) => format!("{c} ILIKE {sub}"),
                            _ => format!("lower({c}) LIKE lower({sub})"),
                        };
                        // SQLite's LIKE is case-insensitive for ASCII by default; the ORM's
                        // `like` is the database's LIKE, so the oracle is too.
                        match (
                            raw.ids(format!("SELECT id FROM edge_vals WHERE {pred} ORDER BY id"))
                                .await,
                            &got,
                        ) {
                            // A pattern the database refuses (PostgreSQL: a trailing escape
                            // character) is refused through the ORM too.
                            (Err(re), Err(oe)) => {
                                return Ok(Seen::Rejected(format!("{oe} / {re}")))
                            }
                            (r, _) => r?,
                        }
                    }
                    _ => {
                        let texts = raw
                            .texts(format!("SELECT {c} FROM edge_vals ORDER BY id"))
                            .await?;
                        let ids = raw
                            .ids("SELECT id FROM edge_vals ORDER BY id".into())
                            .await?;
                        ids.into_iter()
                            .zip(texts)
                            .filter(|(_, t)| {
                                t.as_ref().is_some_and(|t| match op {
                                    "starts_with" => t.starts_with(&pv),
                                    "ends_with" => t.ends_with(&pv),
                                    _ => t.contains(&pv),
                                })
                            })
                            .map(|(i, _)| i)
                            .collect()
                    }
                };
                want(op, &got?, &sorted(exp))
            })
            .await;
        }
    }
}

fn ts(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, us: u32) -> Timestamp {
    let n: NaiveDateTime = NaiveDate::from_ymd_opt(y, mo, d)
        .unwrap()
        .and_hms_micro_opt(h, mi, s, us)
        .unwrap();
    Utc.from_utc_datetime(&n)
}
fn date(y: i32, m: u32, d: u32) -> Date {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}
fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

/// JSON: roundtrip and is_null only (JSON equality is not a column comparison).
async fn json_suite(cx: &mut Cx, s: &str, vals: Vec<Option<Value>>) {
    if !cx.list_only {
        if let Err(err) = cx.reset().await {
            cx.case(s, 0, "reset", &[], async { Err::<Seen, String>(err) })
                .await;
            return;
        }
    }
    let nulls = RefCell::new(Vec::<i64>::new());
    for (m, v) in vals.iter().enumerate() {
        let db = cx.db.clone();
        let v = v.clone();
        let nulls = &nulls;
        let mut f = vec!["write.create", "find.by_key", "type.json"];
        if v.is_none() {
            f.push("type.option");
        }
        cx.case(s, m, "roundtrip", &f, async move {
            let rec = Val::new()
                .set(Val::k, m as i32)
                .set(Val::j, v.clone())
                .skip_validation()
                .create()
                .on(&db)
                .await
                .map_err(e("create"))?;
            let back = Val::query().find(rec.id).on(&db).await.map_err(e("find"))?;
            if back.j.is_none() {
                nulls.borrow_mut().push(rec.id.into_inner());
            }
            // JSON null may come back as SQL NULL (Rails stores nil either way); anything else must match.
            match (&v, &back.j) {
                (a, b) if a == b => Ok(Seen::Ok),
                (Some(Value::Null), None) => Ok(Seen::Ok),
                _ => Err(format!(
                    "stored altered: wrote {} read {}",
                    dbg_short(&v),
                    dbg_short(&back.j)
                )),
            }
        })
        .await;
    }
    let db = cx.db.clone();
    let nulls = nulls.into_inner();
    cx.case(
        s,
        0,
        "is_null",
        &["filter.is_null", "type.json"],
        async move {
            let got = ids_of!(Val::filter(Val::j.is_null()), &db);
            want("is_null", &got, &sorted(nulls))
        },
    )
    .await;
}

/// in.*: empty lists, NULL members, and lists past the dialect's bind limit.
async fn in_suite(cx: &mut Cx) {
    if !cx.list_only {
        if cx.reset().await.is_err() {
            return;
        }
    }
    let db = cx.db.clone();
    let n = 50i32;
    let seeded = RefCell::new(Vec::<(i64, Option<i32>)>::new());
    {
        let seeded = &seeded;
        let db = db.clone();
        cx.case(
            "in.empty",
            0,
            "seed",
            &["write.create", "type.i32"],
            async move {
                for k in 0..n {
                    let v = if k % 5 == 0 { None } else { Some(k) };
                    let r = Val::new()
                        .set(Val::k, k)
                        .set(Val::i4, v)
                        .skip_validation()
                        .create()
                        .on(&db)
                        .await
                        .map_err(e("create"))?;
                    seeded.borrow_mut().push((r.id.into_inner(), v));
                }
                Ok(Seen::Ok)
            },
        )
        .await;
    }
    let st = seeded.into_inner();
    let non_null: Vec<i64> = st
        .iter()
        .filter(|(_, v)| v.is_some())
        .map(|(i, _)| *i)
        .collect();
    let all: Vec<i64> = st.iter().map(|(i, _)| *i).collect();
    {
        let db = db.clone();
        cx.case(
            "in.empty",
            0,
            "in_empty",
            &["filter.in", "type.i32"],
            async move {
                let got = ids_of!(Val::filter(Val::i4.in_list(Vec::<i32>::new())), &db);
                want("in []", &got, &[])
            },
        )
        .await;
    }
    {
        let db = db.clone();
        let exp = non_null.clone();
        cx.case(
            "in.empty",
            1,
            "not_in_empty",
            &["filter.not_in", "type.i32"],
            async move {
                let got = ids_of!(Val::filter(Val::i4.not_in_list(Vec::<i32>::new())), &db);
                // Rails: `where.not(x: [])` is every row, NULLs included.
                let a = want("not in []", &got, &exp);
                let b = want("not in []", &got, &sorted(all));
                a.or(b)
            },
        )
        .await;
    }
    {
        let db = db.clone();
        let exp: Vec<i64> = st
            .iter()
            .filter(|(_, v)| matches!(v, Some(1) | None))
            .map(|(i, _)| *i)
            .collect();
        cx.case(
            "in.null_member",
            0,
            "in_nullable",
            &["filter.in", "filter.is_null", "type.i32", "type.option"],
            async move {
                let got = ids_of!(
                    Val::filter(Val::i4.in_list_nullable(vec![Some(1i32), None])),
                    &db
                );
                want("in (1, NULL)", &got, &sorted(exp))
            },
        )
        .await;
    }
    {
        let db = db.clone();
        let exp: Vec<i64> = st
            .iter()
            .filter(|(_, v)| *v == Some(1))
            .map(|(i, _)| *i)
            .collect();
        cx.case(
            "in.single",
            0,
            "in_one",
            &["filter.in", "type.i32"],
            async move {
                let got = ids_of!(Val::filter(Val::i4.in_list(vec![1i32])), &db);
                want("in (1)", &got, &sorted(exp))
            },
        )
        .await;
    }
    for (m, size) in [33_000usize, 70_000].into_iter().enumerate() {
        let db = db.clone();
        let exp: Vec<i64> = st
            .iter()
            .filter(|(_, v)| v.is_some_and(|v| v % 2 == 1))
            .map(|(i, _)| *i)
            .collect();
        let exp_not: Vec<i64> = st
            .iter()
            .filter(|(_, v)| v.is_some_and(|v| v % 2 == 0))
            .map(|(i, _)| *i)
            .collect();
        cx.case(
            "in.over_bind_limit",
            m,
            "in_big",
            &["filter.in", "filter.not_in", "type.i32"],
            async move {
                let list: Vec<i32> = (0..size as i32).map(|x| 2 * x + 1).collect();
                let got = ids_of!(Val::filter(Val::i4.in_list(list.clone())), &db);
                want("in big", &got, &sorted(exp))?;
                let got = ids_of!(Val::filter(Val::i4.not_in_list(list)), &db);
                want("not in big", &got, &sorted(exp_not))
            },
        )
        .await;
    }
}

/// rows.* / page.* / bulk.*: shapes of the table, not of a value.
async fn rows_suite(cx: &mut Cx) {
    let db = cx.db.clone();
    let _ = cx.reset().await;
    {
        let db = db.clone();
        cx.case(
            "rows.empty",
            0,
            "aggregates",
            &[
                "agg.count",
                "agg.min",
                "agg.max",
                "agg.sum",
                "agg.avg",
                "find.first",
                "find.exists",
                "type.i32",
            ],
            async move {
                let n = Val::query().count().on(&db).await.map_err(e("count"))?;
                let mn = Val::query()
                    .minimum(Val::i4)
                    .on(&db)
                    .await
                    .map_err(e("min"))?;
                let mx = Val::query()
                    .maximum(Val::i4)
                    .on(&db)
                    .await
                    .map_err(e("max"))?;
                let sm = Val::query().sum(Val::i4).on(&db).await.map_err(e("sum"))?;
                let av = Val::query()
                    .average(Val::i4)
                    .on(&db)
                    .await
                    .map_err(e("avg"))?;
                let first = Val::query()
                    .order(Val::id)
                    .first()
                    .on(&db)
                    .await
                    .map_err(e("first"))?;
                let ex = Val::query().exists().on(&db).await.map_err(e("exists"))?;
                let out = json!([
                    n,
                    dbg_short(&mn),
                    dbg_short(&mx),
                    dbg_short(&sm),
                    av,
                    first.is_some(),
                    ex
                ]);
                if n == 0
                    && mn.is_none()
                    && mx.is_none()
                    && sm.is_none()
                    && av.is_none()
                    && first.is_none()
                    && !ex
                {
                    Ok(Seen::Ok)
                } else {
                    Err(format!("empty table: {out}"))
                }
            },
        )
        .await;
    }
    {
        let db = db.clone();
        cx.case(
            "rows.single",
            0,
            "aggregates",
            &[
                "agg.count",
                "agg.min",
                "agg.max",
                "agg.sum",
                "agg.avg",
                "find.first",
                "find.last",
                "type.i32",
            ],
            async move {
                Val::new()
                    .set(Val::k, 0)
                    .set(Val::i4, Some(7))
                    .skip_validation()
                    .create()
                    .on(&db)
                    .await
                    .map_err(e("create"))?;
                let n = Val::query().count().on(&db).await.map_err(e("count"))?;
                let mn = Val::query()
                    .minimum(Val::i4)
                    .on(&db)
                    .await
                    .map_err(e("min"))?;
                let mx = Val::query()
                    .maximum(Val::i4)
                    .on(&db)
                    .await
                    .map_err(e("max"))?;
                let sm = Val::query().sum(Val::i4).on(&db).await.map_err(e("sum"))?;
                let av = Val::query()
                    .average(Val::i4)
                    .on(&db)
                    .await
                    .map_err(e("avg"))?;
                let f = Val::query()
                    .order(Val::id)
                    .first()
                    .on(&db)
                    .await
                    .map_err(e("first"))?;
                let l = Val::query()
                    .order(Val::id)
                    .last()
                    .on(&db)
                    .await
                    .map_err(e("last"))?;
                let good = n == 1
                    && mn == Some(7)
                    && mx == Some(7)
                    && format!("{sm:?}").contains('7')
                    && av == Some(7.0)
                    && f.as_ref().map(|r| r.id) == l.as_ref().map(|r| r.id)
                    && f.is_some();
                if good {
                    Ok(Seen::Ok)
                } else {
                    Err(format!(
                        "single row: n={n} min={mn:?} max={mx:?} sum={sm:?} avg={av:?}"
                    ))
                }
            },
        )
        .await;
    }
    // page.boundaries over 23 rows, ordered by key.
    let _ = cx.reset().await;
    let total = 23usize;
    let ids = RefCell::new(Vec::<i64>::new());
    {
        let db = db.clone();
        let ids = &ids;
        cx.case(
            "bulk.sizes",
            0,
            "insert_23",
            &["bulk.insert_many", "agg.count", "type.i32"],
            async move {
                let rows: Vec<_> = (0..total as i32)
                    .map(|k| Val::new().set(Val::k, k).set(Val::i4, Some(k)))
                    .collect();
                let keys = Val::insert_all(rows)
                    .returning_keys()
                    .on(&db)
                    .await
                    .map_err(e("insert_all"))?;
                ids.borrow_mut()
                    .extend(keys.into_iter().map(|k| k.into_inner()));
                let n = Val::query().count().on(&db).await.map_err(e("count"))?;
                if n as usize == total && ids.borrow().len() == total {
                    Ok(Seen::Ok)
                } else {
                    Err(format!("inserted {n}, keys {}", ids.borrow().len()))
                }
            },
        )
        .await;
    }
    let ids = sorted(ids.into_inner());
    let points: [(u64, u64); 9] = [
        (0, 0),
        (0, 1),
        (1, 0),
        (5, 0),
        (5, 20),
        (5, 22),
        (5, 23),
        (5, 24),
        (23, 0),
    ];
    for (m, (limit, offset)) in points.into_iter().enumerate() {
        let db = db.clone();
        let exp: Vec<i64> = ids
            .iter()
            .copied()
            .skip(offset as usize)
            .take(limit as usize)
            .collect();
        cx.case(
            "page.boundaries",
            m,
            "limit_offset",
            &["page.limit", "page.offset", "order.by", "type.i32"],
            async move {
                let got: Vec<i64> = Val::query()
                    .order(Val::id)
                    .limit(limit)
                    .offset(offset)
                    .ids()
                    .on(&db)
                    .await
                    .map_err(e("orm"))?
                    .into_iter()
                    .map(|i| i.into_inner())
                    .collect();
                want(&format!("limit {limit} offset {offset}"), &got, &exp)
            },
        )
        .await;
    }
    for (m, (page, size)) in [(1u64, 10u64), (3, 10), (4, 10), (1, 23), (1, 24)]
        .into_iter()
        .enumerate()
    {
        let db = db.clone();
        let exp: Vec<i64> = ids
            .iter()
            .copied()
            .skip(((page - 1) * size) as usize)
            .take(size as usize)
            .collect();
        cx.case(
            "page.boundaries",
            9 + m,
            "paginate",
            &["page.paginate", "order.by", "type.i32"],
            async move {
                let p = Val::query()
                    .order(Val::id)
                    .paginate(page, size)
                    .on(&db)
                    .await
                    .map_err(e("orm"))?;
                let got: Vec<i64> = p.items.iter().map(|r| r.id.into_inner()).collect();
                want(&format!("page {page} size {size}"), &got, &exp)
            },
        )
        .await;
    }
    // bulk.sizes: 0, 1 and 1000 rows in one insert.
    for (m, size) in [0usize, 1, 1000].into_iter().enumerate() {
        let db = db.clone();
        let _ = cx.reset().await;
        cx.case(
            "bulk.sizes",
            1 + m,
            "insert_many",
            &["bulk.insert_many", "agg.count", "type.i32"],
            async move {
                let rows: Vec<_> = (0..size as i32)
                    .map(|k| Val::new().set(Val::k, k).set(Val::i4, Some(k)))
                    .collect();
                let n = if size == 0 {
                    0
                } else {
                    Val::insert_all(rows)
                        .run()
                        .on(&db)
                        .await
                        .map_err(e("insert_all"))?
                };
                let c = Val::query().count().on(&db).await.map_err(e("count"))?;
                if n as usize == size && c as usize == size {
                    Ok(Seen::Ok)
                } else {
                    Err(format!("size {size}: inserted {n}, count {c}"))
                }
            },
        )
        .await;
    }
    // delete_all then count.
    {
        let db = db.clone();
        cx.case(
            "bulk.sizes",
            4,
            "delete_all",
            &["write.delete_all", "agg.count", "type.i32"],
            async move {
                let n = Val::query()
                    .all_rows()
                    .delete_all()
                    .on(&db)
                    .await
                    .map_err(e("delete_all"))?;
                let c = Val::query().count().on(&db).await.map_err(e("count"))?;
                if n == 1000 && c == 0 {
                    Ok(Seen::Ok)
                } else {
                    Err(format!("deleted {n}, left {c}"))
                }
            },
        )
        .await;
    }
}

/// int.overflow: arithmetic past the column's range must fail, never wrap or store a value the
/// column type cannot read back.
async fn overflow_suite(cx: &mut Cx) {
    let _ = cx.reset().await;
    let db = cx.db.clone();
    for (m, (start, by)) in [(i16::MAX, 1i16), (i16::MIN, -1)].into_iter().enumerate() {
        let db = db.clone();
        cx.case(
            "int.overflow",
            m,
            "increment",
            &["write.increment", "write.update", "type.i16"],
            async move {
                let rec = Val::new()
                    .set(Val::k, m as i32)
                    .set(Val::i2, Some(start))
                    .skip_validation()
                    .create()
                    .on(&db)
                    .await
                    .map_err(e("create"))?;
                let id = rec.id;
                match rec.increment_now(Val::i2, by as i64).on(&db).await {
                    Err(err) => Ok(Seen::Rejected(err.to_string())),
                    Ok(_) => match Val::query().find(id).on(&db).await {
                        Err(err) => Err(format!("increment stored an unreadable value: {err}")),
                        Ok(back) => Err(format!("increment past range accepted: {:?}", back.i2)),
                    },
                }
            },
        )
        .await;
    }
}

/// update: rewrite each member through `change()` and read it back.
async fn update_suite(cx: &mut Cx, s: &str, vals: Vec<Option<String>>) {
    let _ = cx.reset().await;
    let db = cx.db.clone();
    for (m, v) in vals.into_iter().enumerate() {
        let db = db.clone();
        cx.case(
            s,
            m,
            "update",
            &["write.update", "find.by_key", "type.string"],
            async move {
                let rec = Val::new()
                    .set(Val::k, m as i32)
                    .set(Val::s, Some("x".to_owned()))
                    .skip_validation()
                    .create()
                    .on(&db)
                    .await
                    .map_err(e("create"))?;
                let id = rec.id;
                rec.change()
                    .set(Val::s, v.clone())
                    .skip_validation()
                    .update()
                    .on(&db)
                    .await
                    .map_err(e("update"))?;
                let back = Val::query().find(id).on(&db).await.map_err(e("find"))?;
                if back.s == v {
                    Ok(Seen::Ok)
                } else {
                    Err(format!(
                        "update altered: wrote {} read {}",
                        dbg_short(&v),
                        dbg_short(&back.s)
                    ))
                }
            },
        )
        .await;
    }
}

fn strs(v: &[&str]) -> Vec<Mem<String>> {
    v.iter().map(|s| ok((*s).to_owned())).collect()
}

pub async fn all(cx: &mut Cx) {
    let pg = cx.pg;
    // Strings: the varchar(255) column with the full predicate set.
    let groups: Vec<(&str, Vec<Mem<String>>)> = vec![
        (
            "str.empty_ws",
            strs(&["", " ", "  ", "\t", "\n", " a ", "a"]),
        ),
        (
            "str.quoting",
            strs(&[
                "'",
                "''",
                "\"",
                "\\",
                "';--",
                "a'b\"c\\d",
                "$1",
                "?",
                ":name",
                "\\'",
            ]),
        ),
        (
            "str.like_meta",
            strs(&[
                "%", "_", "a%b", "a_b", "axb", "\\", "\\%", "[a]", "100%", "a",
            ]),
        ),
        (
            "str.case",
            strs(&[
                "a", "A", "abc", "ABC", "ß", "SS", "ss", "İ", "i", "I", "Σ", "σ", "ς", "é", "É",
            ]),
        ),
        (
            "uni.normalization",
            strs(&[
                "\u{e9}", "e\u{301}", "\u{c5}", "\u{212b}", "A\u{30a}", "\u{fb01}", "fi",
            ]),
        ),
        (
            "uni.astral",
            strs(&[
                "\u{1f600}",
                "\u{1d518}",
                "\u{1f469}\u{200d}\u{1f469}\u{200d}\u{1f467}",
                "a\u{1f600}b",
                "\u{10ffff}",
            ]),
        ),
        (
            "uni.bidi_invisible",
            vec![
                ok("\u{200b}".to_owned()),
                ok("\u{202e}abc".to_owned()),
                ok("\u{feff}x".to_owned()),
                ok("x\u{200d}".to_owned()),
                // NUL: PostgreSQL text cannot hold it; SQLite can. Either a clean refusal or the
                // exact value back.
                may("a\u{0}b".to_owned()),
            ],
        ),
        (
            "str.limit",
            vec![
                ok("x".repeat(255)),
                ok("\u{e9}".repeat(255)),
                ok("\u{1f600}".repeat(255)),
                may("x".repeat(256)),
                may("\u{e9}".repeat(256)),
            ],
        ),
        (
            "null.heavy",
            vec![
                null(),
                null(),
                ok("a".into()),
                null(),
                ok("b".into()),
                null(),
                ok("a".into()),
                null(),
            ],
        ),
        ("null.all", vec![null(), null(), null()]),
        (
            "dup.values",
            strs(&["same", "same", "same", "other", "same"]),
        ),
        (
            "sort.ties",
            vec![
                ok("b".into()),
                ok("a".into()),
                ok("b".into()),
                ok("a".into()),
                null(),
                ok("c".into()),
                null(),
            ],
        ),
    ];
    for (s, vals) in groups {
        let ops = if s == "str.limit" { ALL } else { TEXT };
        k_s(cx, s, vals, ops).await;
    }
    // Text column: long values.
    k_t(
        cx,
        "str.large_1mb",
        vec![
            ok("y".repeat(1 << 20)),
            ok("\u{e9}".repeat(1 << 19)),
            ok("z".into()),
        ],
        ALL,
    )
    .await;
    k_t(cx, "str.empty_ws", strs(&["", " ", "\r\n", "\u{a0}"]), TEXT).await;

    // Integers.
    k_i2(
        cx,
        "int.bounds",
        vec![ok(i16::MIN), ok(-1), ok(0), ok(1), ok(i16::MAX), null()],
        ALL,
    )
    .await;
    k_i4(
        cx,
        "int.bounds",
        vec![ok(i32::MIN), ok(-1), ok(0), ok(1), ok(i32::MAX), null()],
        ALL,
    )
    .await;
    k_i8(
        cx,
        "int.bounds",
        vec![
            ok(i64::MIN),
            ok(-1),
            ok(0),
            ok(1),
            ok(i64::MAX),
            ok(1 << 53),
            ok((1 << 53) + 1),
            null(),
        ],
        ALL,
    )
    .await;
    k_i4(
        cx,
        "null.heavy",
        vec![null(), ok(3), null(), null(), ok(-3), null(), ok(3), null()],
        ALL,
    )
    .await;
    k_i4(cx, "null.all", vec![null(), null(), null(), null()], ALL).await;
    k_i4(
        cx,
        "sort.nulls",
        vec![ok(2), null(), ok(1), null(), ok(3), ok(2)],
        ALL,
    )
    .await;
    k_i4(
        cx,
        "sort.ties",
        vec![ok(1), ok(1), ok(1), ok(0), ok(1), ok(2)],
        ALL,
    )
    .await;
    k_i4(cx, "dup.values", vec![ok(5), ok(5), ok(5), ok(5)], ALL).await;
    k_i8(
        cx,
        "sort.nulls",
        vec![ok(-1), null(), ok(i64::MAX), null(), ok(i64::MIN)],
        ALL,
    )
    .await;
    overflow_suite(cx).await;

    // Booleans.
    k_b(
        cx,
        "bool.repr",
        vec![ok(true), ok(false), null(), ok(true), ok(false)],
        ALL,
    )
    .await;
    k_b(
        cx,
        "sort.nulls",
        vec![null(), ok(true), ok(false), null()],
        ALL,
    )
    .await;

    // Decimals.
    k_d(
        cx,
        "dec.precision",
        vec![
            ok(dec("0")),
            ok(dec("0.1")),
            ok(dec("0.0000000001")),
            ok(dec("-0.0000000001")),
            ok(dec("1.1000000000")),
            ok(dec("0.3")),
            ok(dec("123456789.0123456")),
            null(),
        ],
        ALL,
    )
    .await;
    // Past 15 significant digits: PostgreSQL numeric holds them; SQLite's NUMERIC affinity
    // converts to an 8-byte float (a database limit, Rails sees the same), so SQLite skips them.
    if pg {
        k_d(
            cx,
            "dec.precision",
            vec![
                ok(dec("123456789012345678.1234567890")),
                ok(dec("-123456789012345678.1234567890")),
                ok(dec("999999999999999999.9999999999")),
                ok(dec("0.1234567890")),
            ],
            ALL,
        )
        .await;
    }
    k_d2(
        cx,
        "dec.precision",
        vec![
            ok(dec("0.01")),
            ok(dec("-0.01")),
            ok(dec("99999999.99")),
            ok(dec("-99999999.99")),
            ok(dec("1.10")),
            may(dec("100000000.00")),
        ],
        ALL,
    )
    .await;
    k_d(
        cx,
        "sort.ties",
        vec![
            ok(dec("1.0")),
            ok(dec("1.00")),
            ok(dec("1")),
            ok(dec("0.9999999999")),
        ],
        ALL,
    )
    .await;

    // Floats. NaN and the infinities only roundtrip: their ordering is the database's choice.
    k_f8(
        cx,
        "float.special",
        vec![
            ok(0.0),
            ok(-0.0),
            ok(f64::MIN_POSITIVE),
            ok(5e-324),
            ok(f64::MAX),
            ok(f64::MIN),
            ok(0.1),
            ok(1e300),
            ok(-1e-300),
        ],
        ALL,
    )
    .await;
    k_f8(
        cx,
        "float.special",
        vec![may(f64::NAN), may(f64::INFINITY), may(f64::NEG_INFINITY)],
        RT,
    )
    .await;
    k_f4(
        cx,
        "float.special",
        vec![
            ok(0.0),
            ok(-0.0),
            ok(f32::MIN_POSITIVE),
            ok(f32::MAX),
            ok(f32::MIN),
            ok(0.1),
            ok(16_777_217.0),
        ],
        ALL,
    )
    .await;
    k_f4(
        cx,
        "float.special",
        vec![may(f32::NAN), may(f32::INFINITY)],
        RT,
    )
    .await;

    // Timestamps and dates.
    k_ts(
        cx,
        "time.range",
        vec![
            ok(ts(1970, 1, 1, 0, 0, 0, 0)),
            ok(ts(1969, 12, 31, 23, 59, 59, 999_999)),
            ok(ts(2000, 2, 29, 12, 0, 0, 0)),
            ok(ts(1900, 1, 1, 0, 0, 0, 0)),
            ok(ts(1, 1, 1, 0, 0, 0, 0)),
            ok(ts(9999, 12, 31, 23, 59, 59, 999_999)),
            ok(ts(2038, 1, 19, 3, 14, 8, 0)),
            null(),
        ],
        ALL,
    )
    .await;
    k_ts(
        cx,
        "time.precision",
        vec![
            ok(ts(2024, 1, 1, 0, 0, 0, 1)),
            ok(ts(2024, 1, 1, 0, 0, 0, 999_999)),
            ok(ts(2024, 1, 1, 0, 0, 0, 500_000)),
            ok(ts(2024, 1, 1, 0, 0, 0, 0)),
            ok(ts(2024, 1, 1, 0, 0, 1, 0)),
        ],
        ALL,
    )
    .await;
    k_dt(
        cx,
        "time.range",
        vec![
            ok(date(1970, 1, 1)),
            ok(date(1, 1, 1)),
            ok(date(9999, 12, 31)),
            ok(date(2000, 2, 29)),
            ok(date(1900, 2, 28)),
            null(),
        ],
        ALL,
    )
    .await;

    // Bytes.
    k_by(
        cx,
        "blob.edge",
        vec![
            ok(vec![]),
            ok(vec![0]),
            ok(vec![0, 0]),
            ok(vec![255]),
            ok((0..=255).collect()),
            ok(vec![0xde, 0xad, 0xbe, 0xef]),
            ok(vec![b'a'; 65_536]),
            null(),
        ],
        Ops {
            cmp: true,
            order: false,
            agg: false,
            text: false,
        },
    )
    .await;

    // JSON.
    json_suite(
        cx,
        "json.null",
        vec![
            Some(Value::Null),
            None,
            Some(json!({})),
            Some(json!([])),
            Some(json!({"a": null})),
            Some(json!("null")),
        ],
    )
    .await;
    json_suite(
        cx,
        "json.structure",
        vec![
            Some(json!({"a": {"b": {"c": [1, 2, {"d": "e"}]}}})),
            Some(json!({"\u{e9}": "\u{1f600}", "quote\"key": "back\\slash"})),
            Some(json!(1e300)),
            Some(json!(9_223_372_036_854_775_807i64)),
            Some(json!(-0.5)),
            Some(json!("line\nbreak\ttab")),
            Some(json!([[], {}, [[]]])),
            Some(json!(true)),
        ],
    )
    .await;

    in_suite(cx).await;
    rows_suite(cx).await;
    update_suite(
        cx,
        "str.quoting",
        vec![
            Some("'".into()),
            Some("a'b\"c\\d".into()),
            Some("';--".into()),
            None,
        ],
    )
    .await;
    update_suite(
        cx,
        "str.empty_ws",
        vec![Some(String::new()), Some(" ".into()), None],
    )
    .await;
}
