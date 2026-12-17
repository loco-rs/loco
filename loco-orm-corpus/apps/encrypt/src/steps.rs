//! Encrypt steps EN01..EN15. Every step is portable. Ciphertext bytes are never compared except in EN15.

use std::future::Future;
use std::pin::Pin;

use loco_orm::encryption_context::{protecting_encrypted_data, without_encryption};
use loco_orm::prelude::*;
use loco_orm::Encrypted;
use serde_json::{json, Value};

use crate::schema::{Bio, Email, Nick, OldNote, OldPerson, OldSsn, Person, Ssn, Stored};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("EN01", |db| Box::pin(en01(db))),
    ("EN02", |db| Box::pin(en02(db))),
    ("EN03", |db| Box::pin(en03(db))),
    ("EN04", |db| Box::pin(en04(db))),
    ("EN05", |db| Box::pin(en05(db))),
    ("EN06", |db| Box::pin(en06(db))),
    ("EN07", |db| Box::pin(en07(db))),
    ("EN08", |db| Box::pin(en08(db))),
    ("EN09", |db| Box::pin(en09(db))),
    ("EN10", |db| Box::pin(en10(db))),
    ("EN11", |db| Box::pin(en11(db))),
    ("EN12", |db| Box::pin(en12(db))),
    ("EN13", |db| Box::pin(en13(db))),
    ("EN14", |db| Box::pin(en14(db))),
    ("EN15", |db| Box::pin(en15(db))),
];

fn txt<S: loco_orm::Scheme>(v: Option<&Encrypted<S>>) -> Option<String> {
    v.map(|e| e.0.clone())
}

fn view(p: &Person) -> Value {
    json!({"id": p.id.into_inner(), "name": p.name, "ssn": p.ssn.0,
           "email": Email::read(p.email.as_ref(), p.original_email.as_ref()),
           "nick": txt(p.nick.as_ref()), "bio": p.bio.0, "note": txt(p.note.as_ref())})
}

async fn by_name(db: &Db, name: &str) -> Person {
    Person::filter(Person::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn stored(db: &Db, name: &str) -> Stored {
    Stored::filter(Stored::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

fn names(rows: &[Person]) -> Vec<String> {
    let mut v: Vec<String> = rows.iter().map(|p| p.name.clone()).collect();
    v.sort();
    v
}

async fn add(
    db: &Db,
    name: &str,
    ssn: &str,
    email: &str,
    nick: Option<&str>,
    bio: &str,
    note: Option<&str>,
) -> Result<Person, Error> {
    let (folded, original) = Email::pair(email);
    Person::new()
        .set(Person::name, name)
        .set(Person::ssn, Encrypted::new(ssn))
        .set(Person::email, Some(folded))
        .set(Person::original_email, Some(original))
        .set(Person::nick, nick.map(Encrypted::new))
        .set(Person::bio, Encrypted::new(bio))
        .set(Person::note, note.map(Encrypted::new))
        .create(db)
        .await
}

fn long_bio() -> String {
    "The quick brown fox jumps over the lazy dog. ".repeat(8)
}

/// EN01: create through the model.
async fn en01(db: &Db) -> Value {
    let a = add(
        db,
        "alice",
        "900-00-0001",
        "Alice@Example.com",
        Some("al"),
        "short bio",
        Some("n1"),
    )
    .await
    .unwrap();
    let b = add(
        db,
        "bob",
        "900-00-0002",
        "bob@example.com",
        None,
        &long_bio(),
        None,
    )
    .await
    .unwrap();
    let c = add(
        db,
        "cara",
        "900-00-0003",
        "CARA@Example.com",
        Some("cc"),
        "日本語 ✓ bio",
        Some("n3"),
    )
    .await
    .unwrap();
    json!({"created": [view(&a), view(&b), view(&c)], "reloaded": [view(&by_name(db, "alice").await), view(&by_name(db, "bob").await)]})
}

/// The message shape: top-level keys, header keys and the compression flag.
fn shape(s: &str) -> Value {
    match serde_json::from_str::<Value>(s) {
        Ok(Value::Object(o)) => {
            let mut top: Vec<&String> = o.keys().collect();
            top.sort();
            let header = o.get("h").and_then(Value::as_object);
            let mut hk: Vec<&String> = header.map(|h| h.keys().collect()).unwrap_or_default();
            hk.sort();
            json!({"top": top, "header": hk})
        }
        _ => json!("not a message"),
    }
}

/// EN02: stored message shape.
async fn en02(db: &Db) -> Value {
    let s = stored(db, "alice").await;
    let b = stored(db, "bob").await;
    json!({"ssn": shape(&s.ssn), "bio": shape(&s.bio), "note": shape(s.note.as_deref().unwrap()),
           "long_bio": shape(&b.bio), "legacy_clear": shape(&stored(db, "legacy-ann").await.ssn)})
}

/// The byte length of a base64 text (padding aware).
fn b64_len(p: &str) -> usize {
    p.len() / 4 * 3 - p.chars().rev().take_while(|c| *c == '=').count()
}

fn payload_len(s: &str) -> Value {
    serde_json::from_str::<Value>(s)
        .ok()
        .and_then(|v| v.get("p").and_then(Value::as_str).map(b64_len))
        .map_or(Value::Null, |n| json!(n))
}

/// EN03: decoded payload lengths (AES-GCM keeps the plaintext length; a long value is compressed).
async fn en03(db: &Db) -> Value {
    let a = stored(db, "alice").await;
    let b = stored(db, "bob").await;
    let c = stored(db, "cara").await;
    json!({"ssn": payload_len(&a.ssn), "short_bio": payload_len(&a.bio), "unicode_bio": payload_len(&c.bio),
           "long_bio_shorter_than_plain": payload_len(&b.bio).as_u64().is_some_and(|n| (n as usize) < long_bio().len())})
}

/// EN04: where / find_by on deterministic columns.
async fn en04(db: &Db) -> Value {
    let ssn = |s: &str| Person::filter(Person::ssn.in_list(Encrypted::<Ssn>::candidates(s)));
    let email = |s: &str| Person::filter(Person::email.in_list(Email::queries(s)));
    let nick = |s: &str| Person::filter(Person::nick.in_list(Encrypted::<Nick>::candidates(s)));
    json!({
        "ssn": names(&ssn("900-00-0002").all(db).await.unwrap()),
        "ssn_miss": names(&ssn("000").all(db).await.unwrap()),
        "legacy_ssn": names(&ssn("100-00-0001").all(db).await.unwrap()),
        "email_any_case": names(&email("alice@EXAMPLE.com").all(db).await.unwrap()),
        "email_legacy": names(&email("ben@legacy.example").all(db).await.unwrap()),
        "nick": names(&nick("cc").all(db).await.unwrap()),
        "legacy_nick": names(&nick("annie").all(db).await.unwrap()),
        "count": ssn("900-00-0001").count(db).await.unwrap(),
        "exists": ssn("900-00-0003").exists(db).await.unwrap(),
    })
}

fn errs(r: &Result<Person, Error>) -> Value {
    match r {
        Ok(_) => json!({"ok": true}),
        Err(Error::Validation(e)) => {
            json!({"ok": false, "details": e.details().map(|(a, k, _)| json!([a, k.code()])).collect::<Vec<_>>(),
                                            "full": e.full_messages()})
        }
        Err(other) => json!({"ok": false, "error": other.label()}),
    }
}

/// EN05: uniqueness validations on encrypted attributes.
async fn en05(db: &Db) -> Value {
    let dup_ssn = add(db, "d1", "900-00-0001", "d1@example.com", None, "b", None).await;
    let dup_email = add(
        db,
        "d2",
        "900-00-0050",
        "ALICE@example.COM",
        None,
        "b",
        None,
    )
    .await;
    let dup_nick = add(
        db,
        "d3",
        "900-00-0051",
        "d3@example.com",
        Some("al"),
        "b",
        None,
    )
    .await;
    let nil_nick = add(db, "d4", "900-00-0052", "d4@example.com", None, "b", None).await;
    let nil_nick2 = add(db, "d5", "900-00-0053", "d5@example.com", None, "b", None).await;
    let alice = by_name(db, "alice").await;
    let itself = alice
        .clone()
        .change()
        .set(Person::ssn, Encrypted::new("900-00-0001"))
        .update(db)
        .await
        .map(|_| alice.clone());
    json!({"dup_ssn": errs(&dup_ssn), "dup_email_other_case": errs(&dup_email), "dup_nick": errs(&dup_nick),
           "nil_nick": errs(&nil_nick), "nil_nick_again": errs(&nil_nick2), "self": errs(&itself)})
}

/// EN06: uniqueness against a previous-scheme row and a clear-text row.
async fn en06(db: &Db) -> Value {
    OldPerson::new()
        .set(OldPerson::name, "oldie")
        .set(OldPerson::ssn, Encrypted::<OldSsn>::new("700-00-0001"))
        .set(OldPerson::bio, Encrypted::<Bio>::new("old bio"))
        .set(OldPerson::note, Some(Encrypted::<OldNote>::new("old note")))
        .create(db)
        .await
        .unwrap();
    let vs_old = add(db, "e1", "700-00-0001", "e1@example.com", None, "b", None).await;
    let vs_clear = add(db, "e2", "100-00-0001", "e2@example.com", None, "b", None).await;
    let vs_clear_email = add(
        db,
        "e3",
        "900-00-0060",
        "ann.legacy@example.com",
        None,
        "b",
        None,
    )
    .await;
    json!({"vs_previous_key": errs(&vs_old), "vs_clear_text": errs(&vs_clear), "vs_clear_email": errs(&vs_clear_email)})
}

/// EN07: rotation: old rows read, found, re-encrypted.
async fn en07(db: &Db) -> Value {
    let o = by_name(db, "oldie").await;
    let before = stored(db, "oldie").await;
    let found = Person::filter(Person::ssn.in_list(Encrypted::<Ssn>::candidates("700-00-0001")))
        .all(db)
        .await
        .unwrap();
    let o = o.encrypt(db).await.unwrap();
    let after = stored(db, "oldie").await;
    json!({"read": view(&o), "found": names(&found), "ssn_rewritten": before.ssn != after.ssn, "note_rewritten": before.note != after.note,
           "found_after": names(&Person::filter(Person::ssn.in_list(Encrypted::<Ssn>::candidates("700-00-0001"))).all(db).await.unwrap())})
}

/// EN08: dirty tracking.
async fn en08(db: &Db) -> Value {
    let p = by_name(db, "cara").await;
    let same = p
        .clone()
        .change()
        .set(Person::ssn, Encrypted::new("900-00-0003"))
        .set(Person::note, Some(Encrypted::new("n3")))
        .update_saved(db)
        .await
        .unwrap();
    let p = by_name(db, "cara").await;
    let changed = p
        .clone()
        .change()
        .set(Person::note, Some(Encrypted::new("n3 changed")))
        .update_saved(db)
        .await
        .unwrap();
    json!({"same_value_saved_changes": same.has_saved_changes(), "new_value_saved_changes": changed.has_saved_changes(),
           "note_changed": changed.saved_change_to_attribute(Person::note), "ssn_changed": changed.saved_change_to_attribute(Person::ssn),
           "note": txt(by_name(db, "cara").await.note.as_ref())})
}

/// EN09: nil, empty and blank values.
async fn en09(db: &Db) -> Value {
    let p = add(
        db,
        "blanks",
        "900-00-0070",
        "blanks@example.com",
        Some(""),
        "",
        Some(" "),
    )
    .await;
    let r = p.as_ref().map(view).ok();
    let s = stored(db, "blanks").await;
    let enc = |v: &Option<String>| v.as_deref().map(Encrypted::<Ssn>::encrypted);
    json!({"created": errs(&p), "view": r, "nick_encrypted": enc(&s.nick), "bio_encrypted": Encrypted::<Ssn>::encrypted(&s.bio),
           "note_encrypted": enc(&s.note), "nil_note_is_null": stored(db, "bob").await.note.is_none()})
}

/// EN10: without_encryption and protecting_encrypted_data.
async fn en10(db: &Db) -> Value {
    let raw = without_encryption(async { by_name(db, "alice").await }).await;
    let is_ct = Encrypted::<Ssn>::encrypted(&raw.ssn.0);
    let protected = protecting_encrypted_data(async {
        let p = by_name(db, "alice").await;
        let write = p
            .clone()
            .change()
            .set(Person::note, Some(Encrypted::new("x")))
            .update(db)
            .await;
        (Encrypted::<Ssn>::encrypted(&p.ssn.0), write.is_err())
    })
    .await;
    json!({"raw_read_is_ciphertext": is_ct, "protected_read_is_ciphertext": protected.0, "protected_write_refused": protected.1,
           "plain_read_after": by_name(db, "alice").await.ssn.0})
}

/// EN11: predicates and ciphertext_for.
async fn en11(db: &Db) -> Value {
    let s = stored(db, "alice").await;
    let ct = Encrypted::<Ssn>::ciphertext_for("900-00-0001").unwrap();
    json!({"stored_is_encrypted": Encrypted::<Ssn>::encrypted(&s.ssn), "clear_is_encrypted": Encrypted::<Ssn>::encrypted("plain"),
           "ciphertext_for_is_encrypted": Encrypted::<Ssn>::encrypted(&ct), "ciphertext_for_matches_stored": ct == s.ssn,
           "ciphertext_for_bio_differs_each_time": Encrypted::<Bio>::ciphertext_for("x").unwrap() != Encrypted::<Bio>::ciphertext_for("x").unwrap(),
           "decrypts_back": Encrypted::<Ssn>::decrypt_text(&ct).unwrap()})
}

/// EN12: equal plaintext.
async fn en12(db: &Db) -> Value {
    let (a, b) = (stored(db, "alice").await, stored(db, "bob").await);
    add(
        db,
        "twin",
        "900-00-0080",
        "twin@example.com",
        None,
        "short bio",
        Some("n1"),
    )
    .await
    .unwrap();
    let t = stored(db, "twin").await;
    json!({"det_same_for_same_plaintext": Encrypted::<Ssn>::ciphertext_for("900-00-0001").unwrap() == a.ssn,
           "det_differs_for_other": a.ssn != b.ssn,
           "random_bio_differs": t.bio != a.bio, "random_note_differs": t.note != a.note,
           "same_plain": by_name(db, "twin").await.bio.0 == by_name(db, "alice").await.bio.0})
}

/// EN13: the people as the application sees them.
async fn en13(db: &Db) -> Value {
    let all = Person::query().order(Person::id).all(db).await.unwrap();
    json!(all.iter().map(view).collect::<Vec<_>>())
}

/// EN14: counts.
async fn en14(db: &Db) -> Value {
    json!({"people": Person::query().count(db).await.unwrap(),
           "encrypted_ssn": Stored::query().all(db).await.unwrap().iter().filter(|s| Encrypted::<Ssn>::encrypted(&s.ssn)).count(),
           "clear_ssn": Stored::query().all(db).await.unwrap().iter().filter(|s| !Encrypted::<Ssn>::encrypted(&s.ssn)).count()})
}

/// EN15: the stored deterministic ciphertext of one person (EXPECTED_DIFF until D1838).
async fn en15(db: &Db) -> Value {
    let s = stored(db, "alice").await;
    json!({"ssn": s.ssn, "email": s.email, "nick": s.nick})
}
