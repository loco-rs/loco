//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::excluded;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Member, Team};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

pub const ALL: &[(&str, Step)] = &[
    ("B01", |db| Box::pin(wrap(b01(db), db))),
    ("B02", |db| Box::pin(wrap(b02(db), db))),
    ("B03", |db| Box::pin(wrap(b03(db), db))),
    ("B04", |db| Box::pin(wrap(b04(db), db))),
    ("B05", |db| Box::pin(wrap(b05(db), db))),
    ("B06", |db| Box::pin(wrap(b06(db), db))),
    ("B07", |db| Box::pin(wrap(b07(db), db))),
    ("B08", |db| Box::pin(wrap(b08(db), db))),
    ("B09", |db| Box::pin(wrap(b09(db), db))),
    ("B10", |db| Box::pin(wrap(b10(db), db))),
    ("B11", |db| Box::pin(wrap(b11(db), db))),
    ("B12", |db| Box::pin(wrap(b12(db), db))),
    ("B13", |db| Box::pin(wrap(b13(db), db))),
    ("B14", |db| Box::pin(wrap(b14(db), db))),
    ("B15", |db| Box::pin(wrap(b15(db), db))),
    ("B16", |db| Box::pin(wrap(b16(db), db))),
    ("B17", |db| Box::pin(wrap(b17(db), db))),
    ("B18", |db| Box::pin(wrap(b18(db), db))),
    ("B19", |db| Box::pin(wrap(b19(db), db))),
];

fn now() -> Timestamp {
    chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS, 0).unwrap()
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S.%6fZ").to_string()
}

fn at(day: &str) -> Timestamp {
    chrono::NaiveDateTime::parse_from_str(&format!("{day} 00:00:00"), "%Y-%m-%d %H:%M:%S")
        .unwrap()
        .and_utc()
}

fn team(n: i64) -> Id<Team> {
    Id::new(n)
}

fn row(m: &Member) -> Value {
    json!([*m.id.get(), m.email, m.score, m.visits, m.active])
}

async fn rows(db: &Db, filter: Cond<Member>) -> Value {
    let all = Member::filter(filter)
        .order(Member::id)
        .all(db)
        .await
        .unwrap();
    json!(all.iter().map(row).collect::<Vec<_>>())
}

async fn all_rows(db: &Db) -> Value {
    let all = Member::query().order(Member::id).all(db).await.unwrap();
    json!(all.iter().map(row).collect::<Vec<_>>())
}

/// A step's value plus the rows whose `updated_at` it moved (see `settle`).
async fn wrap(step: impl Future<Output = Value>, db: &Db) -> Value {
    let value = step.await;
    json!({"result": value, "touched": settle(db).await})
}

/// Rows whose `updated_at` moved off the seed stamp, then the stamp put back, so the later steps
/// start from the same table (and the corpus dump never holds a database-clock value).
async fn settle(db: &Db) -> i64 {
    let seed = at("2026-02-01");
    let moved = Member::filter(Member::updated_at.ne(seed))
        .count(db)
        .await
        .unwrap();
    Member::filter(Member::updated_at.ne(seed))
        .change()
        .set(Member::updated_at, seed)
        .update_all(db)
        .await
        .unwrap();
    i64::try_from(moved).unwrap()
}

macro_rules! new_member {
    ($team:expr, $email:expr, $name:expr, $score:expr) => {
        Member::new()
            .set(Member::team_id, team($team))
            .set(Member::email, $email)
            .set(Member::name, $name)
            .set(Member::score, $score)
            .set(Member::visits, 0)
            .set(Member::active, true)
    };
}

/// B01 `insert_all` of three rows answers their ids; the managed timestamps are stamped (by the
/// database clock in ActiveRecord, by the connection's clock here, so only "stamped" is compared).
async fn b01(db: &Db) -> Value {
    let keys = Member::insert_all([
        new_member!(1, "j@x.io", "jo", 1),
        new_member!(1, "k@x.io", "kim", 2),
        new_member!(2, "l@x.io", "lee", 3),
    ])
    .returning_keys(db)
    .await
    .unwrap();
    let ids: Vec<i64> = keys.iter().map(|k| *k.get()).collect();
    let made = Member::filter(Member::id.in_list(keys.clone()))
        .order(Member::id)
        .all(db)
        .await
        .unwrap();
    let seed = at("2026-02-01");
    let stamped = made
        .iter()
        .all(|m| m.created_at > seed && m.created_at == m.updated_at);
    Member::filter(Member::id.in_list(keys))
        .change()
        .set(Member::created_at, seed)
        .update_all(db)
        .await
        .unwrap();
    json!({"ids": ids, "stamped": stamped})
}

/// B02 `insert_all(record_timestamps: false)` with the timestamps given: they are kept as given.
async fn b02(db: &Db) -> Value {
    let n = Member::insert_all([new_member!(3, "m@x.io", "max", 4)
        .set(Member::created_at, at("2026-01-15"))
        .set(Member::updated_at, at("2026-01-16"))])
    .record_timestamps(false)
    .run(db)
    .await
    .unwrap();
    let m = Member::filter(Member::email.eq("m@x.io"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"inserted": n, "created": ts(m.created_at), "updated": ts(m.updated_at)})
}

/// B03 `insert_all` skips a duplicate unique key (`ON CONFLICT DO NOTHING`) and answers only the
/// rows it inserted.
async fn b03(db: &Db) -> Value {
    let before = Member::query().count(db).await.unwrap();
    let keys = Member::insert_all([
        new_member!(1, "a@x.io", "dup", 99),
        new_member!(1, "n@x.io", "nat", 5),
    ])
    .on_conflict_ignore()
    .returning_keys(db)
    .await
    .unwrap();
    let after = Member::query().count(db).await.unwrap();
    let a = Member::filter(Member::email.eq("a@x.io"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"returned": keys.len(), "added": after - before, "ann_score": a.score})
}

/// B04 `insert_all!` with a duplicate raises and writes nothing.
async fn b04(db: &Db) -> Value {
    let before = Member::query().count(db).await.unwrap();
    let r = Member::insert_all([
        new_member!(1, "o@x.io", "oz", 6),
        new_member!(1, "b@x.io", "dup", 99),
    ])
    .run(db)
    .await;
    let after = Member::query().count(db).await.unwrap();
    json!({"error": r.err().map(|e| e.label().to_string()), "added": after - before})
}

/// B05 `upsert_all(unique_by: :email)` updating every column: answers the rows, new ones included.
async fn b05(db: &Db) -> Value {
    let rows_back = Member::upsert_all([
        new_member!(1, "a@x.io", "ann2", 11),
        new_member!(1, "p@x.io", "pat", 7),
    ])
    .on_conflict(Member::email)
    .update_all_columns()
    .returning(db)
    .await
    .unwrap();
    json!(rows_back
        .iter()
        .map(|m| json!([m.email, m.name, m.score]))
        .collect::<Vec<_>>())
}

/// B06 `upsert_all(unique_by: :email, update_only: [:score])`: only the score of an existing row
/// moves; the name stays.
async fn b06(db: &Db) -> Value {
    Member::upsert_all([new_member!(1, "b@x.io", "bob2", 21)])
        .on_conflict(Member::email)
        .update((Member::score,))
        .run(db)
        .await
        .unwrap();
    let b = Member::filter(Member::email.eq("b@x.io"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!([b.name, b.score, b.updated_at > at("2026-02-01")])
}

/// B07 `upsert_all(on_duplicate: Arel.sql("score = members.score + excluded.score"))`.
async fn b07(db: &Db) -> Value {
    Member::upsert_all([
        new_member!(2, "d@x.io", "di", 5),
        new_member!(2, "e@x.io", "ed", 6),
    ])
    .on_conflict(Member::email)
    .set(Member::score, Member::score + excluded(Member::score))
    .run(db)
    .await
    .unwrap();
    rows(db, Member::email.in_list(["d@x.io", "e@x.io"])).await
}

/// B08 `update_all` by hash: the rows affected; `updated_at` is not touched.
async fn b08(db: &Db) -> Value {
    let n = Member::filter(Member::team_id.eq(team(3)))
        .change()
        .set(Member::score, 1)
        .update_all(db)
        .await
        .unwrap();
    json!({"updated": n, "rows": rows(db, Member::team_id.eq(team(3))).await})
}

/// B09 `update_all` with no matching row answers 0; `delete_all` likewise.
async fn b09(db: &Db) -> Value {
    let u = Member::filter(Member::score.gt(10_000))
        .change()
        .set(Member::score, 0)
        .update_all(db)
        .await
        .unwrap();
    let d = Member::filter(Member::score.gt(10_000))
        .delete_all(db)
        .await
        .unwrap();
    json!({"updated": u, "deleted": d})
}

/// B10 `update_all` over a join (`joins(:team).where(teams: {name: "red"})`): Rails' subquery form.
async fn b10(db: &Db) -> Value {
    let n = Member::query()
        .join_on::<Team, _, _>(Team::id.eq(Member::team_id))
        .filter(Team::name.eq("red"))
        .change()
        .set(Member::score, 0)
        .update_all(db)
        .await
        .unwrap();
    json!({"updated": n, "rows": rows(db, Member::team_id.eq(team(1))).await})
}

/// B11 `update_all` with `order` and `limit`: the first two rows by id.
async fn b11(db: &Db) -> Value {
    let n = Member::query()
        .order(Member::id)
        .limit(2)
        .change()
        .set(Member::active, false)
        .update_all(db)
        .await
        .unwrap();
    json!({"updated": n, "active": Member::filter(Member::active.eq(false)).count(db).await.unwrap()})
}

/// B12 `delete_all` over a join.
async fn b12(db: &Db) -> Value {
    let n = Member::query()
        .join_on::<Team, _, _>(Team::id.eq(Member::team_id))
        .filter(Team::name.eq("green"))
        .delete_all(db)
        .await
        .unwrap();
    json!({"deleted": n, "left": Member::query().count(db).await.unwrap()})
}

/// B13 `delete_all` with `order` and `limit`: the newest two by id.
async fn b13(db: &Db) -> Value {
    let n = Member::query()
        .order(Member::id.desc())
        .limit(2)
        .delete_all(db)
        .await
        .unwrap();
    json!({"deleted": n, "left": Member::query().count(db).await.unwrap()})
}

/// B14 `update_counters(id, visits: 2, score: -1)`: one `col = col + n` statement; `touch: true`
/// stamps `updated_at`.
async fn b14(db: &Db) -> Value {
    use loco_orm::CounterCache;
    let id = *Member::filter(Member::email.eq("a@x.io"))
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .id
        .get();
    let plain = Member::counters([Id::new(id)])
        .add(Member::visits, 2)
        .add(Member::score, -1)
        .update(db)
        .await
        .unwrap();
    let after_plain = rows(db, Member::id.eq(Id::new(id))).await;
    let touched = Member::counters([Id::new(id)])
        .add(Member::visits, 1)
        .touch()
        .update(db)
        .await
        .unwrap();
    json!({"plain": plain, "after_plain": after_plain, "touched": touched,
           "after_touch": rows(db, Member::id.eq(Id::new(id))).await})
}

/// B15 `increment!` / `decrement!`: one counter statement each, no validations, no `updated_at`.
async fn b15(db: &Db) -> Value {
    use loco_orm::CounterCache;
    let m = Member::filter(Member::email.eq("b@x.io"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    Member::counters([m.id])
        .add(Member::visits, 3)
        .update(db)
        .await
        .unwrap();
    Member::counters([m.id])
        .add(Member::visits, -1)
        .update(db)
        .await
        .unwrap();
    let back = Member::find(m.id, db).await.unwrap();
    json!(back.visits)
}

/// B16 `in_batches(of: 2).update_all`: the total of the rows written over every batch.
async fn b16(db: &Db) -> Value {
    let n = Member::filter(Member::team_id.eq(team(2)))
        .batch_size(2)
        .in_batches()
        .update_all(db, |c| c.set(Member::score, 7))
        .await
        .unwrap();
    json!({"updated": n, "rows": rows(db, Member::team_id.eq(team(2))).await})
}

/// B17 `in_batches(of: 2).delete_all` with a condition.
async fn b17(db: &Db) -> Value {
    let n = Member::filter(Member::score.eq(7))
        .batch_size(2)
        .in_batches()
        .delete_all(db)
        .await
        .unwrap();
    json!({"deleted": n, "left": Member::query().count(db).await.unwrap()})
}

/// B18 the table after the run, in id order.
async fn b18(db: &Db) -> Value {
    let _ = now();
    all_rows(db).await
}

/// B19 `upsert_all` with the values the row already has: nothing changes, `updated_at` stays.
async fn b19(db: &Db) -> Value {
    let same = Member::filter(Member::email.eq("a@x.io"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    Member::upsert_all([Member::new()
        .set(Member::team_id, same.team_id)
        .set(Member::email, "a@x.io")
        .set(Member::name, same.name.as_str())
        .set(Member::score, same.score)
        .set(Member::visits, same.visits)
        .set(Member::active, same.active)])
    .on_conflict(Member::email)
    .update_all_columns()
    .run(db)
    .await
    .unwrap();
    json!([same.score])
}
