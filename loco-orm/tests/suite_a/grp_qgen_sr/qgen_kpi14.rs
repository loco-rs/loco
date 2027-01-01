//! A seeded round of random read queries over one table, checked two ways that
//! need no `ActiveRecord`: the metamorphic identities of queries (`count` = length of the
//! result, `exists` = `count > 0`, `p` / `not p` / `p is null` partition the table, pages
//! concatenate to the whole, a reversed total order reverses the result) and cross-dialect
//! agreement (SQLite and, when `ORM_PG_URL` is set, Postgres return the same ids).
//! The `ActiveRecord` oracle is not used: no new traces exist for generated queries.
//!
//! `QGEN_TREES` (default 600) sets the number of trees per dialect, `QGEN_SEED` the base seed.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{count, max, min, sum};
use loco_orm::Dialect;

#[model(table_name = "qg_items")]
pub struct Item {
    pub id: Id<Item>,
    pub a: i64,
    pub b: Option<i64>,
    pub s: Option<String>,
    pub f: bool,
}

struct Rng(u64);
impl Rng {
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    const fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const WORDS: [&str; 8] = ["ab", "abc", "b", "bc", "ca", "cab", "zz", "a"];

#[derive(Clone, Debug)]
enum P {
    ACmp(u8, i64),
    BCmp(u8, i64),
    AIn(Vec<i64>),
    BIn(Vec<i64>),
    ABetween(i64, i64),
    BNull(bool),
    SNull(bool),
    SEq(&'static str),
    SLike(String),
    Flag(bool),
    And(Vec<Self>),
    Or(Vec<Self>),
    Not(Box<Self>),
}

fn make(rng: &mut Rng, depth: u32) -> P {
    let leaf = depth == 0 || rng.below(3) == 0;
    if leaf {
        return match rng.below(11) {
            0 => P::ACmp(rng.below(6) as u8, rng.below(12) as i64 - 1),
            1 => P::BCmp(rng.below(6) as u8, rng.below(12) as i64 - 1),
            2 => P::AIn((0..=rng.below(3)).map(|_| rng.below(10) as i64).collect()),
            3 => P::BIn((0..=rng.below(3)).map(|_| rng.below(10) as i64).collect()),
            4 => {
                let lo = rng.below(8) as i64;
                P::ABetween(lo, lo + rng.below(5) as i64)
            }
            5 => P::BNull(rng.below(2) == 0),
            6 => P::SNull(rng.below(2) == 0),
            7 => P::SEq(WORDS[rng.below(8) as usize]),
            8 => {
                let w = WORDS[rng.below(8) as usize];
                let pat = match rng.below(3) {
                    0 => format!("{w}%"),
                    1 => format!("%{w}"),
                    _ => format!("%{w}%"),
                };
                P::SLike(pat)
            }
            _ => P::Flag(rng.below(2) == 0),
        };
    }
    match rng.below(3) {
        0 => P::And(
            (0..=rng.below(2) + 1)
                .map(|_| make(rng, depth - 1))
                .collect(),
        ),
        1 => P::Or(
            (0..=rng.below(2) + 1)
                .map(|_| make(rng, depth - 1))
                .collect(),
        ),
        _ => P::Not(Box::new(make(rng, depth - 1))),
    }
}

fn cond(p: &P) -> Cond<Item> {
    match p {
        P::ACmp(op, v) => match op {
            0 => Item::a.eq(*v),
            1 => Item::a.ne(*v),
            2 => Item::a.gt(*v),
            3 => Item::a.ge(*v),
            4 => Item::a.lt(*v),
            _ => Item::a.le(*v),
        },
        P::BCmp(op, v) => match op {
            0 => Item::b.eq(*v),
            1 => Item::b.ne(*v),
            2 => Item::b.gt(*v),
            3 => Item::b.ge(*v),
            4 => Item::b.lt(*v),
            _ => Item::b.le(*v),
        },
        P::AIn(v) => Item::a.in_list(v.clone()),
        P::BIn(v) => Item::b.in_list(v.clone()),
        P::ABetween(lo, hi) => Item::a.between(*lo, *hi),
        P::BNull(true) => Item::b.is_null(),
        P::BNull(false) => Item::b.is_not_null(),
        P::SNull(true) => Item::s.is_null(),
        P::SNull(false) => Item::s.is_not_null(),
        P::SEq(w) => Item::s.eq(*w),
        P::SLike(pat) => Item::s.like(pat.clone()),
        P::Flag(v) => Item::f.eq(*v),
        P::And(ps) => Cond::all_of(ps.iter().map(cond)),
        P::Or(ps) => Cond::any_of(ps.iter().map(cond)),
        P::Not(p) => !cond(p),
    }
}

async fn ids(c: Cond<Item>, db: &Db) -> Vec<i64> {
    let mut v: Vec<i64> = Item::query()
        .filter(c)
        .order(Item::id.asc())
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|r| *r.id.get())
        .collect();
    v.sort_unstable();
    v
}

async fn seed(db: &Db, dialect: Dialect) {
    let (pk, int, text, boolean) = match dialect {
        Dialect::Sqlite => (
            "INTEGER PRIMARY KEY AUTOINCREMENT",
            "INTEGER",
            "TEXT",
            "INTEGER",
        ),
        _ => ("bigserial PRIMARY KEY", "bigint", "text", "boolean"),
    };
    raw::execute("DROP TABLE IF EXISTS qg_items")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(&format!(
        "CREATE TABLE qg_items (id {pk}, a {int} NOT NULL, b {int}, s {text}, f {boolean} NOT NULL)"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..80 {
        let a = rng.below(10);
        let b = if rng.below(4) == 0 {
            "NULL".to_owned()
        } else {
            rng.below(10).to_string()
        };
        let s = if rng.below(4) == 0 {
            "NULL".to_owned()
        } else {
            format!("'{}'", WORDS[rng.below(8) as usize])
        };
        let f = match (dialect, rng.below(2) == 0) {
            (Dialect::Sqlite, t) => u8::from(t).to_string(),
            (_, t) => t.to_string(),
        };
        raw::execute(&format!(
            "INSERT INTO qg_items (a, b, s, f) VALUES ({a}, {b}, {s}, {f})"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
    }
}

/// One dialect's round: the invariants fail the test; the per-tree id lists come back for the
/// cross-dialect comparison.
async fn round(db: &Db, trees: usize, base: u64) -> Vec<(String, Vec<i64>, Vec<i64>)> {
    let all = ids(Cond::always(), db).await;
    let mut out = Vec::new();
    let mut rng = Rng(base);
    for n in 0..trees {
        let p = make(&mut rng, 4);
        let tag = format!("tree {n}: {p:?}");
        let got = ids(cond(&p), db).await;
        // count = len, exists = count > 0
        let count = Item::query().filter(cond(&p)).count().on(db).await.unwrap();
        assert_eq!(count as usize, got.len(), "count != len; {tag}");
        let exists = Item::query()
            .filter(cond(&p))
            .exists()
            .on(db)
            .await
            .unwrap();
        assert_eq!(exists, !got.is_empty(), "exists != count > 0; {tag}");
        // p, not p, p is null partition the table
        let np = ids(!cond(&p), db).await;
        let unk = ids(cond(&p).is_null(), db).await;
        let mut union: Vec<i64> = got.iter().chain(&np).chain(&unk).copied().collect();
        let total = union.len();
        union.sort_unstable();
        union.dedup();
        assert_eq!(union.len(), total, "p / not p / p is null overlap; {tag}");
        assert_eq!(
            union, all,
            "p / not p / p is null do not cover the table; {tag}"
        );
        // order stability and pages: order by a, then id (a total order)
        let q = || Item::query().filter(cond(&p));
        let asc: Vec<i64> = q()
            .order(Item::a.asc())
            .order(Item::id.asc())
            .all()
            .on(db)
            .await
            .unwrap()
            .iter()
            .map(|r| *r.id.get())
            .collect();
        let mut desc: Vec<i64> = q()
            .order(Item::a.desc())
            .order(Item::id.desc())
            .all()
            .on(db)
            .await
            .unwrap()
            .iter()
            .map(|r| *r.id.get())
            .collect();
        desc.reverse();
        assert_eq!(asc, desc, "reversed total order is not the reverse; {tag}");
        let size = rng.below(7) + 1;
        let mut paged = Vec::new();
        let mut offset = 0;
        loop {
            let page: Vec<i64> = q()
                .order(Item::a.asc())
                .order(Item::id.asc())
                .limit(size)
                .offset(offset)
                .all()
                .on(db)
                .await
                .unwrap()
                .iter()
                .map(|r| *r.id.get())
                .collect();
            if page.is_empty() {
                break;
            }
            offset += size;
            paged.extend(page);
        }
        assert_eq!(
            paged, asc,
            "pages of {size} do not concatenate to the whole; {tag}"
        );
        out.push((tag, got, asc));
    }
    out
}

fn trees() -> usize {
    std::env::var("QGEN_TREES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(600)
}
fn base() -> u64 {
    std::env::var("QGEN_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0x1234_5678_9ABC_DEF1)
}

#[tokio::test]
async fn random_queries_agree() {
    let sqlite = Db::connect("sqlite::memory:").await.unwrap();
    seed(&sqlite, Dialect::Sqlite).await;
    let lite = round(&sqlite, trees(), base()).await;
    eprintln!("qgen: sqlite ok, {} trees", lite.len());
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("qgen: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let pg = Db::connect(&url).await.unwrap();
    seed(&pg, Dialect::Postgres).await;
    let pgr = round(&pg, trees(), base()).await;
    eprintln!("qgen: postgres ok, {} trees", pgr.len());
    let mut mismatches = Vec::new();
    for (l, p) in lite.iter().zip(&pgr) {
        if l.1 != p.1 {
            mismatches.push(format!(
                "filter ids differ: {}\n  sqlite {:?}\n  pg     {:?}",
                l.0, l.1, p.1
            ));
        } else if l.2 != p.2 {
            mismatches.push(format!(
                "ordered ids differ: {}\n  sqlite {:?}\n  pg     {:?}",
                l.0, l.2, p.2
            ));
        }
    }
    raw::execute("DROP TABLE qg_items")
        .run()
        .on(&pg)
        .await
        .unwrap();
    assert!(
        mismatches.is_empty(),
        "{} cross-dialect mismatches:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

type Group = (i64, i64, Option<i64>, Option<i64>, Option<i64>);
type Round2 = (String, Vec<Group>, Vec<i64>, Vec<i64>);

/// Aggregates under a random filter, checked against the same rows read plainly (the
/// arithmetic is done here, on the loaded rows), plus `DISTINCT` and ordering on the nullable
/// columns (returned for the cross-dialect comparison: NULL placement is the dialect's).
async fn round2(db: &Db, trees: usize, base: u64) -> Vec<Round2> {
    let mut out = Vec::new();
    let mut rng = Rng(base ^ 0xA5A5_5A5A);
    for n in 0..trees {
        let p = make(&mut rng, 3);
        let tag = format!("agg tree {n}: {p:?}");
        let rows = Item::query().filter(cond(&p)).all().on(db).await.unwrap();
        let grouped: Vec<Group> = Item::query()
            .filter(cond(&p))
            .group(Item::a)
            .select((Item::a, count(), sum(Item::b), min(Item::b), max(Item::b)))
            .order(Item::a.asc())
            .all()
            .on(db)
            .await
            .unwrap()
            .into_iter()
            .map(
                |(a, c, s, lo, hi): (i64, i64, Option<i64>, Option<i64>, Option<i64>)| {
                    (a, c, s, lo, hi)
                },
            )
            .collect();
        let mut expect: Vec<Group> = Vec::new();
        let mut keys: Vec<i64> = rows.iter().map(|r| r.a).collect();
        keys.sort_unstable();
        keys.dedup();
        for a in keys {
            let bs: Vec<i64> = rows
                .iter()
                .filter(|r| r.a == a)
                .filter_map(|r| r.b)
                .collect();
            let c = rows.iter().filter(|r| r.a == a).count() as i64;
            expect.push((
                a,
                c,
                if bs.is_empty() {
                    None
                } else {
                    Some(bs.iter().sum())
                },
                bs.iter().copied().min(),
                bs.iter().copied().max(),
            ));
        }
        assert_eq!(
            grouped, expect,
            "grouped aggregates differ from the rows; {tag}"
        );
        let distinct: Vec<i64> = Item::query()
            .filter(cond(&p))
            .distinct()
            .order(Item::a.asc())
            .select(Item::a)
            .all()
            .on(db)
            .await
            .unwrap();
        let want: Vec<i64> = expect.iter().map(|g| g.0).collect();
        assert_eq!(
            distinct, want,
            "DISTINCT a differs from the group keys; {tag}"
        );
        let by_b: Vec<i64> = Item::query()
            .filter(cond(&p))
            .order(Item::b.asc().nulls_last())
            .order(Item::id.asc())
            .all()
            .on(db)
            .await
            .unwrap()
            .iter()
            .map(|r| *r.id.get())
            .collect();
        let by_s: Vec<i64> = Item::query()
            .filter(cond(&p))
            .order(Item::s.desc().nulls_first())
            .order(Item::id.asc())
            .all()
            .on(db)
            .await
            .unwrap()
            .iter()
            .map(|r| *r.id.get())
            .collect();
        out.push((tag, grouped, by_b, by_s));
    }
    out
}

#[tokio::test]
async fn random_aggregates_agree() {
    let sqlite = Db::connect("sqlite::memory:").await.unwrap();
    seed(&sqlite, Dialect::Sqlite).await;
    let lite = round2(&sqlite, trees(), base()).await;
    let Ok(url) = crate::common::pg_test_url() else {
        return;
    };
    let pg = Db::connect(&url).await.unwrap();
    seed(&pg, Dialect::Postgres).await;
    let pgr = round2(&pg, trees(), base()).await;
    let mut mismatches = Vec::new();
    for (l, p) in lite.iter().zip(&pgr) {
        if l.1 != p.1 {
            mismatches.push(format!(
                "groups differ: {}\n  sqlite {:?}\n  pg     {:?}",
                l.0, l.1, p.1
            ));
        } else if l.2 != p.2 {
            mismatches.push(format!(
                "order by b asc differs: {}\n  sqlite {:?}\n  pg     {:?}",
                l.0, l.2, p.2
            ));
        } else if l.3 != p.3 {
            mismatches.push(format!(
                "order by s desc differs: {}\n  sqlite {:?}\n  pg     {:?}",
                l.0, l.3, p.3
            ));
        }
    }
    raw::execute("DROP TABLE qg_items")
        .run()
        .on(&pg)
        .await
        .unwrap();
    assert!(
        mismatches.is_empty(),
        "{} cross-dialect mismatches (first 3):\n{}",
        mismatches.len(),
        mismatches
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

// ---- ActiveRecord leg: dump seeded trees plus loco's answers as JSON --------------------
// `tests/qgen/ar_check.rb` rebuilds every tree with ActiveRecord/Arel on the same rows (SQLite
// in memory, and Postgres when ORM_PG_URL is set) and `tests/qgen/ar_diff.py` compares the rows.

impl P {
    fn json(&self) -> String {
        let list = |v: &[i64]| {
            v.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let kids = |ps: &[Self]| ps.iter().map(Self::json).collect::<Vec<_>>().join(",");
        match self {
            Self::ACmp(o, v) => format!(r#"{{"t":"acmp","op":{o},"v":{v}}}"#),
            Self::BCmp(o, v) => format!(r#"{{"t":"bcmp","op":{o},"v":{v}}}"#),
            Self::AIn(v) => format!(r#"{{"t":"ain","v":[{}]}}"#, list(v)),
            Self::BIn(v) => format!(r#"{{"t":"bin","v":[{}]}}"#, list(v)),
            Self::ABetween(lo, hi) => format!(r#"{{"t":"abetween","lo":{lo},"hi":{hi}}}"#),
            Self::BNull(v) => format!(r#"{{"t":"bnull","v":{v}}}"#),
            Self::SNull(v) => format!(r#"{{"t":"snull","v":{v}}}"#),
            Self::SEq(w) => format!(r#"{{"t":"seq","v":"{w}"}}"#),
            Self::SLike(p) => format!(r#"{{"t":"slike","v":"{p}"}}"#),
            Self::Flag(v) => format!(r#"{{"t":"flag","v":{v}}}"#),
            Self::And(ps) => format!(r#"{{"t":"and","v":[{}]}}"#, kids(ps)),
            Self::Or(ps) => format!(r#"{{"t":"or","v":[{}]}}"#, kids(ps)),
            Self::Not(p) => format!(r#"{{"t":"not","v":{}}}"#, p.json()),
        }
    }
}

async fn answers(db: &Db, p: &P) -> String {
    let ord: Vec<i64> = Item::query()
        .filter(cond(p))
        .order(Item::a.asc())
        .order(Item::id.asc())
        .all()
        .on(db)
        .await
        .unwrap()
        .iter()
        .map(|r| *r.id.get())
        .collect();
    let list = |v: &[i64]| format!("{v:?}");
    let total = Item::query().filter(cond(p)).count().on(db).await.unwrap();
    let grouped: Vec<String> = Item::query()
        .filter(cond(p))
        .group(Item::a)
        .select((Item::a, count(), sum(Item::b), min(Item::b), max(Item::b)))
        .order(Item::a.asc())
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(
            |(a, c, s, lo, hi): (i64, i64, Option<i64>, Option<i64>, Option<i64>)| {
                let o = |v: Option<i64>| v.map_or_else(|| "null".to_owned(), |v| v.to_string());
                format!("[{a},{c},{},{},{}]", o(s), o(lo), o(hi))
            },
        )
        .collect();
    let by_b: Vec<i64> = Item::query()
        .filter(cond(p))
        .order(Item::b.asc().nulls_last())
        .order(Item::id.asc())
        .all()
        .on(db)
        .await
        .unwrap()
        .iter()
        .map(|r| *r.id.get())
        .collect();
    let by_s: Vec<i64> = Item::query()
        .filter(cond(p))
        .order(Item::s.desc().nulls_first())
        .order(Item::id.asc())
        .all()
        .on(db)
        .await
        .unwrap()
        .iter()
        .map(|r| *r.id.get())
        .collect();
    format!(
        r#"{{"ids":{},"not":{},"ord":{},"count":{total},"grouped":[{}],"b_nl":{},"s_nf":{}}}"#,
        list(&ids(cond(p), db).await),
        list(&ids(!cond(p), db).await),
        list(&ord),
        grouped.join(","),
        list(&by_b),
        list(&by_s)
    )
}

#[tokio::test]
#[ignore = "writes the file that tests/qgen/run.sh compares with Active Record; that script runs it"]
async fn dump_trees_for_activerecord() {
    let path = std::env::var("QGEN_DUMP").expect("QGEN_DUMP names the file to write");
    let sqlite = Db::connect("sqlite::memory:").await.unwrap();
    seed(&sqlite, Dialect::Sqlite).await;
    let pg = match crate::common::pg_test_url() {
        Ok(url) => {
            let db = Db::connect(&url).await.unwrap();
            seed(&db, Dialect::Postgres).await;
            Some(db)
        }
        Err(_) => None,
    };
    let rows: Vec<String> = Item::query()
        .order(Item::id.asc())
        .all()
        .on(&sqlite)
        .await
        .unwrap()
        .iter()
        .map(|r| {
            let b = r.b.map_or_else(|| "null".to_owned(), |v| v.to_string());
            let s =
                r.s.as_ref()
                    .map_or_else(|| "null".to_owned(), |v| format!("\"{v}\""));
            format!("[{},{},{b},{s},{}]", r.id.get(), r.a, r.f)
        })
        .collect();
    let mut rng = Rng(base());
    let mut out = Vec::new();
    for n in 0..trees() {
        let p = make(&mut rng, 4);
        // keep the rng stream in step with `round`, which draws a page size per tree
        let _ = rng.below(7);
        let pgj = match &pg {
            Some(db) => answers(db, &p).await,
            None => "null".to_owned(),
        };
        out.push(format!(
            r#"{{"n":{n},"p":{},"sqlite":{},"pg":{pgj}}}"#,
            p.json(),
            answers(&sqlite, &p).await
        ));
    }
    if let Some(db) = &pg {
        raw::execute("DROP TABLE qg_items")
            .run()
            .on(db)
            .await
            .unwrap();
    }
    std::fs::write(
        path,
        format!(
            r#"{{"rows":[{}],"trees":[{}]}}"#,
            rows.join(","),
            out.join(",\n")
        ),
    )
    .unwrap();
}
