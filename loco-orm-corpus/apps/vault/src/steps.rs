//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::encryption_context::without_encryption;
use loco_orm::prelude::*;
use loco_orm::Encrypted;
use serde_json::{json, Value};

use crate::schema::{Email, Member, Notes, OldKeyMember, OldNotes, OldSsn, Ssn, Stored};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (unused here; kept for the shared main).
pub static PG: AtomicBool = AtomicBool::new(false);

pub const ALL: &[(&str, Step)] = &[
    ("V01", |db| Box::pin(v01(db))),
    ("V02", |db| Box::pin(v02(db))),
    ("V03", |db| Box::pin(v03(db))),
    ("V04", |db| Box::pin(v04(db))),
    ("V05", |db| Box::pin(v05(db))),
    ("V06", |db| Box::pin(v06(db))),
    ("V07", |db| Box::pin(v07(db))),
    ("V08", |db| Box::pin(v08(db))),
    ("V09", |db| Box::pin(v09(db))),
    ("V10", |db| Box::pin(v10(db))),
    ("V11", |db| Box::pin(v11(db))),
];

fn now() -> Timestamp {
    chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS, 0).unwrap()
}

fn label(e: &Error) -> String {
    e.label().to_string()
}

fn text<S: loco_orm::Scheme>(v: Option<&Encrypted<S>>) -> Option<String> {
    v.map(|e| e.0.clone())
}

/// A member as the application sees it: every encrypted attribute decrypted, `email` the
/// value as written.
fn view(m: &Member) -> Value {
    json!({"id": m.id.get(), "handle": m.handle,
           "email": Email::read(m.email.as_ref(), m.original_email.as_ref()),
           "ssn": text(m.ssn.as_ref()), "notes": text(m.notes.as_ref()), "plan": m.plan})
}

/// [`view`] as Active Record reads it: with `ignore_case` the reader returns `original_email` for
/// an encrypted `email`, so a row encrypted in place without its original reads nil.
async fn seen(db: &Db, m: &Member) -> Value {
    let mut v = view(m);
    if m.original_email.is_none()
        && stored(db, &m.handle)
            .await
            .email
            .is_some_and(|e| e.starts_with("{\"p\""))
    {
        v["email"] = Value::Null;
    }
    v
}

async fn by_handle(db: &Db, handle: &str) -> Member {
    Member::filter(Member::handle.eq(handle))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn stored(db: &Db, handle: &str) -> Stored {
    Stored::filter(Stored::handle.eq(handle))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn add(
    db: &Db,
    handle: &str,
    email: &str,
    ssn: &str,
    notes: Option<&str>,
    plan: &str,
) -> Result<Member, Error> {
    let (folded, original) = Email::pair(email);
    Member::new()
        .set(Member::handle, handle)
        .set(Member::email, Some(folded))
        .set(Member::original_email, Some(original))
        .set(Member::ssn, Some(Encrypted::new(ssn)))
        .set(Member::notes, notes.map(Encrypted::new))
        .set(Member::plan, plan)
        .set(Member::created_at, now())
        .create(db)
        .await
}

fn handles(rows: &[Member]) -> Vec<String> {
    let mut h: Vec<String> = rows.iter().map(|m| m.handle.clone()).collect();
    h.sort();
    h
}

async fn by_ssn(db: &Db, ssn: &str) -> Vec<Member> {
    Member::filter(Member::ssn.in_list(Encrypted::<Ssn>::candidates(ssn)))
        .all(db)
        .await
        .unwrap()
}

async fn by_email(db: &Db, email: &str) -> Vec<Member> {
    Member::filter(Member::email.in_list(Email::queries(email)))
        .all(db)
        .await
        .unwrap()
}

/// V01 three members created through the model; each reads back what was written.
async fn v01(db: &Db) -> Value {
    let zoe = add(
        db,
        "zoe",
        "Zoe.Quinn@Example.com",
        "900-00-0001",
        Some("first note"),
        "pro",
    )
    .await
    .unwrap();
    let yan = add(db, "yan", "yan@example.com", "900-00-0002", None, "free")
        .await
        .unwrap();
    let xia = add(
        db,
        "xia",
        "XIA@Example.com",
        "900-00-0003",
        Some("first note"),
        "free",
    )
    .await
    .unwrap();
    json!({"created": [seen(db, &zoe).await, seen(db, &yan).await, seen(db, &xia).await],
           "reloaded": [seen(db, &by_handle(db, "zoe").await).await, seen(db, &by_handle(db, "xia").await).await]})
}

/// V02 deterministic lookups: one value, a list of values, a miss, and a clear-text legacy row.
async fn v02(db: &Db) -> Value {
    let one = by_ssn(db, "900-00-0002").await;
    let miss = by_ssn(db, "000-00-0000").await;
    let wanted: Vec<Encrypted<Ssn>> = ["900-00-0001", "900-00-0003", "nope"]
        .iter()
        .flat_map(|s| Encrypted::<Ssn>::candidates(s))
        .collect();
    let list = Member::filter(Member::ssn.in_list(wanted))
        .all(db)
        .await
        .unwrap();
    let legacy = by_ssn(db, "100-00-0002").await;
    json!({"one": handles(&one), "miss": handles(&miss), "list": handles(&list), "legacy": handles(&legacy),
           "count": Member::filter(Member::ssn.eq(Encrypted::<Ssn>::new("900-00-0001"))).count(db).await.unwrap()})
}

/// V03 `ignore_case`: any casing finds the row, the original casing comes back.
async fn v03(db: &Db) -> Value {
    let mut found = Vec::new();
    for q in [
        "zoe.quinn@example.com",
        "ZOE.QUINN@EXAMPLE.COM",
        "Zoe.Quinn@Example.com",
        "xia@example.com",
        "nobody@example.com",
    ] {
        let rows = by_email(db, q).await;
        found.push(json!([
            q,
            rows.iter()
                .map(|m| Email::read(m.email.as_ref(), m.original_email.as_ref()))
                .collect::<Vec<_>>()
        ]));
    }
    let legacy_exact = by_email(db, "Ann.Legacy@Example.com").await;
    let legacy_lower = by_email(db, "ann.legacy@example.com").await;
    let legacy_other = by_email(db, "ben@legacy.example").await;
    json!({"found": found, "legacy_exact": handles(&legacy_exact), "legacy_lower": handles(&legacy_lower),
           "legacy_other": handles(&legacy_other)})
}

/// V04 uniqueness on encrypted columns: the unique index sees the ciphertext, which is the same
/// for equal values (and, for `email`, for values that differ only by case).
async fn v04(db: &Db) -> Value {
    let before = Member::query().count(db).await.unwrap();
    let dup_ssn = add(
        db,
        "dup-ssn",
        "dup1@example.com",
        "900-00-0001",
        None,
        "free",
    )
    .await
    .err()
    .map(|e| label(&e));
    let dup_email = add(
        db,
        "dup-email",
        "ZOE.quinn@EXAMPLE.COM",
        "900-00-0099",
        None,
        "free",
    )
    .await
    .err()
    .map(|e| label(&e));
    let dup_handle = add(db, "zoe", "other@example.com", "900-00-0098", None, "free")
        .await
        .err()
        .map(|e| label(&e));
    let ok = add(
        db,
        "fresh",
        "fresh@example.com",
        "900-00-0004",
        Some("fresh"),
        "free",
    )
    .await
    .unwrap();
    json!({"dup_ssn": dup_ssn, "dup_email": dup_email, "dup_handle": dup_handle,
           "created": ok.handle, "delta": Member::query().count(db).await.unwrap() - before})
}

/// V05 what is stored: deterministic columns repeat, random ones do not, nothing is clear text.
async fn v05(db: &Db) -> Value {
    let (zoe, xia, ann) = (
        stored(db, "zoe").await,
        stored(db, "xia").await,
        stored(db, "legacy-ann").await,
    );
    let enc = |v: &Option<String>| v.as_deref().is_some_and(Encrypted::<Ssn>::encrypted);
    json!({"ssn_is_encrypted": enc(&zoe.ssn), "email_is_encrypted": enc(&zoe.email),
           "original_is_encrypted": enc(&zoe.original_email), "notes_is_encrypted": enc(&zoe.notes),
           "same_notes_differ": zoe.notes != xia.notes,
           "notes_decrypt": zoe.notes.as_deref().map(|n| Encrypted::<Notes>::decrypt_text(n).unwrap()),
           "legacy_ssn_clear": ann.ssn, "legacy_ssn_is_encrypted": enc(&ann.ssn),
           "legacy_original": ann.original_email})
}

/// V06 NULL, empty and replaced values: random ciphertext changes on every write.
async fn v06(db: &Db) -> Value {
    let zoe = by_handle(db, "zoe").await;
    let before = stored(db, "zoe").await.notes;
    let zoe = zoe
        .change()
        .set(Member::notes, Some(Encrypted::new("second note")))
        .update(db)
        .await
        .unwrap();
    let after = stored(db, "zoe").await.notes;
    let cleared = zoe
        .change()
        .set(Member::notes, None)
        .update(db)
        .await
        .unwrap();
    let yan = by_handle(db, "yan")
        .await
        .change()
        .set(Member::notes, Some(Encrypted::new("added")))
        .update(db)
        .await
        .unwrap();
    let xia = by_handle(db, "xia")
        .await
        .change()
        .set(Member::notes, Some(Encrypted::new("")))
        .update(db)
        .await
        .unwrap();
    json!({"rewritten": before != after, "second": after.as_deref().map(|n| Encrypted::<Notes>::decrypt_text(n).unwrap()),
           "cleared": seen(db, &cleared).await, "yan": seen(db, &yan).await, "xia": seen(db, &xia).await,
           "null_notes": Member::filter(Member::notes.is_null()).count(db).await.unwrap()})
}

/// V07 clear-text rows written before encryption existed read back and can be queried.
async fn v07(db: &Db) -> Value {
    let mut rows = Vec::new();
    for h in ["legacy-ann", "legacy-ben", "legacy-cy", "legacy-di"] {
        rows.push(seen(db, &by_handle(db, h).await).await);
    }
    let by_plain = by_ssn(db, "100-00-0003").await;
    let by_mixed = by_email(db, "CY@Legacy.Example").await;
    json!({"rows": rows, "by_ssn": handles(&by_plain), "by_email": handles(&by_mixed)})
}

/// V08 `encrypt` converts clear-text rows in place; they stay findable and readable.
async fn v08(db: &Db) -> Value {
    let mut out = Vec::new();
    for h in ["legacy-ann", "legacy-ben"] {
        let m = by_handle(db, h).await;
        let m = m.encrypt(db).await.unwrap();
        let s = stored(db, h).await;
        let enc = |v: &Option<String>| v.as_deref().is_some_and(Encrypted::<Ssn>::encrypted);
        out.push(json!({"handle": h, "view": seen(db, &m).await, "ssn_encrypted": enc(&s.ssn),
                        "email_encrypted": enc(&s.email), "original_encrypted": enc(&s.original_email),
                        "notes_encrypted": enc(&s.notes)}));
    }
    json!({"rows": out, "find_ssn": handles(&by_ssn(db, "100-00-0001").await),
           "find_email": handles(&by_email(db, "ANN.LEGACY@EXAMPLE.COM").await),
           "still_clear": handles(&[by_handle(db, "legacy-cy").await])})
}

/// V09 key rotation: rows written under the old keys are read, found and re-encrypted by the
/// model that lists them as previous schemes.
async fn v09(db: &Db) -> Value {
    for (h, ssn, notes) in [
        ("rot-1", "700-00-0001", Some("rotated")),
        ("rot-2", "700-00-0002", None),
    ] {
        OldKeyMember::new()
            .set(OldKeyMember::handle, h)
            .set(OldKeyMember::ssn, Some(Encrypted::<OldSsn>::new(ssn)))
            .set(OldKeyMember::notes, notes.map(Encrypted::<OldNotes>::new))
            .set(OldKeyMember::plan, "free")
            .set(OldKeyMember::created_at, now())
            .create(db)
            .await
            .unwrap();
    }
    let read = vec![
        seen(db, &by_handle(db, "rot-1").await).await,
        seen(db, &by_handle(db, "rot-2").await).await,
    ];
    let found = by_ssn(db, "700-00-0001").await;
    let old_raw = stored(db, "rot-1").await;
    let rekeyed = by_handle(db, "rot-1").await.encrypt(db).await.unwrap();
    let new_raw = stored(db, "rot-1").await;
    json!({"read": read, "found": handles(&found), 
           "rekeyed": seen(db, &rekeyed).await,
           "ssn_changed": old_raw.ssn != new_raw.ssn,
           "notes_changed": old_raw.notes != new_raw.notes,
           "found_after": handles(&by_ssn(db, "700-00-0001").await)})
}

/// V10 the escape hatch: `without_encryption` reads and writes the stored text as is.
async fn v10(db: &Db) -> Value {
    let raw = without_encryption(async { by_handle(db, "zoe").await }).await;
    let plain = without_encryption(async {
        Member::new()
            .set(Member::handle, "plain-1")
            .set(Member::ssn, Some(Encrypted::new("800-00-0001")))
            .set(Member::notes, Some(Encrypted::new("clear text")))
            .set(Member::plan, "free")
            .set(Member::created_at, now())
            .create(db)
            .await
            .unwrap()
    })
    .await;
    let s = stored(db, "plain-1").await;
    let read_back = by_handle(db, "plain-1").await;
    json!({"raw_is_stored": text(raw.ssn.as_ref()) == stored(db, "zoe").await.ssn,
           "stored_clear": [s.ssn, s.notes], "created_id": plain.id.get(), "read": seen(db, &read_back).await,
           "found": handles(&by_ssn(db, "800-00-0001").await)})
}

/// V11 the table as the application sees it, in id order.
async fn v11(db: &Db) -> Value {
    let all = Member::query()
        .order(Member::id.asc())
        .all(db)
        .await
        .unwrap();
    let pro = Member::filter(Member::plan.eq("pro"))
        .count(db)
        .await
        .unwrap();
    let mut members = Vec::new();
    for m in &all {
        members.push(seen(db, m).await);
    }
    json!({"members": members, "pro": pro})
}
