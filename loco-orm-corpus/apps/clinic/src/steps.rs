//! Workload steps of the clinic schedule app. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use chrono::{Datelike, Duration, Timelike};
use loco_orm::expr::{count_of, row_number, Window};
use loco_orm::prelude::*;
use loco_orm::sql::{cast, extract, DatePart};
use serde_json::{json, Value};

use crate::schema::{Appointment, Patient, Provider, Slot};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("C01", |db| Box::pin(c01(db))),
    ("C02", |db| Box::pin(c02(db))),
    ("C03", |db| Box::pin(c03(db))),
    ("C04", |db| Box::pin(c04(db))),
    ("C05", |db| Box::pin(c05(db))),
    ("C06", |db| Box::pin(c06(db))),
    ("C07", |db| Box::pin(c07(db))),
    ("C08", |db| Box::pin(c08(db))),
    ("C09", |db| Box::pin(c09(db))),
    ("C10", |db| Box::pin(c10(db))),
    ("C11", |db| Box::pin(c11(db))),
    ("C12", |db| Box::pin(c12(db))),
    ("C13", |db| Box::pin(c13(db))),
    ("C14", |db| Box::pin(c14(db))),
    ("C15", |db| Box::pin(c15(db))),
    ("C16", |db| Box::pin(c16(db))),
];

pub fn now() -> Timestamp {
    "2026-03-01T12:00:00Z".parse().unwrap()
}

fn at(day: &str, hhmm: &str) -> Timestamp {
    format!("{day}T{hhmm}:00Z").parse().unwrap()
}

fn hhmm(t: Timestamp) -> String {
    t.format("%H:%M").to_string()
}

fn err(e: &loco_orm::Error) -> Value {
    json!({ "error": e.label() })
}

/// The live (not cancelled) appointments of `$p` that overlap `[$s, $e)`, other than `$except`.
macro_rules! overlapping {
    ($p:expr, $s:expr, $e:expr, $except:expr) => {{
        let mut c = Appointment::provider_id.eq($p)
            & Appointment::status.ne("cancelled")
            & Appointment::starts_at.lt($e)
            & Appointment::ends_at.gt($s);
        if let Some(x) = $except {
            c = c & Appointment::id.ne(Id::new(x));
        }
        Appointment::filter(c)
    }};
}

/// Free 30-minute starts of `provider` on `day` (the recurring slots minus the live appointments).
async fn free_slots(db: &Db, provider: i64, day: &str) -> Vec<String> {
    let start = at(day, "00:00");
    let wd = start.weekday().num_days_from_sunday() as i16;
    let templates: Vec<(i16, i16)> =
        Slot::filter(Slot::provider_id.eq(provider) & Slot::weekday.eq(wd))
            .select((Slot::start_min, Slot::end_min))
            .order(Slot::start_min)
            .all(db)
            .await
            .unwrap();
    let taken: Vec<Timestamp> = Appointment::filter(
        Appointment::provider_id.eq(provider)
            & Appointment::status.ne("cancelled")
            & Appointment::starts_at.ge(start)
            & Appointment::starts_at.lt(start + Duration::days(1)),
    )
    .select(Appointment::starts_at)
    .all(db)
    .await
    .unwrap();
    let mut out = vec![];
    for (a, b) in templates {
        let mut m = a as i64;
        while m + 30 <= b as i64 {
            let t = start + Duration::minutes(m);
            if !taken.contains(&t) {
                out.push(hhmm(t));
            }
            m += 30;
        }
    }
    out
}

/// Book `minutes` for `mrn` with `provider` at `start`, rules checked in one transaction.
async fn book(db: &Db, provider: i64, mrn: &str, start: Timestamp, minutes: i64) -> Value {
    let end = start + Duration::minutes(minutes);
    let r = db
        .transaction(async |tx| {
            let Some(p) = Provider::filter(Provider::id.eq(Id::new(provider)))
                .first(tx)
                .await?
            else {
                return Ok::<_, loco_orm::Error>(Err("provider_missing"));
            };
            if !p.active {
                return Ok(Err("provider_inactive"));
            }
            let Some(pt) = Patient::filter(Patient::mrn.eq(mrn)).first(tx).await? else {
                return Ok(Err("patient_missing"));
            };
            let wd = start.weekday().num_days_from_sunday() as i16;
            let from = (start.hour() * 60 + start.minute()) as i16;
            let to = from + minutes as i16;
            let inside = Slot::filter(
                Slot::provider_id.eq(provider)
                    & Slot::weekday.eq(wd)
                    & Slot::start_min.le(from)
                    & Slot::end_min.ge(to),
            )
            .count(tx)
            .await?;
            if inside == 0 {
                return Ok(Err("outside_hours"));
            }
            if overlapping!(provider, start, end, None::<i64>)
                .count(tx)
                .await?
                > 0
            {
                return Ok(Err("conflict"));
            }
            let a = Appointment::new()
                .set(Appointment::provider_id, provider)
                .set(Appointment::patient_id, *pt.id.get())
                .set(Appointment::starts_at, start)
                .set(Appointment::ends_at, end)
                .set(Appointment::status, "booked".to_string())
                .set(Appointment::reason, Some("checkup".to_string()))
                .set(Appointment::cancelled_at, None)
                .set(Appointment::cancel_reason, None)
                .set(Appointment::created_at, now())
                .create(tx)
                .await?;
            Ok(Ok(*a.id.get()))
        })
        .await;
    match r {
        Ok(Ok(id)) => json!({"id": id}),
        Ok(Err(label)) => json!({"error": label}),
        Err(e) => err(&e),
    }
}

/// C01 one provider's day, in time order, with the patient's record number.
async fn c01(db: &Db) -> Value {
    let rows: Vec<(Timestamp, String, String)> = Appointment::query()
        .join_on::<Patient, _, _>(Appointment::patient_id.eq(Patient::id.raw()))
        .filter(
            Appointment::provider_id.eq(1)
                & Appointment::starts_at.ge(at("2026-03-04", "00:00"))
                & Appointment::starts_at.lt(at("2026-03-05", "00:00")),
        )
        .select((Appointment::starts_at, Patient::mrn, Appointment::status))
        .order(Appointment::starts_at)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(t, m, s)| json!({"at": hhmm(*t), "mrn": m, "status": s}))
        .collect::<Vec<_>>())
}

/// C02 overlap counts for windows around the same day's bookings.
async fn c02(db: &Db) -> Value {
    let mut out = vec![];
    for (a, b) in [
        ("09:15", "09:45"),
        ("12:00", "12:30"),
        ("08:00", "13:00"),
        ("09:30", "10:00"),
    ] {
        let n = overlapping!(1_i64, at("2026-03-04", a), at("2026-03-04", b), None::<i64>)
            .count(db)
            .await
            .unwrap();
        out.push(json!({"from": a, "to": b, "overlaps": n}));
    }
    json!(out)
}

/// C03 booking rules.
async fn c03(db: &Db) -> Value {
    let free = free_slots(db, 1, "2026-03-04").await;
    let first = free.first().cloned().unwrap_or_else(|| "09:00".to_string());
    let t = at("2026-03-04", &first);
    let ok = book(db, 1, "M0001", t, 30).await;
    let again = book(db, 1, "M0002", t, 30).await;
    let half = book(db, 1, "M0003", t + Duration::minutes(15), 30).await;
    json!({
        "slot": first,
        "ok": ok,
        "again": again,
        "half": half,
        "inactive": book(db, 5, "M0001", at("2026-03-02", "09:00"), 30).await,
        "sunday": book(db, 1, "M0001", at("2026-03-01", "09:00"), 30).await,
        "after_hours": book(db, 1, "M0001", at("2026-03-04", "11:45"), 30).await,
        "no_patient": book(db, 1, "M9999", t, 30).await,
        "live_after": Appointment::filter(Appointment::provider_id.eq(1) & Appointment::status.ne("cancelled")).count(db).await.unwrap(),
    })
}

async fn cancel(db: &Db, id: i64) -> Value {
    let r = db
        .transaction(async |tx| {
            let Some(a) = Appointment::filter(Appointment::id.eq(Id::new(id)))
                .first(tx)
                .await?
            else {
                return Ok::<_, loco_orm::Error>(Err("not_found"));
            };
            if a.status == "cancelled" {
                return Ok(Err("conflict"));
            }
            a.change()
                .set(Appointment::status, "cancelled".to_string())
                .set(Appointment::cancelled_at, Some(now()))
                .set(
                    Appointment::cancel_reason,
                    Some("patient request".to_string()),
                )
                .update(tx)
                .await?;
            Ok(Ok(()))
        })
        .await;
    match r {
        Ok(Ok(())) => json!("cancelled"),
        Ok(Err(l)) => json!({"error": l}),
        Err(e) => err(&e),
    }
}

/// C04 cancel frees the slot: the partial unique index and the overlap rule both let it be booked again.
async fn c04(db: &Db) -> Value {
    let a = Appointment::filter(
        Appointment::provider_id.eq(1)
            & Appointment::status.eq("booked")
            & Appointment::starts_at.ge(now()),
    )
    .order((Appointment::starts_at, Appointment::id))
    .first(db)
    .await
    .unwrap()
    .unwrap();
    let first = cancel(db, *a.id.get()).await;
    let second = cancel(db, *a.id.get()).await;
    let missing = cancel(db, 999_999).await;
    let rebook = book(db, 1, "M0001", a.starts_at, 30).await;
    json!({"slot": a.starts_at.format("%Y-%m-%d %H:%M").to_string(), "first": first, "second": second, "missing": missing, "rebook": rebook})
}

/// C05 database rules as closed error labels.
async fn c05(db: &Db) -> Value {
    let live =
        Appointment::filter(Appointment::status.eq("booked") & Appointment::starts_at.ge(now()))
            .order(Appointment::id)
            .first(db)
            .await
            .unwrap()
            .unwrap();
    let mk =
        |provider: i64, patient: i64, s: Timestamp, e: Timestamp, status: &str, cancelled: bool| {
            Appointment::new()
                .set(Appointment::provider_id, provider)
                .set(Appointment::patient_id, patient)
                .set(Appointment::starts_at, s)
                .set(Appointment::ends_at, e)
                .set(Appointment::status, status.to_string())
                .set(Appointment::reason, None)
                .set(
                    Appointment::cancelled_at,
                    if cancelled { Some(now()) } else { None },
                )
                .set(Appointment::cancel_reason, None)
                .set(Appointment::created_at, now())
        };
    let label = |r: Result<_, loco_orm::Error>| -> Value {
        match r {
            Ok(_) => json!("created"),
            Err(e) => err(&e),
        }
    };
    json!({
        "same_start": label(mk(live.provider_id, 1, live.starts_at, live.ends_at, "booked", false).create(db).await.map(|_| ())),
        "cancelled_twin": label(mk(live.provider_id, 1, live.starts_at, live.ends_at, "cancelled", true).create(db).await.map(|_| ())),
        "bad_span": label(mk(2, 1, live.ends_at, live.starts_at, "booked", false).create(db).await.map(|_| ())),
        "bad_status": label(mk(2, 1, at("2026-03-02", "09:00"), at("2026-03-02", "09:30"), "bogus", false).create(db).await.map(|_| ())),
        "orphan": label(mk(2, 9999, at("2026-03-02", "09:00"), at("2026-03-02", "09:30"), "booked", false).create(db).await.map(|_| ())),
    })
}

/// C06 appointments per status.
async fn c06(db: &Db) -> Value {
    let rows: Vec<(String, i64)> = Appointment::query()
        .group(Appointment::status)
        .select((Appointment::status, count_of(Appointment::id)))
        .order(Appointment::status)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(s, n)| json!({"status": s, "n": n}))
        .collect::<Vec<_>>())
}

/// C07 provider load: kept visits per provider, busiest first, at least ten.
async fn c07(db: &Db) -> Value {
    let rows: Vec<(String, i64)> = Appointment::query()
        .join_on::<Provider, _, _>(Appointment::provider_id.eq(Provider::id.raw()))
        .filter(Appointment::status.in_list(["booked", "completed"]))
        .group(Provider::name)
        .having(count_of(Appointment::id).ge(10_i64))
        .select((Provider::name, count_of(Appointment::id)))
        .order(Provider::name)
        .all(db)
        .await
        .unwrap();
    let mut rows = rows;
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    json!(rows
        .iter()
        .map(|(p, n)| json!({"provider": p, "visits": n}))
        .collect::<Vec<_>>())
}

/// C08 patients with no appointment at all (NOT IN a subquery).
async fn c08(db: &Db) -> Value {
    let rows: Vec<String> = Patient::filter(
        Patient::id
            .raw()
            .not_in_query(Appointment::query().select(Appointment::patient_id)),
    )
    .select(Patient::mrn)
    .order(Patient::mrn)
    .all(db)
    .await
    .unwrap();
    json!(rows)
}

/// C09 sweep: past appointments still `booked` become `no_show` in one statement.
async fn c09(db: &Db) -> Value {
    let swept =
        Appointment::filter(Appointment::status.eq("booked") & Appointment::starts_at.lt(now()))
            .change()
            .set(Appointment::status, "no_show".to_string())
            .update_all(db)
            .await
            .unwrap();
    let left =
        Appointment::filter(Appointment::status.eq("booked") & Appointment::starts_at.lt(now()))
            .count(db)
            .await
            .unwrap();
    let no_show = Appointment::filter(Appointment::status.eq("no_show"))
        .count(db)
        .await
        .unwrap();
    json!({"swept": swept, "left": left, "no_show": no_show})
}

/// C10 free slots of three providers on a Wednesday and a Tuesday.
async fn c10(db: &Db) -> Value {
    let mut out = vec![];
    for (day, p) in [
        ("2026-03-04", 1),
        ("2026-03-04", 2),
        ("2026-03-04", 5),
        ("2026-03-03", 2),
        ("2026-03-03", 1),
    ] {
        out.push(json!({"day": day, "provider": p, "free": free_slots(db, p, day).await}));
    }
    json!(out)
}

/// C11 live appointments per month of the start time (date part in a group by).
async fn c11(db: &Db) -> Value {
    let month = || cast::<i64, _>(extract(DatePart::Month, Appointment::starts_at));
    let rows: Vec<(Option<i64>, i64)> = Appointment::filter(Appointment::status.ne("cancelled"))
        .group(month())
        .select((month(), count_of(Appointment::id)))
        .order(month())
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(m, n)| json!({"month": m.unwrap_or(0), "n": n}))
        .collect::<Vec<_>>())
}

/// C12 upsert patients by record number; `updated_at` is set explicitly.
async fn c12(db: &Db) -> Value {
    for (mrn, name) in [("M0005", "Renamed Five"), ("M0500", "Brand New")] {
        Patient::upsert(
            Patient::new()
                .set(Patient::mrn, mrn.to_string())
                .set(Patient::name, name.to_string())
                .set(Patient::email, None)
                .set(
                    Patient::born_on,
                    chrono::NaiveDate::from_ymd_opt(1990, 1, 1).unwrap(),
                )
                .set(Patient::created_at, now())
                .set(Patient::updated_at, now()),
        )
        .on_conflict(Patient::mrn)
        .set(Patient::name, name.to_string())
        .set(Patient::updated_at, now())
        .run(db)
        .await
        .unwrap();
    }
    let names: Vec<String> = Patient::filter(Patient::mrn.in_list(["M0005", "M0500"]))
        .select(Patient::name)
        .order(Patient::mrn)
        .all(db)
        .await
        .unwrap();
    json!({"names": names, "patients": Patient::query().count(db).await.unwrap()})
}

/// C13 the next five live appointments of provider 1 with a running position.
async fn c13(db: &Db) -> Value {
    let rows: Vec<(i64, Timestamp, i64)> = Appointment::filter(
        Appointment::provider_id.eq(1)
            & Appointment::status.ne("cancelled")
            & Appointment::starts_at.ge(now()),
    )
    .select((
        Appointment::id.raw(),
        Appointment::starts_at,
        row_number().over(Window::new().order((Appointment::starts_at, Appointment::id))),
    ))
    .order((Appointment::starts_at, Appointment::id))
    .limit(5)
    .all(db)
    .await
    .unwrap();
    json!(rows
        .iter()
        .map(|(id, t, n)| json!({"id": id, "at": t.format("%Y-%m-%d %H:%M").to_string(), "pos": n}))
        .collect::<Vec<_>>())
}

async fn reschedule(db: &Db, id: i64, start: Timestamp) -> Value {
    let r = db
        .transaction(async |tx| {
            let Some(a) = Appointment::filter(Appointment::id.eq(Id::new(id)))
                .first(tx)
                .await?
            else {
                return Ok::<_, loco_orm::Error>(Err("not_found"));
            };
            let end = start + (a.ends_at - a.starts_at);
            if overlapping!(a.provider_id, start, end, Some(id))
                .count(tx)
                .await?
                > 0
            {
                return Ok(Err("conflict"));
            }
            a.change()
                .set(Appointment::starts_at, start)
                .set(Appointment::ends_at, end)
                .update(tx)
                .await?;
            Ok(Ok(()))
        })
        .await;
    match r {
        Ok(Ok(())) => json!("moved"),
        Ok(Err(l)) => json!({"error": l}),
        Err(e) => err(&e),
    }
}

/// C14 rescheduling ignores the appointment itself but not its neighbours.
async fn c14(db: &Db) -> Value {
    let mine = Appointment::filter(
        Appointment::provider_id.eq(2)
            & Appointment::status.eq("booked")
            & Appointment::starts_at.ge(at("2026-03-02", "00:00")),
    )
    .order((Appointment::starts_at, Appointment::id))
    .limit(2)
    .all(db)
    .await
    .unwrap();
    let (a, b) = (&mine[0], &mine[1]);
    let free = free_slots(db, 2, "2026-03-06").await;
    let target = free.first().cloned().unwrap_or_else(|| "09:00".to_string());
    json!({
        "to_free": reschedule(db, *a.id.get(), at("2026-03-06", &target)).await,
        "target": target,
        "shift_15": reschedule(db, *b.id.get(), b.starts_at + Duration::minutes(15)).await,
        "onto_other": reschedule(db, *b.id.get(), at("2026-03-06", &target)).await,
        "missing": reschedule(db, 999_999, now()).await,
    })
}

/// C15 free slots per day for one week, two providers.
async fn c15(db: &Db) -> Value {
    let mut out = vec![];
    for day in [
        "2026-03-02",
        "2026-03-03",
        "2026-03-04",
        "2026-03-05",
        "2026-03-06",
    ] {
        let mut row = serde_json::Map::new();
        row.insert("day".into(), json!(day));
        for p in [2_i64, 4] {
            row.insert(format!("p{p}"), json!(free_slots(db, p, day).await.len()));
        }
        out.push(Value::Object(row));
    }
    json!(out)
}

/// C16 deleting rows other rows still point at.
async fn c16(db: &Db) -> Value {
    let busy = Patient::find(Id::new(1), db).await.unwrap();
    let blocked = match busy.destroy(db).await {
        Ok(_) => json!("deleted"),
        Err(e) => err(&e),
    };
    let idle = Patient::new()
        .set(Patient::mrn, "M0900".to_string())
        .set(Patient::name, "Idle".to_string())
        .set(Patient::email, None)
        .set(
            Patient::born_on,
            chrono::NaiveDate::from_ymd_opt(1980, 5, 5).unwrap(),
        )
        .set(Patient::created_at, now())
        .set(Patient::updated_at, now())
        .create(db)
        .await
        .unwrap();
    let gone = match idle.destroy(db).await {
        Ok(_) => json!("deleted"),
        Err(e) => err(&e),
    };
    let provider = Provider::find(Id::new(1), db).await.unwrap();
    let provider_blocked = match provider.destroy(db).await {
        Ok(_) => json!("deleted"),
        Err(e) => err(&e),
    };
    json!({"patient_with_visits": blocked, "idle_patient": gone, "provider_with_slots": provider_blocked,
           "patients": Patient::query().count(db).await.unwrap()})
}
