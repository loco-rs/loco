//! Workload steps of the library app. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use chrono::Duration;
use loco_orm::expr::{avg_decimal, count_of, row_number, sum, Window};
use loco_orm::prelude::*;
use loco_orm::sql::{cast, extract, DatePart};
use serde_json::{json, Value};

use crate::schema::{
    Author, Authorship, BookCopy, Branch, Fine, Loan, Patron, Reservation, Title,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("L01", |db| Box::pin(l01(db))),
    ("L02", |db| Box::pin(l02(db))),
    ("L03", |db| Box::pin(l03(db))),
    ("L04", |db| Box::pin(l04(db))),
    ("L05", |db| Box::pin(l05(db))),
    ("L06", |db| Box::pin(l06(db))),
    ("L07", |db| Box::pin(l07(db))),
    ("L08", |db| Box::pin(l08(db))),
    ("L09", |db| Box::pin(l09(db))),
    ("L10", |db| Box::pin(l10(db))),
    ("L11", |db| Box::pin(l11(db))),
    ("L12", |db| Box::pin(l12(db))),
    ("L13", |db| Box::pin(l13(db))),
    ("L14", |db| Box::pin(l14(db))),
    ("L15", |db| Box::pin(l15(db))),
    ("L16", |db| Box::pin(l16(db))),
    ("L17", |db| Box::pin(l17(db))),
    ("L18", |db| Box::pin(l18(db))),
    ("L19", |db| Box::pin(l19(db))),
];

pub fn now() -> Timestamp {
    "2026-03-01T12:00:00Z".parse().unwrap()
}

fn today() -> Date {
    now().date_naive()
}

fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
    )
}

fn err(e: &loco_orm::Error) -> Value {
    json!({ "error": e.label() })
}

/// L01 open loans per branch (grouped count over two joins).
async fn l01(db: &Db) -> Value {
    let rows: Vec<(String, i64)> = Loan::query()
        .join_on::<BookCopy, _, _>(Loan::copy_id.eq(BookCopy::id.raw()))
        .join_on::<Branch, _, _>(BookCopy::branch_id.eq(Branch::id.raw()))
        .filter(Loan::returned_at.is_null())
        .group_by(Branch::code)
        .select((Branch::code, count_of(Loan::id)))
        .order_by(Branch::code)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(c, n)| json!({"branch": c, "open": n}))
        .collect::<Vec<_>>())
}

/// L02 overdue loans: total and the ten oldest.
async fn l02(db: &Db) -> Value {
    let overdue = Loan::returned_at.is_null() & Loan::due_on.lt(today());
    let total = Loan::filter(overdue.clone()).count(db).await.unwrap();
    let rows: Vec<(i64, String, String, Date)> = Loan::query()
        .join_on::<Patron, _, _>(Loan::patron_id.eq(Patron::id.raw()))
        .join_on::<BookCopy, _, _>(Loan::copy_id.eq(BookCopy::id.raw()))
        .join_on::<Title, _, _>(BookCopy::title_id.eq(Title::id.raw()))
        .filter(overdue)
        .select((Loan::id.raw(), Patron::card_no, Title::title, Loan::due_on))
        .order_by((Loan::due_on, Loan::id))
        .limit(10)
        .all(db)
        .await
        .unwrap();
    json!({
        "total": total,
        "oldest": rows.iter().map(|(id, card, title, due)| json!({
            "loan": id, "card": card, "title": title, "days": today().signed_duration_since(*due).num_days()
        })).collect::<Vec<_>>()
    })
}

/// Check `barcode` out to `card` in one transaction.
async fn checkout(db: &Db, card: &str, barcode: &str) -> Value {
    let r = db
        .transaction(async |tx| {
            let Some(p) = Patron::filter(Patron::card_no.eq(card)).first(tx).await? else {
                return Ok::<_, loco_orm::Error>(Err("patron_missing"));
            };
            if p.status != "active" {
                return Ok(Err("patron_not_active"));
            }
            let Some(c) = BookCopy::filter(BookCopy::barcode.eq(barcode)).first(tx).await? else {
                return Ok(Err("copy_missing"));
            };
            if c.status != "available" {
                return Ok(Err("conflict"));
            }
            let loan = Loan::new()
                .copy_id(*c.id.get())
                .patron_id(*p.id.get())
                .loaned_at(now())
                .due_on(today() + Duration::days(21))
                .renewals(0)
                .create(tx)
                .await?;
            c.change().status("on_loan".to_string()).update(tx).await?;
            Ok(Ok(loan.due_on.to_string()))
        })
        .await;
    match r {
        Ok(Ok(due)) => json!({"due": due}),
        Ok(Err(label)) => json!({"error": label}),
        Err(e) => err(&e),
    }
}

/// L03 checkout rules, and the partial unique index as the last line of defence.
async fn l03(db: &Db) -> Value {
    let ok = checkout(db, "P0001", "C-00002").await;
    let again = checkout(db, "P0002", "C-00002").await;
    let suspended = checkout(db, "P0013", "C-00003").await;
    let missing = checkout(db, "P9999", "C-00003").await;
    // bypass the application check: a second open loan for a copy that is out
    let held: i64 = Loan::filter(Loan::returned_at.is_null())
        .order_by(Loan::id)
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .copy_id;
    let dup = match Loan::new()
        .copy_id(held)
        .patron_id(1)
        .loaned_at(now())
        .due_on(today() + Duration::days(21))
        .renewals(0)
        .create(db)
        .await
    {
        Ok(_) => json!("created"),
        Err(e) => err(&e),
    };
    let open = Loan::filter(Loan::returned_at.is_null()).count(db).await.unwrap();
    json!({"ok": ok, "again": again, "suspended": suspended, "missing": missing, "dup": dup, "open": open})
}

/// Return `loan_id`, charging 0.25 a day late capped at the copy's price.
async fn checkin(db: &Db, loan_id: i64) -> Value {
    let r = db
        .transaction(async |tx| {
            let loan = Loan::filter(Loan::id.eq(Id::new(loan_id))).first(tx).await?;
            let Some(loan) = loan else {
                return Ok::<_, loco_orm::Error>(Err("not_found"));
            };
            if loan.returned_at.is_some() {
                return Ok(Err("conflict"));
            }
            let copy = BookCopy::find(Id::new(loan.copy_id), tx).await?;
            let days = today().signed_duration_since(loan.due_on).num_days().max(0);
            let fine = (Decimal::new(days * 25, 2)).min(copy.price);
            loan.clone().change().returned_at(Some(now())).update(tx).await?;
            copy.change().status("available".to_string()).update(tx).await?;
            let mut out = json!({"days_late": days, "fine": Value::Null});
            if fine > Decimal::ZERO {
                Fine::new()
                    .loan_id(loan_id)
                    .amount(fine)
                    .paid(false)
                    .create(tx)
                    .await?;
                let p = Patron::find(Id::new(loan.patron_id), tx).await?;
                let total = p.fines + fine;
                p.change().fines(total).update(tx).await?;
                out = json!({"days_late": days, "fine": dec(fine, 2), "patron_fines": dec(total, 2)});
            }
            Ok(Ok(out))
        })
        .await;
    match r {
        Ok(Ok(v)) => v,
        Ok(Err(label)) => json!({"error": label}),
        Err(e) => err(&e),
    }
}

/// L04 check in an overdue loan, an on-time loan and one already returned.
async fn l04(db: &Db) -> Value {
    let late = Loan::filter(Loan::returned_at.is_null() & Loan::due_on.lt(today()))
        .order_by(Loan::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let ontime = Loan::filter(Loan::returned_at.is_null() & Loan::due_on.ge(today()))
        .order_by(Loan::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let back = Loan::filter(Loan::returned_at.is_not_null())
        .order_by(Loan::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({
        "late": checkin(db, *late.id.get()).await,
        "ontime": checkin(db, *ontime.id.get()).await,
        "returned": checkin(db, *back.id.get()).await,
        "missing": checkin(db, 999_999).await,
    })
}

/// L05 renewal rules over the first six open loans.
async fn l05(db: &Db) -> Value {
    let loans = Loan::filter(Loan::returned_at.is_null())
        .order_by(Loan::id)
        .limit(6)
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    for l in loans {
        let result = db
            .transaction(async |tx| {
                if l.due_on < today() {
                    return Ok::<_, loco_orm::Error>("overdue");
                }
                if l.renewals >= 2 {
                    return Ok("limit");
                }
                let copy = BookCopy::find(Id::new(l.copy_id), tx).await?;
                let waiting = Reservation::filter(
                    Reservation::title_id.eq(copy.title_id) & Reservation::status.eq("pending"),
                )
                .exists(tx)
                .await?;
                if waiting {
                    return Ok("reserved");
                }
                l.clone()
                    .change()
                    .renewals(l.renewals + 1)
                    .due_on(l.due_on + Duration::days(14))
                    .update(tx)
                    .await?;
                Ok("renewed")
            })
            .await
            .unwrap();
        out.push(json!({"loan": *l.id.get(), "result": result}));
    }
    json!(out)
}

/// L06 the reservation queue of the most requested title, ranked by a window function.
async fn l06(db: &Db) -> Value {
    let top: Vec<(i64, i64)> = Reservation::filter(Reservation::status.eq("pending"))
        .group_by(Reservation::title_id)
        .select((Reservation::title_id, count_of(Reservation::id)))
        .order_by((count_of(Reservation::id).desc(), Reservation::title_id))
        .limit(1)
        .all(db)
        .await
        .unwrap();
    let (title, n) = top[0];
    let rows: Vec<(i64, i64, i64)> = Reservation::filter(
        Reservation::title_id.eq(title) & Reservation::status.eq("pending"),
    )
    .select((
        Reservation::id.raw(),
        Reservation::patron_id,
        row_number().over(Window::new().order_by((Reservation::placed_at, Reservation::id))),
    ))
    .order_by((Reservation::placed_at, Reservation::id))
    .all(db)
    .await
    .unwrap();
    json!({"title": title, "waiting": n, "queue": rows.iter().map(|(id, p, pos)| json!({"id": id, "patron": p, "pos": pos})).collect::<Vec<_>>()})
}

/// L07 most borrowed titles (having on a count, ordered by the aggregate).
async fn l07(db: &Db) -> Value {
    let rows: Vec<(i64, String, i64)> = Loan::query()
        .join_on::<BookCopy, _, _>(Loan::copy_id.eq(BookCopy::id.raw()))
        .join_on::<Title, _, _>(BookCopy::title_id.eq(Title::id.raw()))
        .group_by((Title::id, Title::title))
        .having(count_of(Loan::id).ge(4))
        .select((Title::id.raw(), Title::title, count_of(Loan::id)))
        .order_by((count_of(Loan::id).desc(), Title::id))
        .limit(5)
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(|(id, t, n)| json!({"title": id, "name": t, "loans": n})).collect::<Vec<_>>())
}

/// L08 a patron with the loans preloaded.
async fn l08(db: &Db) -> Value {
    let p = Patron::filter(Patron::card_no.eq("P0003"))
        .with(Patron::loans)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let loans = p.loans();
    json!({
        "loans": loans.len(),
        "open": loans.iter().filter(|l| l.returned_at.is_none()).count(),
        "renewals": loans.iter().map(|l| l.renewals as i64).sum::<i64>(),
    })
}

/// L09 authors with at least three titles (join over the composite-key table).
async fn l09(db: &Db) -> Value {
    let rows: Vec<(i64, String, i64)> = Author::query()
        .join_on::<Authorship, _, _>(Authorship::author_id.eq(Author::id.raw()))
        .group_by((Author::id, Author::name))
        .having(count_of(Authorship::title_id).ge(3))
        .select((Author::id.raw(), Author::name, count_of(Authorship::title_id)))
        .order_by((count_of(Authorship::title_id).desc(), Author::id))
        .limit(8)
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(|(id, n, c)| json!({"author": id, "name": n, "titles": c})).collect::<Vec<_>>())
}

/// L10 case-insensitive title search.
async fn l10(db: &Db) -> Value {
    let rows: Vec<(i64, String)> = Title::filter(Title::title.ilike("%war%"))
        .select((Title::id.raw(), Title::title))
        .order_by((Title::published_year, Title::id))
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(|(id, t)| json!({"id": id, "title": t})).collect::<Vec<_>>())
}

/// L11 delete a patron with history (restricted) and one without.
async fn l11(db: &Db) -> Value {
    let with_loans = Loan::query().order_by(Loan::id).first(db).await.unwrap().unwrap();
    let busy = Patron::find(Id::new(with_loans.patron_id), db).await.unwrap();
    let blocked = match busy.delete(db).await {
        Ok(_) => json!("deleted"),
        Err(e) => err(&e),
    };
    let idle = Patron::new()
        .branch_id(1)
        .card_no("P0900".to_string())
        .name("Idle Patron".to_string())
        .email(None)
        .status("active".to_string())
        .joined_on(today())
        .fines(Decimal::ZERO)
        .create(db)
        .await
        .unwrap();
    let card = idle.card_no.clone();
    let gone = match idle.delete(db).await {
        Ok(_) => json!("deleted"),
        Err(e) => err(&e),
    };
    json!({"blocked": blocked, "idle": card, "gone": gone, "patrons": Patron::query().count(db).await.unwrap()})
}

/// L12 pay every unpaid fine of the first patron who owes (bulk update through a subquery).
async fn l12(db: &Db) -> Value {
    let first = Fine::filter(Fine::paid.eq(false))
        .order_by(Fine::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let loan = Loan::find(Id::new(first.loan_id), db).await.unwrap();
    let pid = loan.patron_id;
    let mine = || Fine::loan_id.in_query(Loan::filter(Loan::patron_id.eq(pid)).select(Loan::id.raw()));
    let before: Option<Decimal> = Fine::filter(mine() & Fine::paid.eq(false))
        .select(sum(Fine::amount))
        .one(db)
        .await
        .unwrap();
    let paid = Fine::filter(mine() & Fine::paid.eq(false))
        .change()
        .paid(true)
        .update_all(db)
        .await
        .unwrap();
    let p = Patron::find(Id::new(pid), db).await.unwrap();
    p.change().fines(Decimal::ZERO).update(db).await.unwrap();
    let after = Fine::filter(mine() & Fine::paid.eq(false)).count(db).await.unwrap();
    json!({"patron": pid, "paid": paid, "before": dec(before.unwrap_or_default(), 2), "unpaid_after": after})
}

/// L13 upsert a patron by card number, twice.
async fn l13(db: &Db) -> Value {
    for (card, name) in [("P0005", "Renamed Five"), ("P0500", "Brand New")] {
        Patron::upsert(
            Patron::new()
                .branch_id(1)
                .card_no(card.to_string())
                .name(name.to_string())
                .email(None)
                .status("active".to_string())
                .joined_on(today())
                .fines(Decimal::ZERO),
        )
        .on_conflict(Patron::card_no)
        .set(Patron::name, name.to_string())
        .set(Patron::updated_at, now())
        .run(db)
        .await
        .unwrap();
    }
    let names: Vec<String> = Patron::filter(Patron::card_no.in_list(["P0005", "P0500"]))
        .select(Patron::name)
        .order_by(Patron::card_no)
        .all(db)
        .await
        .unwrap();
    json!({"names": names, "patrons": Patron::query().count(db).await.unwrap()})
}

/// L14 typed JSON column: the first six titles' subjects (SQL NULL prints null).
async fn l14(db: &Db) -> Value {
    let rows = Title::filter(Title::id.le(Id::new(6))).order_by(Title::id).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|t| json!({"id": *t.id.get(), "subjects": t.subjects.as_ref().map(|j| &j.0)}))
        .collect::<Vec<_>>())
}

/// L15 patrons by month of joining (date part in a group by).
async fn l15(db: &Db) -> Value {
    let month = || cast::<i64, _>(extract(DatePart::Month, Patron::joined_on));
    let rows: Vec<(Option<i64>, i64)> = Patron::query()
        .group_by(month())
        .select((month(), count_of(Patron::id)))
        .order_by(month())
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(|(m, n)| json!({"month": m.unwrap_or(0), "patrons": n})).collect::<Vec<_>>())
}

/// L16 NULL placement in an ascending order: each dialect's default, as ActiveRecord leaves it.
async fn l16(db: &Db) -> Value {
    let rows: Vec<(String, Option<String>)> = Patron::query()
        .select((Patron::card_no, Patron::email))
        .order_by((Patron::email, Patron::id))
        .limit(8)
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(|(c, e)| json!({"card": c, "email": e})).collect::<Vec<_>>())
}

/// L17 constraint errors: a CHECK on a status, a CHECK on an amount, a unique pair, a foreign key.
async fn l17(db: &Db) -> Value {
    let bad_status = Patron::new()
        .branch_id(1)
        .card_no("P0901".to_string())
        .name("Bad".to_string())
        .email(None)
        .status("bogus".to_string())
        .joined_on(today())
        .fines(Decimal::ZERO)
        .create(db)
        .await;
    let zero_fine = Fine::new()
        .loan_id(1)
        .amount(Decimal::ZERO)
        .paid(false)
        .create(db)
        .await;
    let first = Reservation::query().order_by(Reservation::id).first(db).await.unwrap().unwrap();
    let dup_reservation = Reservation::new()
        .title_id(first.title_id)
        .patron_id(first.patron_id)
        .placed_at(now())
        .status("pending".to_string())
        .create(db)
        .await;
    let orphan = Loan::new()
        .copy_id(999_999)
        .patron_id(1)
        .loaned_at(now())
        .due_on(today())
        .renewals(0)
        .create(db)
        .await;
    let label = |r: Result<_, loco_orm::Error>| -> Value {
        match r {
            Ok(_) => json!("created"),
            Err(e) => err(&e),
        }
    };
    json!({
        "bad_status": label(bad_status.map(|_| ())),
        "zero_fine": label(zero_fine.map(|_| ())),
        "dup_reservation": label(dup_reservation.map(|_| ())),
        "orphan_loan": label(orphan.map(|_| ())),
    })
}

/// L18 average copy price per branch (decimal average, two places).
async fn l18(db: &Db) -> Value {
    let rows: Vec<(String, Option<Decimal>, i64)> = BookCopy::query()
        .join_on::<Branch, _, _>(BookCopy::branch_id.eq(Branch::id.raw()))
        .group_by(Branch::code)
        .select((Branch::code, avg_decimal(BookCopy::price), count_of(BookCopy::id)))
        .order_by(Branch::code)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(c, a, n)| json!({"branch": c, "avg_price": a.map(|a| dec(a, 2)), "copies": n}))
        .collect::<Vec<_>>())
}

/// L19 a page of titles by name with the total and the distinct languages.
async fn l19(db: &Db) -> Value {
    let page: Vec<(i64, String)> = Title::query()
        .select((Title::id.raw(), Title::title))
        .order_by((Title::title, Title::id))
        .limit(7)
        .offset(14)
        .all(db)
        .await
        .unwrap();
    let total = Title::query().count(db).await.unwrap();
    let langs: Vec<String> = Title::query()
        .select(Title::language)
        .distinct()
        .order_by(Title::language)
        .all(db)
        .await
        .unwrap();
    json!({"total": total, "page": page.iter().map(|(i, t)| json!({"id": i, "title": t})).collect::<Vec<_>>(), "languages": langs})
}
