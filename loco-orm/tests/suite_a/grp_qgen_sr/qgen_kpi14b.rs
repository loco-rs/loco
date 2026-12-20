//! KPI 14, second generator (D1402): random relation reads over a parent and a child table,
//! checked against a plain-Rust oracle on the loaded rows and across dialects (SQLite vs
//! PostgreSQL when `ORM_PG_URL` is set). Per tree: `IN` / `NOT IN` / `EXISTS` subqueries and
//! `any` over a relation, `includes` (preload) and `eager_load` trees, `distinct` + `count`,
//! and `pluck` / `pick` shaped reads. `QGEN_TREES` (default 600) and `QGEN_SEED` set the round;
//! run it with `--test-threads=1`: the tests share the Postgres tables.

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
use loco_orm::sql::{count_distinct, exists};
use loco_orm::Dialect;

#[model(table_name = "qgb_parents")]
#[has_many(kids: Kid)]
pub struct Parent {
    pub id: Id<Parent>,
    pub a: i64,
    pub s: Option<String>,
}

#[model(table_name = "qgb_kids")]
#[belongs_to(parent: Parent)]
pub struct Kid {
    pub id: Id<Kid>,
    pub parent_id: Id<Parent>,
    pub a: i64,
    pub b: Option<i64>,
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

/// A random predicate over a kid, kept as data so the oracle can evaluate it on loaded rows.
#[derive(Clone, Debug)]
enum K {
    ACmp(u8, i64),
    BCmp(u8, i64),
    BNull(bool),
    Flag(bool),
    And(Vec<Self>),
    Or(Vec<Self>),
    Not(Box<Self>),
}

fn make(rng: &mut Rng, depth: u32) -> K {
    if depth == 0 || rng.below(3) == 0 {
        return match rng.below(4) {
            0 => K::ACmp(rng.below(6) as u8, rng.below(12) as i64 - 1),
            1 => K::BCmp(rng.below(6) as u8, rng.below(12) as i64 - 1),
            2 => K::BNull(rng.below(2) == 0),
            _ => K::Flag(rng.below(2) == 0),
        };
    }
    match rng.below(3) {
        0 => K::And(
            (0..=rng.below(2) + 1)
                .map(|_| make(rng, depth - 1))
                .collect(),
        ),
        1 => K::Or(
            (0..=rng.below(2) + 1)
                .map(|_| make(rng, depth - 1))
                .collect(),
        ),
        _ => K::Not(Box::new(make(rng, depth - 1))),
    }
}

fn cond(k: &K) -> Cond<Kid> {
    match k {
        K::ACmp(op, v) => match op {
            0 => Kid::a.eq(*v),
            1 => Kid::a.ne(*v),
            2 => Kid::a.gt(*v),
            3 => Kid::a.ge(*v),
            4 => Kid::a.lt(*v),
            _ => Kid::a.le(*v),
        },
        K::BCmp(op, v) => match op {
            0 => Kid::b.eq(*v),
            1 => Kid::b.ne(*v),
            2 => Kid::b.gt(*v),
            3 => Kid::b.ge(*v),
            4 => Kid::b.lt(*v),
            _ => Kid::b.le(*v),
        },
        K::BNull(true) => Kid::b.is_null(),
        K::BNull(false) => Kid::b.is_not_null(),
        K::Flag(v) => Kid::f.eq(*v),
        K::And(ks) => Cond::all_of(ks.iter().map(cond)),
        K::Or(ks) => Cond::any_of(ks.iter().map(cond)),
        K::Not(k) => !cond(k),
    }
}

const fn cmp(op: u8, l: i64, r: i64) -> bool {
    match op {
        0 => l == r,
        1 => l != r,
        2 => l > r,
        3 => l >= r,
        4 => l < r,
        _ => l <= r,
    }
}

/// Three-valued evaluation: `None` is SQL's unknown.
fn truth(k: &K, kid: &(i64, i64, i64, Option<i64>, bool)) -> Option<bool> {
    match k {
        K::ACmp(op, v) => Some(cmp(*op, kid.2, *v)),
        K::BCmp(op, v) => kid.3.map(|b| cmp(*op, b, *v)),
        K::BNull(want) => Some(kid.3.is_none() == *want),
        K::Flag(v) => Some(kid.4 == *v),
        K::And(ks) => {
            let mut out = Some(true);
            for k in ks {
                match truth(k, kid) {
                    Some(false) => return Some(false),
                    None => out = None,
                    Some(true) => {}
                }
            }
            out
        }
        K::Or(ks) => {
            let mut out = Some(false);
            for k in ks {
                match truth(k, kid) {
                    Some(true) => return Some(true),
                    None => out = None,
                    Some(false) => {}
                }
            }
            out
        }
        K::Not(k) => truth(k, kid).map(|t| !t),
    }
}

/// id, parent id, a, b, f
type KidRow = (i64, i64, i64, Option<i64>, bool);

async fn seed(db: &Db, dialect: Dialect) -> (Vec<(i64, i64)>, Vec<KidRow>) {
    let (pk, int, text, boolean) = match dialect {
        Dialect::Sqlite => (
            "INTEGER PRIMARY KEY AUTOINCREMENT",
            "INTEGER",
            "TEXT",
            "INTEGER",
        ),
        _ => ("bigserial PRIMARY KEY", "bigint", "text", "boolean"),
    };
    for t in ["qgb_kids", "qgb_parents"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
    raw::execute(&format!(
        "CREATE TABLE qgb_parents (id {pk}, a {int} NOT NULL, s {text})"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    raw::execute(&format!(
        "CREATE TABLE qgb_kids (id {pk}, parent_id {int} NOT NULL, a {int} NOT NULL, b {int}, f {boolean} NOT NULL)"
    ))
    .run().on(db)
    .await
    .unwrap();
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    let mut parents = Vec::new();
    for i in 1..=14 {
        let a = rng.below(10) as i64;
        parents.push((i, a));
        raw::execute(&format!(
            "INSERT INTO qgb_parents (a, s) VALUES ({a}, NULL)"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
    }
    let mut kids = Vec::new();
    for i in 1..=70_i64 {
        // parents 13 and 14 stay childless
        let parent = 1 + rng.below(12) as i64;
        let a = rng.below(10) as i64;
        let b = (rng.below(4) != 0).then(|| rng.below(10) as i64);
        let f = rng.below(2) == 0;
        kids.push((i, parent, a, b, f));
        let bs = b.map_or_else(|| "NULL".to_owned(), |v| v.to_string());
        let fs = match dialect {
            Dialect::Sqlite => u8::from(f).to_string(),
            _ => f.to_string(),
        };
        raw::execute(&format!(
            "INSERT INTO qgb_kids (parent_id, a, b, f) VALUES ({parent}, {a}, {bs}, {fs})"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
    }
    (parents, kids)
}

fn sorted(mut v: Vec<i64>) -> Vec<i64> {
    v.sort_unstable();
    v
}

async fn parent_ids(c: Cond<Parent>, db: &Db) -> Vec<i64> {
    sorted(
        Parent::query()
            .filter(c)
            .all()
            .on(db)
            .await
            .unwrap()
            .iter()
            .map(|p| *p.id.get())
            .collect(),
    )
}

#[allow(
    clippy::format_push_string,
    reason = "test-only string building; fmt::Write would add an import for no gain"
)]
async fn round(db: &Db, dialect: Dialect, trees: usize, base: u64) -> Vec<(String, String)> {
    let (parents, kids) = seed(db, dialect).await;
    let mut rng = Rng(base ^ 0x5EED_0B0B);
    let mut out = Vec::new();
    for n in 0..trees {
        let k = make(&mut rng, 3);
        let tag = format!("tree {n}: {k:?}");
        let hit: Vec<&KidRow> = kids.iter().filter(|r| truth(&k, r) == Some(true)).collect();
        let want_parents = sorted(
            parents
                .iter()
                .map(|p| p.0)
                .filter(|id| hit.iter().any(|r| r.1 == *id))
                .collect(),
        );
        let mut digest = format!("{want_parents:?}");

        // IN (SELECT parent_id ..), EXISTS (correlated), relation.any(..)
        let sub = || Kid::query().filter(cond(&k));
        let got = parent_ids(Parent::id.in_query(sub().select(Kid::parent_id)), db).await;
        assert_eq!(got, want_parents, "IN subquery; {tag}");
        let corr = Kid::query()
            .correlate::<Parent>()
            .filter(Kid::parent_id.eq(Parent::id) & cond(&k));
        let got = parent_ids(exists(corr), db).await;
        assert_eq!(got, want_parents, "correlated EXISTS; {tag}");
        let got = parent_ids(Parent::kids.any(cond(&k)), db).await;
        assert_eq!(got, want_parents, "relation any; {tag}");
        let got_not = parent_ids(Parent::id.not_in_query(sub().select(Kid::parent_id)), db).await;
        let want_not: Vec<i64> = parents
            .iter()
            .map(|p| p.0)
            .filter(|id| !want_parents.contains(id))
            .collect();
        assert_eq!(got_not, want_not, "NOT IN subquery; {tag}");

        // IN / NOT IN over a nullable column: NOT IN is empty once the set holds a NULL
        let set: Vec<Option<i64>> = hit.iter().map(|r| r.3).collect();
        let want_in = sorted(
            parents
                .iter()
                .filter(|p| set.contains(&Some(p.1)))
                .map(|p| p.0)
                .collect(),
        );
        let got = parent_ids(Parent::a.in_query(sub().select(Kid::b)), db).await;
        assert_eq!(got, want_in, "IN over nullable b; {tag}");
        let want_nin = if set.contains(&None) {
            Vec::new()
        } else {
            sorted(
                parents
                    .iter()
                    .filter(|p| !set.contains(&Some(p.1)))
                    .map(|p| p.0)
                    .collect(),
            )
        };
        let got = parent_ids(Parent::a.not_in_query(sub().select(Kid::b)), db).await;
        assert_eq!(got, want_nin, "NOT IN over nullable b; {tag}");
        digest += &format!("|{want_in:?}|{want_nin:?}");

        // distinct + count
        let mut distinct_a: Vec<i64> = hit.iter().map(|r| r.2).collect();
        distinct_a.sort_unstable();
        distinct_a.dedup();
        let got: Vec<i64> = sub()
            .distinct()
            .order(Kid::a.asc())
            .select(Kid::a)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(got, distinct_a, "DISTINCT a; {tag}");
        let got = sub().distinct().count().on(db).await.unwrap();
        assert_eq!(got as usize, hit.len(), "distinct.count; {tag}");
        let got: Vec<i64> = sub()
            .select(count_distinct(Kid::a))
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            got,
            vec![distinct_a.len() as i64],
            "COUNT(DISTINCT a); {tag}"
        );
        let mut distinct_b: Vec<Option<i64>> = hit.iter().map(|r| r.3).collect();
        distinct_b.sort_unstable();
        distinct_b.dedup();
        let got: Vec<i64> = sub()
            .select(count_distinct(Kid::b))
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            got,
            vec![distinct_b.iter().flatten().count() as i64],
            "COUNT(DISTINCT b) skips NULL; {tag}"
        );
        digest += &format!("|{distinct_a:?}");

        // pluck / pick
        let want_b: Vec<Option<i64>> = hit.iter().map(|r| r.3).collect();
        let got: Vec<Option<i64>> = sub()
            .order(Kid::id.asc())
            .select(Kid::b)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(got, want_b, "pluck b; {tag}");
        let got: Option<Option<i64>> = sub()
            .order(Kid::id.asc())
            .select(Kid::b)
            .first()
            .on(db)
            .await
            .unwrap();
        assert_eq!(got, want_b.first().copied(), "pick b; {tag}");
        let got: Vec<(loco_orm::Id<Kid>, Option<i64>)> = sub()
            .order(Kid::id.asc())
            .select((Kid::id, Kid::b))
            .all()
            .on(db)
            .await
            .unwrap();
        let want: Vec<(loco_orm::Id<Kid>, Option<i64>)> =
            hit.iter().map(|r| (r.0.into(), r.3)).collect();
        assert_eq!(got, want, "pluck (id, b); {tag}");
        digest += &format!("|{want_b:?}");

        // includes: preload and eager_load of the kids of the parents with a matching kid
        let by_preload = Parent::query()
            .filter(Parent::kids.any(cond(&k)))
            .includes(Parent::kids.order(Kid::id))
            .order(Parent::id)
            .all()
            .on(db)
            .await
            .unwrap();
        let by_join = Parent::query()
            .filter(Parent::kids.any(cond(&k)))
            .eager_load(Parent::kids)
            .order(Parent::id)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            by_preload.len(),
            want_parents.len(),
            "preload parents; {tag}"
        );
        assert_eq!(
            by_join.len(),
            want_parents.len(),
            "eager_load parents; {tag}"
        );
        for (i, id) in want_parents.iter().enumerate() {
            let want_kids: Vec<i64> = kids.iter().filter(|r| r.1 == *id).map(|r| r.0).collect();
            let pre: Vec<i64> = by_preload[i].kids().iter().map(|r| *r.id.get()).collect();
            let joined = sorted(by_join[i].kids().iter().map(|r| *r.id.get()).collect());
            assert_eq!(pre, want_kids, "preloaded kids of {id}; {tag}");
            assert_eq!(joined, want_kids, "eager_loaded kids of {id}; {tag}");
        }
        out.push((tag, digest));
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
async fn random_relation_reads_agree() {
    let sqlite = Db::connect("sqlite::memory:").await.unwrap();
    let lite = round(&sqlite, Dialect::Sqlite, trees(), base()).await;
    eprintln!("qgen-b: sqlite ok, {} trees", lite.len());
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("qgen-b: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let pg = Db::connect(&url).await.unwrap();
    let pgr = round(&pg, Dialect::Postgres, trees(), base()).await;
    eprintln!("qgen-b: postgres ok, {} trees", pgr.len());
    for t in ["qgb_kids", "qgb_parents"] {
        raw::execute(&format!("DROP TABLE {t}"))
            .run()
            .on(&pg)
            .await
            .unwrap();
    }
    let bad: Vec<String> = lite
        .iter()
        .zip(&pgr)
        .filter(|(l, p)| l.1 != p.1)
        .map(|(l, p)| format!("{}\n  sqlite {}\n  pg     {}", l.0, l.1, p.1))
        .collect();
    assert!(
        bad.is_empty(),
        "{} mismatches:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
