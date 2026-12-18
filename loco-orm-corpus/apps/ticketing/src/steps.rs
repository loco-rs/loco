//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use loco_orm::excluded;
use loco_orm::expr::{avg_decimal, count, dense_rank, lag, rank, sum, Window};
use loco_orm::prelude::*;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};
use tokio::sync::Barrier;

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("T01", |db| Box::pin(t01(db))),
    ("T02", |db| Box::pin(t02(db))),
    ("T03", |db| Box::pin(t03(db))),
    ("T04", |db| Box::pin(t04(db))),
    ("T05", |db| Box::pin(t05(db))),
    ("T06", |db| Box::pin(t06(db))),
    ("T07", |db| Box::pin(t07(db))),
    ("T08", |db| Box::pin(t08(db))),
    ("T09", |db| Box::pin(t09(db))),
    ("T10", |db| Box::pin(t10(db))),
    ("T11", |db| Box::pin(t11(db))),
    ("T12", |db| Box::pin(t12(db))),
    ("T13", |db| Box::pin(t13(db))),
    ("T14", |db| Box::pin(t14(db))),
];

pub static DB_URL: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

/// T01 inventory: seat counts by event and status.
async fn t01(db: &Db) -> Value {
    let rows: Vec<(Id<Event>, String, i64)> = Seat::query()
        .group((Seat::event_id, Seat::status))
        .select((Seat::event_id, Seat::status, count()))
        .order(Seat::event_id)
        .order(Seat::status)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(e, s, n)| json!([e.get(), s, n]))
        .collect::<Vec<_>>())
}

/// T02 price rank of the open seats of event 1 inside each section (rank, dense_rank, row_number gaps).
async fn t02(db: &Db) -> Value {
    let by_price = Window::new()
        .partition_by(Seat::section_id)
        .order(Seat::price.desc());
    type Row = (Id<Seat>, Id<Section>, Decimal, i64, i64);
    let rows: Vec<Row> = Seat::query()
        .filter(Seat::event_id.eq(Id::<Event>::new(1)) & Seat::status.eq("open"))
        .select((
            Seat::id,
            Seat::section_id,
            Seat::price,
            rank().over(by_price.clone()),
            dense_rank().over(by_price),
        ))
        .order(Seat::section_id)
        .order(Seat::price.desc())
        .order(Seat::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(i, s, p, r, d)| json!([i.get(), s.get(), dec(p, 2), r, d]))
        .collect::<Vec<_>>())
}

/// T03 running revenue of all orders by id, with the previous order's total.
async fn t03(db: &Db) -> Value {
    let w = Window::new().order(Order::id);
    type Row = (Id<Order>, Decimal, Option<Decimal>, Option<Decimal>);
    let rows: Vec<Row> = Order::query()
        .select((
            Order::id,
            Order::total,
            sum(Order::total).over(w.clone()),
            lag(Order::total).over(w),
        ))
        .order(Order::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(i, t, run, prev)| json!([
            i.get(),
            dec(t, 2),
            run.map(|d| dec(d, 2)),
            prev.map(|d| dec(d, 2))
        ]))
        .collect::<Vec<_>>())
}

/// T04 spend per customer: group, having, exact average.
async fn t04(db: &Db) -> Value {
    let rows: Vec<(String, Option<Decimal>, i64)> = Order::query()
        .joins(Order::customer)
        .group(Customer::name)
        .having(count().ge(1))
        .select((Customer::name, sum(Order::total), count()))
        .order(Customer::name)
        .all(db)
        .await
        .unwrap();
    let avg: Option<Decimal> = Order::query()
        .select(avg_decimal(Order::total))
        .one(db)
        .await
        .unwrap();
    json!({"by_customer": rows.into_iter().map(|(n, s, c)| json!([n, s.map(|d| dec(d, 2)), c])).collect::<Vec<_>>(),
           "avg": avg.map(|d| dec(d, 2))})
}

fn noteable_json(n: &Noteable) -> Value {
    match n {
        Noteable::Event(i) => json!(["Event", i.get()]),
        Noteable::Customer(i) => json!(["Customer", i.get()]),
        Noteable::Order(i) => json!(["Order", i.get()]),
    }
}

/// T05 polymorphic notes: create on three target types, filter by type, by exact target, preload.
async fn t05(db: &Db) -> Value {
    Note::new()
        .set_morph(Note::noteable, Id::<Event>::new(2))
        .set(Note::body, "Sound check at 5")
        .create(db)
        .await
        .unwrap();
    Note::new()
        .set_morph(Note::noteable, Noteable::Customer(Id::new(1)))
        .set(Note::body, "VIP")
        .create(db)
        .await
        .unwrap();
    let of_events = Note::filter(Note::noteable.is_a::<Event>())
        .count(db)
        .await
        .unwrap();
    let of_cust = Note::filter(Note::noteable.eq(Noteable::Customer(Id::new(2))))
        .all(db)
        .await
        .unwrap();
    let loaded = Note::query()
        .includes(Note::noteable)
        .order(Note::id)
        .all(db)
        .await
        .unwrap();
    let names: Vec<Value> = loaded
        .iter()
        .map(|n| {
            let target = match n.noteable() {
                NoteableRecord::Event(e) => format!("event:{}", e.title),
                NoteableRecord::Customer(c) => format!("customer:{}", c.name),
                NoteableRecord::Order(o) => format!("order:{}", o.id.get()),
            };
            json!([n.body, target])
        })
        .collect();
    json!({"event_notes": of_events, "cust2": of_cust.iter().map(|n| n.body.clone()).collect::<Vec<_>>(),
           "loaded": names, "first": noteable_json(&loaded[0].noteable)})
}

/// T06 the owning side of `as =`: related notes of an event, a customer and an order.
async fn t06(db: &Db) -> Value {
    let ev = Event::find(Id::new(1), db).await.unwrap();
    let cu = Customer::find(Id::new(1), db).await.unwrap();
    let or = Order::find(Id::new(1), db).await.unwrap();
    let a: Vec<String> = ev
        .related(Event::notes)
        .order(Note::id)
        .select(Note::body)
        .all(db)
        .await
        .unwrap();
    let b: Vec<String> = cu
        .related(Customer::notes)
        .order(Note::id)
        .select(Note::body)
        .all(db)
        .await
        .unwrap();
    let c: Vec<String> = or
        .related(Order::notes)
        .order(Note::id)
        .select(Note::body)
        .all(db)
        .await
        .unwrap();
    let busy: Vec<String> = Customer::query()
        .filter(Customer::notes.any(Note::body.eq("VIP")))
        .select(Customer::name)
        .order(Customer::id)
        .all(db)
        .await
        .unwrap();
    json!({"event": a, "customer": b, "order": c, "with_vip_note": busy})
}

/// T07 through associations: tickets of a customer and of an event, and a join over the through.
async fn t07(db: &Db) -> Value {
    let ann = Customer::find(Id::new(1), db).await.unwrap();
    let t: Vec<i64> = ann
        .related(Customer::tickets)
        .order(Ticket::id)
        .select(Ticket::seat_id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|i| *i.get())
        .collect();
    let ev = Event::find(Id::new(1), db).await.unwrap();
    let et: Vec<i64> = ev
        .related(Event::tickets)
        .order(Ticket::id)
        .select(Ticket::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|i| *i.get())
        .collect();
    let buyers: Vec<(String, i64)> = Customer::query()
        .joins(Customer::tickets)
        .group(Customer::name)
        .select((Customer::name, count()))
        .order(Customer::name)
        .all(db)
        .await
        .unwrap();
    let loaded = Event::query()
        .includes(Event::tickets)
        .order(Event::id)
        .all(db)
        .await
        .unwrap();
    let per_event: Vec<usize> = loaded.iter().map(|e| e.tickets().len()).collect();
    let with_sales = Event::filter(Event::orders.any(Order::total.gt(Decimal::new(100, 0))))
        .select(Event::title)
        .order(Event::id)
        .all(db)
        .await
        .unwrap();
    json!({"ann_seats": t, "event1_tickets": et, "buyers": buyers, "per_event": per_event, "big_orders": with_sales})
}

/// T08 JSON columns: typed read, replace the document, optional JSON set and cleared.
async fn t08(db: &Db) -> Value {
    let ev = Event::find(Id::new(3), db).await.unwrap();
    let before = ev.meta.0.clone();
    let ev = ev
        .change()
        .set(
            Event::meta,
            Json(EventMeta {
                age: 18,
                doors: "21:00".into(),
                tags: vec!["club".into(), "late".into()],
            }),
        )
        .update(db)
        .await
        .unwrap();
    let again = Event::find(Id::new(3), db).await.unwrap();
    let bob = Customer::find(Id::new(2), db).await.unwrap();
    let was_none = bob.prefs.is_none();
    let bob = bob
        .change()
        .set(
            Customer::prefs,
            Some(Json(Prefs {
                news: true,
                seat: "back".into(),
            })),
        )
        .update(db)
        .await
        .unwrap();
    let ann = Customer::find(Id::new(1), db).await.unwrap();
    let ann = ann
        .change()
        .set(Customer::prefs, None::<Json<Prefs>>)
        .update(db)
        .await
        .unwrap();
    json!({"before": [before.age, before.doors, before.tags], "after": again.meta.0.tags, "lock": [ev.lock_version, again.lock_version],
           "bob_was_none": was_none, "bob": bob.prefs.map(|p| p.0.seat), "ann_none": ann.prefs.is_none()})
}

/// T09 upserts: counter bump, insert, ignore, many.
async fn t09(db: &Db) -> Value {
    let mk = |e: i64, s: i64, v: i32| {
        SectionStat::new()
            .set(SectionStat::event_id, Id::<Event>::new(e))
            .set(SectionStat::section_id, Id::<Section>::new(s))
            .set(SectionStat::views, v)
    };
    SectionStat::upsert(mk(1, 1, 5))
        .on_conflict((SectionStat::event_id, SectionStat::section_id))
        .set(
            SectionStat::views,
            SectionStat::views + excluded(SectionStat::views),
        )
        .run(db)
        .await
        .unwrap();
    SectionStat::upsert(mk(1, 1, 2))
        .on_conflict((SectionStat::event_id, SectionStat::section_id))
        .set(
            SectionStat::views,
            SectionStat::views + excluded(SectionStat::views),
        )
        .run(db)
        .await
        .unwrap();
    SectionStat::upsert(mk(1, 1, 99))
        .on_conflict((SectionStat::event_id, SectionStat::section_id))
        .ignore()
        .run(db)
        .await
        .unwrap();
    SectionStat::upsert_all([mk(1, 2, 1), mk(1, 3, 1), mk(1, 2, 7)])
        .on_conflict((SectionStat::event_id, SectionStat::section_id))
        .update(SectionStat::views)
        .run(db)
        .await
        .unwrap();
    let c = Customer::new()
        .set(Customer::email, "ann@example.com")
        .set(Customer::name, "Ann Renamed")
        .set(Customer::prefs, None::<Json<Prefs>>);
    Customer::upsert(c)
        .on_conflict(Customer::email)
        .update(Customer::name)
        .run(db)
        .await
        .unwrap();
    let rows = SectionStat::query()
        .order(SectionStat::event_id)
        .order(SectionStat::section_id)
        .all(db)
        .await
        .unwrap();
    let ann = Customer::find(Id::new(1), db).await.unwrap();
    json!({"stats": rows.iter().map(|s| json!([s.event_id.get(), s.section_id.get(), s.views])).collect::<Vec<_>>(), "ann": ann.name,
           "customers": Customer::query().count(db).await.unwrap()})
}

/// Claim `seat` for the open order `order`: the guarded UPDATE decides, then the ticket row.
async fn claim<E: Writes<Seat> + Writes<Ticket> + Writes<Event>>(
    tx: &E,
    order: Id<Order>,
    seat: i64,
) -> Result<Decimal, loco_orm::Error> {
    let n = Seat::filter(Seat::id.eq(Id::<Seat>::new(seat)) & Seat::status.eq("open"))
        .change()
        .set(Seat::status, "sold")
        .update_all(tx)
        .await?;
    if n == 0 {
        return Err(loco_orm::Error::not_found("Seat"));
    }
    let s = Seat::find(Id::new(seat), tx).await?;
    Ticket::new()
        .set(Ticket::order_id, order)
        .set(Ticket::seat_id, s.id)
        .set(Ticket::price, s.price)
        .create(tx)
        .await?;
    Ok(s.price)
}

/// T10 savepoints: an order buying three seats, one already sold; each claim in its own savepoint.
async fn t10(db: &Db) -> Value {
    let now = db.now();
    let out: Result<Value, loco_orm::Error> = db
        .transaction(async |tx| {
            let order = Order::new()
                .set(Order::customer_id, Id::<Customer>::new(3))
                .set(Order::event_id, Id::<Event>::new(1))
                .set(Order::placed_at, now)
                .set(Order::total, Decimal::ZERO)
                .create(tx)
                .await?;
            let mut got = vec![];
            let mut total = Decimal::ZERO;
            for seat in [3, 1, 4] {
                let r: Result<Decimal, loco_orm::Error> = tx
                    .transaction(async |sp| claim(sp, order.id, seat).await)
                    .await;
                match r {
                    Ok(p) => {
                        total += p;
                        got.push(json!([seat, "ok"]));
                    }
                    Err(e) => got.push(json!([seat, e.label()])),
                }
            }
            // A duplicate ticket for a sold seat violates the unique index; the savepoint absorbs it.
            let dup: Result<(), loco_orm::Error> = tx
                .transaction(async |sp| {
                    Ticket::new()
                        .set(Ticket::order_id, order.id)
                        .set(Ticket::seat_id, Id::<Seat>::new(2))
                        .set(Ticket::price, Decimal::ONE)
                        .create(sp)
                        .await?;
                    Ok(())
                })
                .await;
            got.push(json!(["dup", dup.err().map(|e| e.label())]));
            Order::filter(Order::id.eq(order.id))
                .change()
                .set(Order::total, total)
                .update_all(tx)
                .await?;
            Event::filter(Event::id.eq(Id::<Event>::new(1)))
                .change()
                .set(Event::sold_count, Event::sold_count + 2)
                .update_all(tx)
                .await?;
            Ok(json!({"steps": got, "total": dec(total, 2)}))
        })
        .await;
    let seats = Seat::filter(Seat::id.in_list([1, 3, 4].map(Id::<Seat>::new)))
        .order(Seat::id)
        .select(Seat::status)
        .all(db)
        .await
        .unwrap();
    json!({"result": out.unwrap(), "seats": seats, "tickets": Ticket::query().count(db).await.unwrap()})
}

fn retry_label(e: &loco_orm::Error) -> bool {
    matches!(e.label(), "busy" | "deadlock" | "serialization_failure")
}

/// One buyer: wait at the barrier, then take `seat` as the walk-up customer; "sold" or "taken".
async fn buyer(db: Db, gate: Arc<Barrier>, event: i64, seat: i64) -> String {
    gate.wait().await;
    let now = db.now();
    let mut tries = 0;
    loop {
        let r: Result<(), loco_orm::Error> = db
            .transaction(async |tx| {
                let n = Seat::filter(Seat::id.eq(Id::<Seat>::new(seat)) & Seat::status.eq("open"))
                    .change()
                    .set(Seat::status, "sold")
                    .update_all(tx)
                    .await?;
                if n == 0 {
                    return Err(loco_orm::Error::not_found("Seat"));
                }
                let s = Seat::find(Id::new(seat), tx).await?;
                let o = Order::new()
                    .set(Order::customer_id, Id::<Customer>::new(5))
                    .set(Order::event_id, Id::<Event>::new(event))
                    .set(Order::placed_at, now)
                    .set(Order::total, s.price)
                    .create(tx)
                    .await?;
                Ticket::new()
                    .set(Ticket::order_id, o.id)
                    .set(Ticket::seat_id, s.id)
                    .set(Ticket::price, s.price)
                    .create(tx)
                    .await?;
                Event::filter(Event::id.eq(Id::<Event>::new(event)))
                    .change()
                    .set(Event::sold_count, Event::sold_count + 1)
                    .update_all(tx)
                    .await?;
                Ok(())
            })
            .await;
        match r {
            Ok(()) => return "sold".into(),
            Err(e) if e.label() == "not_found" => return "taken".into(),
            Err(e) if retry_label(&e) && tries < 40 => {
                tries += 1;
                tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            }
            Err(e) => return e.label().to_string(),
        }
    }
}

/// T11 eight buyers race for one seat.
async fn t11(db: &Db) -> Value {
    let gate = Arc::new(Barrier::new(8));
    let local = tokio::task::LocalSet::new();
    let hs: Vec<_> = (0..8)
        .map(|_| local.spawn_local(buyer(db.clone(), gate.clone(), 2, 35)))
        .collect();
    let mut out: Vec<String> = local
        .run_until(async {
            let mut v = vec![];
            for h in hs {
                v.push(h.await.unwrap());
            }
            v
        })
        .await;
    out.sort();
    let sold = Ticket::filter(Ticket::seat_id.eq(Id::<Seat>::new(35)))
        .count(db)
        .await
        .unwrap();
    json!({"outcomes": out, "tickets": sold})
}

/// T12 two editors read event 2, both save: optimistic locking lets exactly one in.
async fn t12(db: &Db) -> Value {
    let gate = Arc::new(Barrier::new(2));
    let local = tokio::task::LocalSet::new();
    let edit = |db: Db, gate: Arc<Barrier>| async move {
        let ev = Event::find(Id::new(2), &db).await.unwrap();
        gate.wait().await;
        let mut tries = 0;
        loop {
            match ev
                .clone()
                .change()
                .set(Event::title, "Jazz Evening (moved)")
                .update(&db)
                .await
            {
                Ok(_) => return "ok".to_string(),
                Err(e) if retry_label(&e) && tries < 40 => {
                    tries += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
                }
                Err(e) => return e.label().to_string(),
            }
        }
    };
    let (a, b) = (
        local.spawn_local(edit(db.clone(), gate.clone())),
        local.spawn_local(edit(db.clone(), gate)),
    );
    let mut out = local
        .run_until(async { vec![a.await.unwrap(), b.await.unwrap()] })
        .await;
    out.sort();
    let ev = Event::find(Id::new(2), db).await.unwrap();
    json!({"outcomes": out, "title": ev.title, "lock": ev.lock_version})
}

/// T13 concurrent counter upserts converge: eight racers bump the same stats row.
async fn t13(db: &Db) -> Value {
    let gate = Arc::new(Barrier::new(8));
    let local = tokio::task::LocalSet::new();
    let hs: Vec<_> = (0..8)
        .map(|_| {
            let (db, gate) = (db.clone(), gate.clone());
            local.spawn_local(async move {
                gate.wait().await;
                let mut tries = 0;
                loop {
                    let one = SectionStat::new()
                        .set(SectionStat::event_id, Id::<Event>::new(3))
                        .set(SectionStat::section_id, Id::<Section>::new(4))
                        .set(SectionStat::views, 1);
                    match SectionStat::upsert(one)
                        .on_conflict((SectionStat::event_id, SectionStat::section_id))
                        .set(
                            SectionStat::views,
                            SectionStat::views + excluded(SectionStat::views),
                        )
                        .run(&db)
                        .await
                    {
                        Ok(_) => return "ok".to_string(),
                        Err(e) if retry_label(&e) && tries < 40 => {
                            tries += 1;
                            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
                        }
                        Err(e) => return e.label().to_string(),
                    }
                }
            })
        })
        .collect();
    let mut out: Vec<String> = local
        .run_until(async {
            let mut v = vec![];
            for h in hs {
                v.push(h.await.unwrap());
            }
            v
        })
        .await;
    out.sort();
    let row = SectionStat::filter(SectionStat::event_id.eq(Id::<Event>::new(3)))
        .all(db)
        .await
        .unwrap();
    json!({"outcomes": out, "views": row.iter().map(|r| r.views).collect::<Vec<_>>()})
}

/// T14 reconciliation: sold_count against tickets, per event.
async fn t14(db: &Db) -> Value {
    let evs = Event::query().order(Event::id).all(db).await.unwrap();
    let mut out = vec![];
    for e in evs {
        let tickets = e.related(Event::tickets).count(db).await.unwrap();
        let sold = Seat::filter(Seat::event_id.eq(e.id) & Seat::status.eq("sold"))
            .count(db)
            .await
            .unwrap();
        out.push(json!([e.id.get(), e.sold_count, tickets, sold]));
    }
    json!(out)
}
