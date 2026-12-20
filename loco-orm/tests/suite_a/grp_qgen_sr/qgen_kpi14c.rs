//! KPI 14, third generator (D1403): random bulk writes applied to identical SQLite and
//! PostgreSQL databases (the latter when `ORM_PG_URL` is set). Each op is `update_all` (value,
//! expression, `IN` subquery and joined forms), `delete_all` (plain, subquery, joined),
//! `insert_all` (plain and `on_conflict_ignore`), `upsert_all` (every `on_conflict` variant),
//! `counters(..).add`, or `touch_all`. After every op the returned count and a digest of the
//! whole table (ordered by `code`; surrogate ids are left out, sequences may skip) must agree.
//! `QGEN_OPS` (default 600) and `QGEN_SEED` set the round; run with `--test-threads=1`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use chrono::NaiveDateTime;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::joined;
use loco_orm::{excluded, Dialect};

#[model(table_name = "qgc_owners")]
#[has_many(items: Item)]
pub struct Owner {
    pub id: Id<Owner>,
    pub a: i64,
}

#[model(table_name = "qgc_items")]
#[belongs_to(owner: Owner)]
pub struct Item {
    pub id: Id<Item>,
    pub owner_id: Id<Owner>,
    pub code: String,
    pub v: Option<i64>,
    pub hits: i64,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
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

fn cond(rng: &mut Rng, depth: u32) -> Cond<Item> {
    if depth == 0 || rng.below(3) == 0 {
        let n = rng.below(12) as i64 - 1;
        return match rng.below(7) {
            0 => Item::hits.lt(n),
            1 => Item::hits.ge(n),
            2 => Item::v.eq(n),
            3 => Item::v.is_null(),
            4 => Item::v.gt(n),
            5 => Item::owner_id.le(Id::<Owner>::new(1 + n.max(0) % 6)),
            _ => Item::code.like(format!("c{}%", rng.below(10))),
        };
    }
    match rng.below(3) {
        0 => cond(rng, depth - 1) & cond(rng, depth - 1),
        1 => cond(rng, depth - 1) | cond(rng, depth - 1),
        _ => !cond(rng, depth - 1),
    }
}

fn owner_sub(rng: &mut Rng) -> Query<Owner> {
    let k = rng.below(8) as i64;
    match rng.below(3) {
        0 => Owner::filter(Owner::a.lt(k)),
        1 => Owner::filter(Owner::a.ge(k)),
        _ => Owner::filter(Owner::items.any(Item::hits.gt(k))),
    }
}

fn code(rng: &mut Rng) -> String {
    format!("c{}{}", rng.below(10), rng.below(6))
}

fn fresh(rng: &mut Rng) -> loco_orm::Build<Item> {
    let c = code(rng);
    fresh_coded(rng, c)
}

fn fresh_coded(rng: &mut Rng, c: String) -> loco_orm::Build<Item> {
    let v = (rng.below(3) != 0).then(|| rng.below(9) as i64);
    Item::new()
        .set(Item::owner_id, Id::<Owner>::new(1 + rng.below(6) as i64))
        .set(Item::code, c)
        .set(Item::v, v)
        .set(Item::hits, rng.below(9) as i64)
}

#[allow(
    clippy::format_push_string,
    reason = "test-only string building; fmt::Write would add an import for no gain"
)]
async fn digest(db: &Db) -> String {
    let rows = Item::query()
        .order(Item::code.asc())
        .all()
        .on(db)
        .await
        .unwrap();
    let mut s = String::new();
    for r in rows {
        s += &format!(
            "{}|{}|{:?}|{}|{}|{};",
            r.code,
            r.owner_id.get(),
            r.v,
            r.hits,
            r.created_at.is_some(),
            r.updated_at.is_some()
        );
    }
    s
}

async fn setup(db: &Db, dialect: Dialect) {
    let (pk, int, ts) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER", "TEXT"),
        _ => ("bigserial PRIMARY KEY", "bigint", "timestamp"),
    };
    for t in ["qgc_items", "qgc_owners"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
    raw::execute(&format!(
        "CREATE TABLE qgc_owners (id {pk}, a {int} NOT NULL)"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    raw::execute(&format!(
        "CREATE TABLE qgc_items (id {pk}, owner_id {int} NOT NULL, code TEXT NOT NULL UNIQUE, \
         v {int}, hits {int} NOT NULL, created_at {ts}, updated_at {ts})"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    for a in [0, 1, 2, 3, 5, 7] {
        raw::execute(&format!("INSERT INTO qgc_owners (a) VALUES ({a})"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

fn show<T: std::fmt::Debug>(r: Result<T>) -> String {
    match r {
        Ok(v) => format!("{v:?}"),
        Err(e) => {
            if std::env::var("QGEN_LOG").is_ok() {
                eprintln!("ERR {e}");
            }
            "err".to_owned()
        }
    }
}

async fn round(db: &Db, dialect: Dialect, ops: usize, base: u64) -> Vec<(String, String)> {
    setup(db, dialect).await;
    let mut rng = Rng(base ^ 0xC0DE_0B0B);
    let mut out = Vec::new();
    for n in 0..ops {
        let kind = if n < 6 { 0 } else { rng.below(17) };
        let (tag, res): (String, String) = match kind {
            0 | 1 => {
                // plain insert, mostly clean batches; may violate `code` uniqueness
                let rows: Vec<_> = (0..=rng.below(4)).map(|_| fresh(&mut rng)).collect();
                let ignore = kind == 1 || n < 6;
                let tag = format!("insert_many ignore={ignore} {} rows", rows.len());
                let r = db
                    .transaction(async |tx| {
                        if ignore {
                            Item::insert_all(rows)
                                .on_conflict_ignore()
                                .run()
                                .on(tx)
                                .await
                        } else {
                            Item::insert_all(rows).run().on(tx).await
                        }
                    })
                    .await;
                (tag, show(r))
            }
            2 => {
                let (a, b) = (rng.below(9) as i64, rng.below(9) as i64);
                let c = cond(&mut rng, 2);
                let r = Item::filter(c)
                    .change()
                    .set(Item::v, Some(a))
                    .set(Item::hits, b)
                    .update_all()
                    .on(db)
                    .await;
                (format!("update v={a} hits={b}"), show(r))
            }
            3 => {
                let a = rng.below(5) as i64;
                let c = cond(&mut rng, 2);
                let r = Item::filter(c)
                    .change()
                    .set(Item::hits, Item::hits + a)
                    .set(Item::v, Item::v + a)
                    .update_all()
                    .on(db)
                    .await;
                (format!("update hits+{a}"), show(r))
            }
            4 => {
                let c = cond(&mut rng, 2);
                let r = Item::filter(c)
                    .change()
                    .set(Item::v, None::<i64>)
                    .update_all()
                    .on(db)
                    .await;
                ("update v=null".into(), show(r))
            }
            5 => {
                let sub = owner_sub(&mut rng).select(Owner::id);
                let a = rng.below(9) as i64;
                let r = Item::filter(Item::owner_id.in_query(sub))
                    .change()
                    .set(Item::hits, a)
                    .update_all()
                    .on(db)
                    .await;
                (format!("update in_query hits={a}"), show(r))
            }
            6 => {
                let k = rng.below(8) as i64;
                let r = Item::query()
                    .joins(Item::owner)
                    .filter(Owner::a.lt(k))
                    .change()
                    .set(Item::hits, joined::<Item, _>(Owner::a))
                    .update_all()
                    .on(db)
                    .await;
                (format!("update joined a<{k}"), show(r))
            }
            7 => {
                let c = cond(&mut rng, 2);
                let r = Item::filter(c).delete_all().on(db).await;
                ("delete_all cond".into(), show(r))
            }
            8 => {
                let sub = owner_sub(&mut rng).select(Owner::id);
                let c = cond(&mut rng, 1);
                let r = Item::filter(Item::owner_id.in_query(sub) & c)
                    .delete_all()
                    .on(db)
                    .await;
                ("delete_all in_query".into(), show(r))
            }
            9 => {
                let k = rng.below(8) as i64;
                let r = Item::query()
                    .joins(Item::owner)
                    .filter(Owner::a.eq(k) & Item::hits.ge(rng.below(5) as i64))
                    .delete_all()
                    .on(db)
                    .await;
                (format!("delete_all joined a={k}"), show(r))
            }
            10 | 11 => {
                let mut seen = std::collections::HashSet::new();
                let mut rows = Vec::new();
                for _ in 0..=rng.below(4) {
                    let c = code(&mut rng);
                    if seen.insert(c.clone()) {
                        rows.push(fresh_coded(&mut rng, c));
                    }
                }
                let up = Item::upsert_all(rows).on_conflict(Item::code);
                let variant = rng.below(6);
                let r = match variant {
                    0 => up.update_all_columns().run().on(db).await,
                    1 => up.update(Item::v).run().on(db).await,
                    2 => {
                        up.set(Item::hits, Item::hits + excluded(Item::hits))
                            .run()
                            .on(db)
                            .await
                    }
                    3 => {
                        up.set(Item::v, None::<i64>)
                            .set(Item::hits, excluded(Item::hits))
                            .run()
                            .on(db)
                            .await
                    }
                    4 => {
                        up.update_all_columns()
                            .filter(Item::hits.lt(5) & excluded(Item::hits).ge(2))
                            .run()
                            .on(db)
                            .await
                    }
                    _ => up.ignore().run().on(db).await,
                };
                (format!("upsert_many variant {variant}"), show(r))
            }
            12 | 13 => {
                let a = 1 + rng.below(4) as i64;
                let c = cond(&mut rng, 1);
                let ids: Vec<Id<Item>> = Item::filter(c)
                    .order(Item::code.asc())
                    .limit(3)
                    .all()
                    .on(db)
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|r| r.id)
                    .collect();
                let r = Item::counters(ids).add(Item::hits, a).update().on(db).await;
                (format!("counters add {a}"), show(r))
            }
            14 => {
                let c = cond(&mut rng, 2);
                let r = Item::filter(c).change().touch_all(None).on(db).await;
                ("touch_all".into(), show(r))
            }
            _ => {
                let c = cond(&mut rng, 2);
                let a = rng.below(9) as i64;
                let r = Item::filter(c)
                    .batch_size(2)
                    .in_batches()
                    .update_all(|c| c.set(Item::hits, a))
                    .on(db)
                    .await;
                (format!("in_batches update hits={a}"), show(r))
            }
        };
        out.push((
            format!("op {n}: {tag} -> {res}"),
            format!("{res} || {}", digest(db).await),
        ));
    }
    out
}

fn ops() -> usize {
    std::env::var("QGEN_OPS")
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
async fn random_bulk_writes_agree() {
    let sqlite = Db::connect("sqlite::memory:").await.unwrap();
    let lite = Box::pin(round(&sqlite, Dialect::Sqlite, ops(), base())).await;
    eprintln!("qgen-c: sqlite ok, {} ops", lite.len());
    if std::env::var("QGEN_LOG").is_ok() {
        for l in &lite {
            eprintln!("{}", l.0);
        }
    }
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("qgen-c: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let pg = Db::connect(&url).await.unwrap();
    let pgr = Box::pin(round(&pg, Dialect::Postgres, ops(), base())).await;
    for t in ["qgc_items", "qgc_owners"] {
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
        .take(8)
        .collect();
    assert!(bad.is_empty(), "mismatches:\n{}", bad.join("\n"));
}
