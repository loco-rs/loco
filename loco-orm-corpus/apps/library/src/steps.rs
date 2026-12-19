//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::{avg_decimal, count, count_distinct, sum};
use loco_orm::prelude::*;
use loco_orm::LikePattern;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::schema::{Authorship, Book, Copy, Hold, Loan, Member};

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
    ("L20", |db| Box::pin(l20(db))),
    ("L21", |db| Box::pin(l21(db))),
];

fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn day(s: &str) -> Date {
    Date::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn today() -> Date {
    day("2026-03-01")
}

/// L01 catalog: titles with their copy counts, by title.
async fn l01(db: &Db) -> Value {
    let rows = Book::all(db).await.unwrap();
    let mut v: Vec<_> = rows
        .iter()
        .map(|b| json!({"title": b.title, "copies": b.copies_count, "published": b.published_on.map(|d| d.to_string())}))
        .collect();
    v.sort_by(|a, b| a["title"].as_str().cmp(&b["title"].as_str()));
    Value::Array(v)
}

/// L02 shelf availability: copies on the shelf per book, only books with >= 1, by count desc then title.
async fn l02(db: &Db) -> Value {
    let rows: Vec<(String, i64)> = Copy::query()
        .joins(Copy::book)
        .filter(Copy::status.eq("shelf"))
        .group(Book::title)
        .having(count().ge(1))
        .select((Book::title, count()))
        .order(count().desc())
        .order(Book::title)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(t, n)| json!({"title": t, "n": n}))
        .collect::<Vec<_>>())
}

/// L03 overdue loans as of 2026-03-01, oldest due first, with member names.
async fn l03(db: &Db) -> Value {
    let rows: Vec<(Id<Loan>, String, Date)> = Loan::query()
        .joins(Loan::member)
        .filter(Loan::returned_at.is_null() & Loan::due_on.lt(today()))
        .select((Loan::id, Member::name, Loan::due_on))
        .order(Loan::due_on)
        .order(Loan::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(i, n, d)| json!({"loan": i.get(), "member": n, "due": d.to_string()}))
        .collect::<Vec<_>>())
}

/// L04 members by email, NULLs last, ties by card.
async fn l04(db: &Db) -> Value {
    let rows = Member::query()
        .order(Member::email.asc().nulls_last())
        .order(Member::card_no)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|m| json!([m.card_no, m.email]))
        .collect::<Vec<_>>())
}

/// L05 fine aggregates over all loans.
async fn l05(db: &Db) -> Value {
    let total = Loan::query().sum(Loan::fine, db).await.unwrap();
    let max = Loan::query().maximum(Loan::fine, db).await.unwrap();
    let readers: i64 = Loan::query()
        .select(count_distinct(Loan::member_id))
        .one(db)
        .await
        .unwrap();
    let paid: Option<Decimal> = Loan::filter(Loan::fine.gt(Decimal::ZERO))
        .select(sum(Loan::fine))
        .one(db)
        .await
        .unwrap();
    json!({"total": dec(total.unwrap_or_default(), 2), "max": max.map(|d| dec(d, 2)),
           "readers": readers, "fined_sum": paid.map(|d| dec(d, 2))})
}

/// L06 composite-key find, present and absent.
async fn l06(db: &Db) -> Value {
    let hit = Authorship::find((Id::new(2), Id::new(3)), db)
        .await
        .map(|a| a.position);
    let miss = Authorship::find((Id::new(2), Id::new(99)), db).await;
    json!({"hit": hit.ok(), "miss": miss.err().map(|e| e.label().to_string())})
}

/// L07 checkout copy 2 for member 1 (who has 2 open loans; limit 3), then copy 5 refused.
async fn l07(db: &Db) -> Value {
    async fn checkout(db: &Db, copy: i64, member: i64) -> Result<i64, String> {
        db.transaction(async |tx| {
            let open =
                Loan::filter(Loan::member_id.eq(Id::new(member)) & Loan::returned_at.is_null())
                    .count(tx)
                    .await?;
            if open >= 3 {
                return Ok(Err("conflict".to_string()));
            }
            let c = Copy::find(Id::new(copy), tx).await?;
            if c.status != "shelf" {
                return Ok(Err("conflict".to_string()));
            }
            let book_id = c.book_id;
            c.change().set(Copy::status, "loaned").update(tx).await?;
            let loan = Loan::new()
                .set(Loan::copy_id, Id::new(copy))
                .set(Loan::member_id, Id::new(member))
                .set(Loan::loaned_at, loco_rs_now())
                .set(Loan::due_on, day("2026-03-15"))
                .set(Loan::fine, Decimal::ZERO)
                .create(tx)
                .await?;
            Book::filter(Book::id.eq(book_id))
                .change()
                .set(Book::loans_count, Book::loans_count + 1)
                .update_all(tx)
                .await?;
            Ok(Ok(*loan.id.get()))
        })
        .await
        .map_err(|e: Error| e.label().to_string())
        .and_then(|r| r)
    }
    let a = checkout(db, 2, 1).await;
    let b = checkout(db, 5, 1).await;
    let counts = Book::query()
        .order(Book::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|b| b.loans_count)
        .collect::<Vec<_>>();
    json!({"first": a, "second": b, "loans_counts": counts})
}

fn loco_rs_now() -> Timestamp {
    chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS, 0).unwrap()
}

/// L08 return loan 1 (due 2026-02-15, returned 2026-03-01): 14 days late at 0.25 = 3.50.
async fn l08(db: &Db) -> Value {
    let r: Result<(String, String), String> = db
        .transaction(async |tx| {
            let loan = Loan::find(Id::new(1), tx).await?;
            let late = (today() - loan.due_on).num_days().max(0);
            let fine = Decimal::new(25, 2) * Decimal::from(late);
            loan.clone()
                .change()
                .set(Loan::returned_at, loco_rs_now())
                .set(Loan::fine, fine)
                .update(tx)
                .await?;
            Copy::find(loan.copy_id, tx)
                .await?
                .change()
                .set(Copy::status, "shelf")
                .update(tx)
                .await?;
            Member::filter(Member::id.eq(loan.member_id))
                .change()
                .set(Member::balance, Member::balance + fine)
                .update_all(tx)
                .await?;
            let m = Member::find(loan.member_id, tx).await?;
            Ok((dec(fine, 2), dec(m.balance, 2)))
        })
        .await
        .map_err(|e: Error| e.label().to_string());
    json!(r.map(|(f, b)| json!({"fine": f, "balance": b})))
}

/// L09 duplicate hold -> unique_violation; cancel and re-place works.
async fn l09(db: &Db) -> Value {
    let dup = Hold::new()
        .set(Hold::book_id, Id::new(1))
        .set(Hold::member_id, Id::new(3))
        .set(Hold::placed_at, loco_rs_now())
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let gone = Hold::filter(Hold::book_id.eq(Id::new(1)) & Hold::member_id.eq(Id::new(3)))
        .delete_all(db)
        .await
        .unwrap();
    let again = Hold::new()
        .set(Hold::book_id, Id::new(1))
        .set(Hold::member_id, Id::new(3))
        .set(Hold::placed_at, loco_rs_now())
        .create(db)
        .await
        .is_ok();
    let n = Hold::filter(Hold::book_id.eq(Id::new(1)))
        .count(db)
        .await
        .unwrap();
    json!({"dup": dup, "deleted": gone, "again": again, "holds_on_1": n})
}

/// L10 optimistic lock: two readers of member 2, second loses with `stale`.
async fn l10(db: &Db) -> Value {
    let a = Member::find(Id::new(2), db).await.unwrap();
    let b = Member::find(Id::new(2), db).await.unwrap();
    a.change()
        .set(Member::name, "Bobby")
        .update(db)
        .await
        .unwrap();
    let lost = b
        .change()
        .set(Member::name, "Rob")
        .update(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let m = Member::find(Id::new(2), db).await.unwrap();
    json!({"lost": lost, "name": m.name, "version": m.lock_version})
}

/// L11 upsert members by card number: update an existing one, insert a new one, ignore a third.
async fn l11(db: &Db) -> Value {
    let m = |card: &str, name: &str| {
        Member::new()
            .set(Member::card_no, card)
            .set(Member::name, name)
            .set(Member::email, None::<String>)
            .set(Member::joined_on, today())
            .set(Member::balance, Decimal::ZERO)
            .set(Member::active, true)
    };
    Member::upsert(m("C-003", "Carol Renamed"))
        .on_conflict(Member::card_no)
        .update(Member::name)
        .run(db)
        .await
        .unwrap();
    Member::upsert(m("C-100", "New Reader"))
        .on_conflict(Member::card_no)
        .update_all_columns()
        .run(db)
        .await
        .unwrap();
    Member::upsert(m("C-001", "Ignored"))
        .on_conflict(Member::card_no)
        .ignore()
        .run(db)
        .await
        .unwrap();
    let rows = Member::query()
        .order(Member::card_no)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.card_no, r.name, r.email]))
        .collect::<Vec<_>>())
}

/// L12 deletes: book with copies refused (foreign_key_violation); unused author deleted;
/// delete_all unfiltered refused; bulk update_all counts.
async fn l12(db: &Db) -> Value {
    let book = Book::find(Id::new(1), db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let ann = crate::schema::Author::find(Id::new(6), db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .is_ok();
    let unfiltered = Loan::query()
        .delete_all(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let n = Copy::filter(Copy::status.eq("shelf"))
        .change()
        .set(Copy::status, "lost")
        .update_all(db)
        .await
        .unwrap();
    let lost = Copy::filter(Copy::status.eq("lost"))
        .count(db)
        .await
        .unwrap();
    json!({"book": book, "ann_deleted": ann, "unfiltered": unfiltered, "updated": n, "lost": lost})
}

/// L13 title search with LIKE metacharacters and unicode, case-sensitive ordering by title.
async fn l13(db: &Db) -> Value {
    let pct = Book::filter(Book::title.like(LikePattern::new("100\\%%").escape('\\')))
        .order(Book::title)
        .all(db)
        .await
        .unwrap();
    let under = Book::filter(Book::title.like(LikePattern::new("%a\\_S%").escape('\\')))
        .all(db)
        .await
        .unwrap();
    let uni = Book::filter(Book::title.like("%Crème"))
        .all(db)
        .await
        .unwrap();
    let names: Vec<_> = Member::query()
        .order(Member::name)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.name)
        .collect();
    json!({"pct": pct.iter().map(|b| b.title.clone()).collect::<Vec<_>>(),
           "under": under.iter().map(|b| b.title.clone()).collect::<Vec<_>>(),
           "uni": uni.iter().map(|b| b.title.clone()).collect::<Vec<_>>(),
           "names": names})
}

/// L14 batches: member balances summed in batches of 2, in id order.
async fn l14(db: &Db) -> Value {
    let mut sizes = vec![];
    let mut total = Decimal::ZERO;
    Member::query()
        .batch_size(2)
        .find_in_batches(db, async |batch: Vec<Member>| {
            sizes.push(batch.len());
            total += batch.iter().map(|m| m.balance).sum::<Decimal>();
            Ok(())
        })
        .await
        .unwrap();
    json!({"sizes": sizes, "total": dec(total, 2)})
}

/// L15 eager load: copies of every book (barcodes sorted), books in id order.
async fn l15(db: &Db) -> Value {
    let books = Book::query()
        .order(Book::id)
        .includes(Book::copies)
        .all(db)
        .await
        .unwrap();
    json!(books
        .iter()
        .map(|b| {
            let mut codes: Vec<_> = b.copies().iter().map(|c| c.barcode.clone()).collect();
            codes.sort();
            json!([b.title, codes])
        })
        .collect::<Vec<_>>())
}

/// L16 relation predicates: books with a loaned copy; members with an unreturned loan.
async fn l16(db: &Db) -> Value {
    let loaned: Vec<String> = Book::filter(Book::copies.any(Copy::status.eq("loaned")))
        .order(Book::title)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|b| b.title)
        .collect();
    let busy = Member::filter(Member::loans.any(Loan::returned_at.is_null()))
        .order(Member::card_no)
        .count(db)
        .await
        .unwrap();
    let any_overdue = Loan::filter(Loan::due_on.lt(today()) & Loan::returned_at.is_null())
        .exists(db)
        .await
        .unwrap();
    json!({"loaned": loaned, "busy_members": busy, "any_overdue": any_overdue})
}

/// L17 average balance over members with a positive balance, 4 places.
async fn l17(db: &Db) -> Value {
    let avg: Option<Decimal> = Member::filter(Member::balance.gt(Decimal::ZERO))
        .select(avg_decimal(Member::balance))
        .one(db)
        .await
        .unwrap();
    let min = Member::query()
        .minimum(Member::joined_on, db)
        .await
        .unwrap();
    json!({"avg": avg.map(|d| dec(d, 4)), "first_joined": min.map(|d| d.to_string())})
}

/// L18 pagination and NULL ordering: published desc, NULLs first, then title; page 2 of size 3.
async fn l18(db: &Db) -> Value {
    let page = Book::query()
        .order(Book::published_on.desc().nulls_first())
        .order(Book::title)
        .offset(3)
        .limit(3)
        .all(db)
        .await
        .unwrap();
    json!(page
        .iter()
        .map(|b| json!([b.title, b.published_on.map(|d| d.to_string())]))
        .collect::<Vec<_>>())
}

/// L19 rollback: a transaction that creates a member then fails leaves nothing behind.
async fn l19(db: &Db) -> Value {
    let before = Member::query().count(db).await.unwrap();
    let r: Result<(), Error> = db
        .transaction(async |tx| {
            Member::new()
                .set(Member::card_no, "C-900")
                .set(Member::name, "Ghost")
                .set(Member::email, None::<String>)
                .set(Member::joined_on, today())
                .set(Member::balance, Decimal::ZERO)
                .set(Member::active, true)
                .create(tx)
                .await?;
            Copy::find(Id::new(9999), tx).await?;
            Ok(())
        })
        .await;
    let after = Member::query().count(db).await.unwrap();
    json!({"err": r.err().map(|e| e.label().to_string()), "before": before, "after": after})
}

/// L20 case-insensitive match: Latin and non-ASCII names.
async fn l20(db: &Db) -> Value {
    let a = Member::filter(Member::name.ilike("%CAROL%"))
        .count(db)
        .await
        .unwrap();
    let b = Member::filter(Member::name.ilike("%élodie%"))
        .count(db)
        .await
        .unwrap();
    let c = Member::filter(Member::name.ilike("%ÅNGSTRÖM%"))
        .count(db)
        .await
        .unwrap();
    json!({"ascii": a, "accent_lower": b, "accent_upper": c})
}

/// L21 distinct readers with an open loan, and a missing find_by.
async fn l21(db: &Db) -> Value {
    let ids: Vec<Id<Member>> = Loan::filter(Loan::returned_at.is_null())
        .select(Loan::member_id)
        .distinct()
        .order(Loan::member_id)
        .all(db)
        .await
        .unwrap();
    let none = Member::find_by(Member::card_no.eq("nope"), db)
        .await
        .unwrap();
    json!({"readers": ids.iter().map(|i| *i.get()).collect::<Vec<_>>(), "none": none.is_none()})
}
