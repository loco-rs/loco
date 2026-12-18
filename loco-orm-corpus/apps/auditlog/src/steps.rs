//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::expr::{
    case, count, date_trunc, dense_rank, first_value, lag, lag_by, last_value, lead_or, max, ntile,
    row_number, seconds_between, sum, val, Bound, Frame, JsonPath, Window,
};
use loco_orm::prelude::*;
use loco_orm::sql::TruncUnit;
use serde_json::{json, Value};

use crate::schema::{Chain, Event, Ranked, Snapshot, Stream};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (jsonb containment applies).
pub static PG: AtomicBool = AtomicBool::new(false);

pub const ALL: &[(&str, Step)] = &[
    ("E01", |db| Box::pin(e01(db))),
    ("E02", |db| Box::pin(e02(db))),
    ("E03", |db| Box::pin(e03(db))),
    ("E04", |db| Box::pin(e04(db))),
    ("E05", |db| Box::pin(e05(db))),
    ("E06", |db| Box::pin(e06(db))),
    ("E07", |db| Box::pin(e07(db))),
    ("E08", |db| Box::pin(e08(db))),
    ("E09", |db| Box::pin(e09(db))),
    ("E10", |db| Box::pin(e10(db))),
    ("E11", |db| Box::pin(e11(db))),
    ("E12", |db| Box::pin(e12(db))),
    ("E13", |db| Box::pin(e13(db))),
    ("E14", |db| Box::pin(e14(db))),
];

fn now() -> Timestamp {
    chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS, 0).unwrap()
}

/// NOW minus `hours` hours.
fn ago(hours: i64) -> Timestamp {
    chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS - hours * 3600, 0).unwrap()
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

/// The error label; a refused UPDATE or DELETE on the log is `append_only` (the trigger's message).
fn label(e: &Error) -> String {
    if e.to_string().contains("append-only") {
        "append_only".to_string()
    } else {
        e.label().to_string()
    }
}

/// `payload.amount` as a number.
macro_rules! amount {
    () => {
        Event::payload.number_at(&["amount"])
    };
}

/// The effect of an event on the balance: withdrawals and fees subtract, the rest add (an
/// adjustment carries its own sign).
macro_rules! signed {
    () => {
        case()
            .when(
                Event::kind.eq("withdrawn") | Event::kind.eq("fee"),
                val(0.0_f64) - amount!(),
            )
            .otherwise(amount!())
    };
}

macro_rules! per_stream {
    () => {
        Window::new()
            .partition_by(Event::stream_id)
            .order(Event::seq)
    };
}

fn whole(x: Option<f64>) -> Option<i64> {
    x.map(|v| v.round() as i64)
}

/// E01 `row_number` over each stream agrees with the stored `seq`; events per stream.
async fn e01(db: &Db) -> Value {
    let rows: Vec<(Id<Event>, i32, i64)> = Event::query()
        .select((Event::id, Event::seq, row_number().over(per_stream!())))
        .order(Event::id)
        .all(db)
        .await
        .unwrap();
    let off: Vec<i64> = rows
        .iter()
        .filter(|r| i64::from(r.1) != r.2)
        .map(|r| r.0.get().to_owned())
        .collect::<Vec<_>>();
    let per: Vec<(Id<Stream>, i64, Option<i32>)> = Event::query()
        .group(Event::stream_id)
        .select((Event::stream_id, count(), max(Event::seq)))
        .order(Event::stream_id)
        .all(db)
        .await
        .unwrap();
    json!({"events": rows.len(), "off": off,
           "streams": per.iter().map(|p| json!([p.0.get().to_owned(), p.1, p.2])).collect::<Vec<_>>()})
}

/// E02 running balance of streams 1 and 2: `sum(signed amount) OVER (PARTITION BY stream ORDER BY seq)`.
async fn e02(db: &Db) -> Value {
    let mut out = serde_json::Map::new();
    for s in [1_i64, 2] {
        let rows: Vec<(i32, Option<f64>)> = Event::filter(Event::stream_id.eq(Id::new(s)))
            .select((Event::seq, sum(signed!()).over(per_stream!())))
            .order(Event::seq)
            .all(db)
            .await
            .unwrap();
        out.insert(
            format!("s{s}"),
            json!(rows
                .iter()
                .map(|r| json!([r.0, whole(r.1)]))
                .collect::<Vec<_>>()),
        );
    }
    Value::Object(out)
}

/// Rebuild every stream's snapshot from the log: balance by `sum` over the events, version by the
/// newest event (`row_number() = 1` in a derived table). Returns the streams that changed.
async fn rebuild(db: &Db) -> Value {
    let totals: Vec<(Id<Stream>, Option<f64>)> = Event::query()
        .group(Event::stream_id)
        .select((Event::stream_id, sum(signed!())))
        .order(Event::stream_id)
        .all(db)
        .await
        .unwrap();
    let newest: Vec<Ranked> = Query::<Ranked>::derived(
        Event::query().select((
            Event::id.as_(Ranked::id),
            Event::stream_id.as_(Ranked::stream),
            row_number()
                .over(
                    Window::new()
                        .partition_by(Event::stream_id)
                        .order(Event::seq.desc()),
                )
                .as_(Ranked::rn),
        )),
    )
    .filter(Ranked::rn.eq(1))
    .order(Ranked::stream)
    .all(db)
    .await
    .unwrap();
    let mut changed = Vec::new();
    for (stream, balance) in totals {
        let balance = whole(balance).unwrap_or(0);
        let last = Event::find(newest.iter().find(|n| n.stream == stream).unwrap().id, db)
            .await
            .unwrap();
        let existing = Snapshot::query()
            .filter(Snapshot::stream_id.eq(stream))
            .first(db)
            .await
            .unwrap();
        match existing {
            Some(s) if s.balance == balance && s.version == last.seq => {}
            Some(s) => {
                changed.push(json!([
                    stream.get().to_owned(),
                    [s.balance, s.version],
                    [balance, last.seq]
                ]));
                s.change()
                    .set(Snapshot::balance, balance)
                    .set(Snapshot::version, last.seq)
                    .set(Snapshot::updated_at, now())
                    .update(db)
                    .await
                    .unwrap();
            }
            None => {
                changed.push(json!([stream.get().to_owned(), null, [balance, last.seq]]));
                Snapshot::new()
                    .set(Snapshot::stream_id, stream)
                    .set(Snapshot::balance, balance)
                    .set(Snapshot::version, last.seq)
                    .set(Snapshot::updated_at, now())
                    .create(db)
                    .await
                    .unwrap();
            }
        }
    }
    json!(changed)
}

/// E03 projection rebuild: stream 2's snapshot is stale and stream 3 has none.
async fn e03(db: &Db) -> Value {
    let first = rebuild(db).await;
    let again = rebuild(db).await;
    json!({"changed": first, "again": again})
}

/// E04 gaps between consecutive events (`lag` + `seconds_between`), the kind two events back
/// (`lag_by`) and the next seq with a default (`lead_or`).
async fn e04(db: &Db) -> Value {
    let rows: Vec<(i32, Option<i64>, Option<String>, i32)> =
        Event::filter(Event::stream_id.eq(Id::new(2)))
            .select((
                Event::seq,
                seconds_between(
                    Event::occurred_at,
                    lag(Event::occurred_at).over(per_stream!()),
                ),
                lag_by(Event::kind, 2).over(per_stream!()),
                lead_or(Event::seq, 1, -1).over(per_stream!()),
            ))
            .order(Event::seq)
            .all(db)
            .await
            .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.0, r.1, r.2, r.3]))
        .collect::<Vec<_>>())
}

/// E05 causation chain upward from an event: a recursive CTE over `caused_by`.
async fn e05(db: &Db) -> Value {
    let mut out = serde_json::Map::new();
    for target in [18_i64, 8, 3] {
        let rows: Vec<Chain> = Query::<Chain>::recursive_cte(
            Event::filter(Event::id.eq(Id::new(target))).select((
                Event::id,
                Event::caused_by,
                Event::id,
                val(0_i32),
            )),
            |walk| {
                walk.join_on::<Event, _, _>(Event::id.eq(Chain::caused_by))
                    .select((
                        Event::id,
                        Event::caused_by,
                        Chain::root,
                        Chain::depth + 1_i32,
                    ))
            },
        )
        .order(Chain::depth)
        .all(db)
        .await
        .unwrap();
        out.insert(
            format!("e{target}"),
            json!(rows
                .iter()
                .map(|r| json!([r.id.get().to_owned(), r.depth]))
                .collect::<Vec<_>>()),
        );
    }
    Value::Object(out)
}

/// E06 everything a root event set in motion: recursive CTE downward, grouped by root.
async fn e06(db: &Db) -> Value {
    let rows: Vec<(Id<Event>, i64, Option<i32>)> = Query::<Chain>::recursive_cte(
        Event::filter(Event::caused_by.is_null()).select((
            Event::id,
            Event::caused_by,
            Event::id,
            val(0_i32),
        )),
        |walk| {
            walk.join_on::<Event, _, _>(Event::caused_by.eq(Chain::id))
                .select((
                    Event::id,
                    Event::caused_by,
                    Chain::root,
                    Chain::depth + 1_i32,
                ))
        },
    )
    .group(Chain::root)
    .having(count().gt(1))
    .select((Chain::root, count(), max(Chain::depth)))
    .order(Chain::root)
    .all(db)
    .await
    .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.0.get().to_owned(), r.1, r.2]))
        .collect::<Vec<_>>())
}

/// E07 time-bucketed aggregates: per day and per hour, with `FILTER` sums.
async fn e07(db: &Db) -> Value {
    let days: Vec<(Timestamp, i64, Option<f64>, Option<f64>)> = Event::query()
        .group(date_trunc(TruncUnit::Day, Event::occurred_at))
        .select((
            date_trunc(TruncUnit::Day, Event::occurred_at),
            count(),
            sum(amount!()).filter(Event::kind.eq("deposited")),
            sum(amount!()).filter(Event::kind.eq("withdrawn")),
        ))
        .order(date_trunc(TruncUnit::Day, Event::occurred_at))
        .all(db)
        .await
        .unwrap();
    let hours: Vec<(Timestamp, i64)> =
        Event::filter(Event::occurred_at.ge(ago(46)) & Event::occurred_at.lt(ago(44)))
            .group(date_trunc(TruncUnit::Hour, Event::occurred_at))
            .select((date_trunc(TruncUnit::Hour, Event::occurred_at), count()))
            .order(date_trunc(TruncUnit::Hour, Event::occurred_at))
            .all(db)
            .await
            .unwrap();
    json!({"days": days.iter().map(|d| json!([ts(d.0), d.1, whole(d.2), whole(d.3)])).collect::<Vec<_>>(),
           "hours": hours.iter().map(|h| json!([ts(h.0), h.1])).collect::<Vec<_>>()})
}

async fn ids(q: Query<Event, Event, ()>, db: &Db) -> Vec<i64> {
    q.order(Event::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|e| e.id.get().to_owned())
        .collect()
}

/// E08 payload filters: a string key, a number key, a nested key, and jsonb containment (PG).
async fn e08(db: &Db) -> Value {
    let web = ids(
        Event::filter(Event::payload.text_at(&["channel"]).eq("web")),
        db,
    )
    .await;
    let big = ids(Event::filter(amount!().ge(200.0)), db).await;
    let with_ip = ids(
        Event::filter(Event::payload.text_at(&["meta", "ip"]).is_not_null()),
        db,
    )
    .await;
    let refund = Event::filter(Event::payload.contains(Json(json!({"reason": "refund"}))))
        .order(Event::id)
        .all(db)
        .await
        .map(|v| v.iter().map(|e| json!(*e.id.get())).collect::<Vec<_>>())
        .map_err(|e| label(&e));
    json!({"web": web, "big": big, "with_ip": with_ip,
           "refund": refund.map_err(Value::from).map_or_else(|e| e, |v| json!(v))})
}

/// E09 first and last event kind per stream: `first_value`/`last_value` over the whole partition.
async fn e09(db: &Db) -> Value {
    let whole = || {
        per_stream!().frame(Frame::rows(
            Bound::UnboundedPreceding,
            Bound::UnboundedFollowing,
        ))
    };
    let rows: Vec<(Id<Stream>, String, String)> = Event::query()
        .select((
            Event::stream_id,
            first_value(Event::kind).over(whole()),
            last_value(Event::kind).over(whole()),
        ))
        .order(Event::stream_id)
        .order(Event::seq)
        .all(db)
        .await
        .unwrap();
    let mut by: BTreeMap<i64, (String, String)> = BTreeMap::new();
    for (s, f, l) in rows {
        by.entry(s.get().to_owned()).or_insert((f, l));
    }
    json!(by
        .iter()
        .map(|(s, (f, l))| json!([s, f, l]))
        .collect::<Vec<_>>())
}

/// Append one event in a transaction.
async fn append(
    db: &Db,
    stream: i64,
    seq: i32,
    kind: &str,
    payload: Value,
    caused_by: Option<i64>,
    actor: &str,
) -> Value {
    let r: Result<i64, Error> = db
        .transaction(async |tx| {
            let mut ev = Event::new()
                .set(Event::stream_id, Id::new(stream))
                .set(Event::seq, seq)
                .set(Event::kind, kind)
                .set(Event::payload, Json(payload))
                .set(Event::actor, actor)
                .set(Event::occurred_at, now());
            if let Some(c) = caused_by {
                ev = ev.set(Event::caused_by, Id::new(c));
            }
            Ok(ev.create(tx).await?.id.get().to_owned())
        })
        .await;
    r.map_or_else(|e| json!({"error": label(&e)}), |id| json!(id))
}

/// E10 append a withdrawal and the fee it causes; appending the same seq again is refused.
async fn e10(db: &Db) -> Value {
    let w = append(
        db,
        1,
        9,
        "withdrawn",
        json!({"amount": 20, "channel": "api"}),
        None,
        "alice",
    )
    .await;
    let cause = w.as_i64();
    let fee = append(db, 1, 10, "fee", json!({"amount": 1}), cause, "system").await;
    let dup = append(
        db,
        1,
        9,
        "withdrawn",
        json!({"amount": 20, "channel": "api"}),
        None,
        "alice",
    )
    .await;
    json!({"withdrawn": w, "fee": fee, "dup": dup,
           "events": Event::query().count(db).await.unwrap()})
}

/// E11 a correction caused by an earlier event, then the projection catches up.
async fn e11(db: &Db) -> Value {
    let adj = append(
        db,
        2,
        8,
        "adjusted",
        json!({"amount": -12, "reason": "audit"}),
        Some(15),
        "support",
    )
    .await;
    json!({"adjusted": adj, "rebuilt": rebuild(db).await})
}

/// E12 quartiles of deposit amounts: `ntile(4)` over the amount, largest first.
async fn e12(db: &Db) -> Value {
    let rows: Vec<(Id<Event>, i32)> = Event::filter(Event::kind.eq("deposited"))
        .select((
            Event::id,
            ntile(4).over(Window::new().order(amount!().desc()).order(Event::id)),
        ))
        .order(Event::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.0.get().to_owned(), r.1]))
        .collect::<Vec<_>>())
}

/// E13 `dense_rank` of each event's amount within its actor, ties share a rank.
async fn e13(db: &Db) -> Value {
    let rows: Vec<(String, Id<Event>, i64)> = Event::query()
        .select((
            Event::actor,
            Event::id,
            dense_rank().over(
                Window::new()
                    .partition_by(Event::actor)
                    .order(amount!().desc()),
            ),
        ))
        .order(Event::actor)
        .order(Event::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.0, r.1.get().to_owned(), r.2]))
        .collect::<Vec<_>>())
}

/// E14 the log is append-only: UPDATE and DELETE are refused, nothing changes.
async fn e14(db: &Db) -> Value {
    let before = Event::query().count(db).await.unwrap();
    let upd = Event::filter(Event::id.eq(Id::new(1)))
        .change()
        .set(Event::kind, "hacked")
        .update_all(db)
        .await
        .err()
        .map(|e| label(&e));
    let del = Event::filter(Event::stream_id.eq(Id::new(3)))
        .delete_all(db)
        .await
        .err()
        .map(|e| label(&e));
    let one = Event::find(Id::new(2), db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .err()
        .map(|e| label(&e));
    let kind = Event::find(Id::new(1), db).await.unwrap().kind;
    json!({"update": upd, "delete_stream": del, "delete_one": one,
           "unchanged": before == Event::query().count(db).await.unwrap(), "kind": kind})
}
