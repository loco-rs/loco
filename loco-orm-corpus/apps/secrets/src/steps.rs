//! Secrets steps SC01..SC14. Every step is portable.

use indexmap::IndexMap;
use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::count_distinct;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{AsText, Encrypted, Serialized};
use serde_json::{json, Value};

use crate::schema::{Account, Email, OldAccount, OldRecovery, Stored, Tier, Token};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("SC01", |db| Box::pin(sc01(db))),
    ("SC02", |db| Box::pin(sc02(db))),
    ("SC03", |db| Box::pin(sc03(db))),
    ("SC04", |db| Box::pin(sc04(db))),
    ("SC05", |db| Box::pin(sc05(db))),
    ("SC06", |db| Box::pin(sc06(db))),
    ("SC07", |db| Box::pin(sc07(db))),
    ("SC08", |db| Box::pin(sc08(db))),
    ("SC09", |db| Box::pin(sc09(db))),
    ("SC10", |db| Box::pin(sc10(db))),
    ("SC11", |db| Box::pin(sc11(db))),
    ("SC12", |db| Box::pin(sc12(db))),
    ("SC13", |db| Box::pin(sc13(db))),
    ("SC14", |db| Box::pin(sc14(db))),
    ("SC15", |db| Box::pin(sc15(db))),
];

fn names(rows: &[Account]) -> Vec<String> {
    let mut h: Vec<String> = rows.iter().map(|a| a.name.clone()).collect();
    h.sort();
    h
}

fn view(a: &Account) -> Value {
    json!({"id": a.id.get(), "name": a.name, "token": a.token.0, "tier": a.tier.0,
           "email": Email::read(a.email.as_ref(), a.original_email.as_ref()),
           "pin": a.pin.as_ref().map(|p| p.0.clone()),
           "recovery": a.recovery.as_ref().map(|p| p.0.clone())})
}

async fn by_name(db: &Db, name: &str) -> Account {
    Account::filter(Account::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn by_token(db: &Db, t: &str) -> Vec<Account> {
    Account::filter(Account::token.in_list(Encrypted::<Token>::candidates(t)))
        .all(db)
        .await
        .unwrap()
}

async fn by_email(db: &Db, e: &str) -> Vec<Account> {
    Account::filter(Account::email.in_list(Email::queries(e)))
        .all(db)
        .await
        .unwrap()
}

async fn add(
    db: &Db,
    name: &str,
    token: &str,
    tier: &str,
    email: &str,
    pin: Option<&str>,
) -> Result<Account, Error> {
    let (folded, original) = Email::pair(email);
    Account::new()
        .set(Account::name, name)
        .set(Account::token, Encrypted::new(token))
        .set(Account::tier, Encrypted::new(tier))
        .set(Account::email, Some(folded))
        .set(Account::original_email, Some(original))
        .set(Account::pin, pin.map(Encrypted::new))
        .create(db)
        .await
}

/// SC01: five accounts through the model.
async fn sc01(db: &Db) -> Value {
    let mut made = vec![];
    for (n, t, tier, e, p) in [
        ("alice", "tok-a1", "pro", "Alice@Example.com", Some("1234")),
        ("bob", "tok-b2", "basic", "bob@example.com", Some("1234")),
        ("cara", "tok-c3", "pro", "CARA@Example.com", None),
        ("dina", "tok-d4", "basic", "dina@example.com", Some("9999")),
        ("eli", "tok-e5", "basic", "eli@example.com", Some("0000")),
    ] {
        made.push(view(&add(db, n, t, tier, e, p).await.unwrap()));
    }
    json!({"created": made, "reloaded": [view(&by_name(db, "alice").await), view(&by_name(db, "cara").await)]})
}

/// SC02: deterministic lookups.
async fn sc02(db: &Db) -> Value {
    let one = by_token(db, "tok-b2").await;
    let miss = by_token(db, "nope").await;
    let wanted: Vec<Encrypted<Token>> = ["tok-a1", "tok-e5", "zzz"]
        .iter()
        .flat_map(|s| Encrypted::<Token>::candidates(s))
        .collect();
    let list = Account::filter(Account::token.in_list(wanted))
        .all(db)
        .await
        .unwrap();
    let legacy = by_token(db, "tok-legacy-2").await;
    json!({"one": names(&one), "miss": names(&miss), "list": names(&list), "legacy": names(&legacy),
           "count": Account::filter(Account::token.eq(Encrypted::<Token>::new("tok-a1"))).count(db).await.unwrap()})
}

/// SC03: ignore_case.
async fn sc03(db: &Db) -> Value {
    let mut found = vec![];
    for q in [
        "alice@example.com",
        "ALICE@EXAMPLE.COM",
        "cara@example.com",
        "nobody@example.com",
    ] {
        let rows = by_email(db, q).await;
        found.push(json!([
            q,
            rows.iter()
                .map(|a| Email::read(a.email.as_ref(), a.original_email.as_ref()))
                .collect::<Vec<_>>()
        ]));
    }
    let legacy = by_email(db, "ann.legacy@example.com").await;
    json!({"found": found, "legacy": names(&legacy)})
}

/// SC04: group by a deterministic encrypted column.
async fn sc04(db: &Db) -> Value {
    let rows: Vec<(Encrypted<Tier>, i64)> = Account::query()
        .group(Account::tier)
        .select((Account::tier, count()))
        .all(db)
        .await
        .unwrap();
    let mut out: Vec<(String, i64)> = rows.into_iter().map(|(t, n)| (t.0, n)).collect();
    out.sort();
    json!(out)
}

/// SC05: pluck, distinct, count distinct.
async fn sc05(db: &Db) -> Value {
    let tokens: Vec<(Id<Account>, Encrypted<Token>, Encrypted<Tier>)> = Account::query()
        .order(Account::id)
        .select((Account::id, Account::token, Account::tier))
        .all(db)
        .await
        .unwrap();
    let tiers: Vec<Encrypted<Tier>> = Account::query()
        .distinct()
        .select(Account::tier)
        .all(db)
        .await
        .unwrap();
    let mut tiers: Vec<String> = tiers.into_iter().map(|t| t.0).collect();
    tiers.sort();
    let n: i64 = Account::query()
        .select(count_distinct(Account::tier))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"pluck": tokens.iter().map(|(i, t, r)| json!([i.get(), t.0, r.0])).collect::<Vec<_>>(), "tiers": tiers, "distinct": n})
}

/// SC06: where.not and exists.
async fn sc06(db: &Db) -> Value {
    // Rails' `where.not(tier: "basic")` is not extended with the clear-text value (extended_deterministic_queries.rb:96-106
    // patches only `where` / `exists?` / `find_by`), so only the encrypted form is compared.
    let not_basic = Account::filter(!Account::tier.eq(Encrypted::<Tier>::new("basic")))
        .all(db)
        .await
        .unwrap();
    let has_pro = Account::filter(Account::tier.in_list(Encrypted::<Tier>::candidates("pro")))
        .exists(db)
        .await
        .unwrap();
    let has_gold = Account::filter(Account::tier.in_list(Encrypted::<Tier>::candidates("gold")))
        .exists(db)
        .await
        .unwrap();
    json!({"not_basic": names(&not_basic), "has_pro": has_pro, "has_gold": has_gold})
}

/// SC07: update a deterministic column, then update_all.
async fn sc07(db: &Db) -> Value {
    let bob = by_name(db, "bob").await;
    bob.change()
        .set(Account::token, Encrypted::new("tok-b2-new"))
        .update(db)
        .await
        .unwrap();
    let old = by_token(db, "tok-b2").await;
    let new = by_token(db, "tok-b2-new").await;
    let n = Account::filter(Account::tier.in_list(Encrypted::<Tier>::candidates("basic")))
        .change()
        .set(Account::tier, Encrypted::new("free"))
        .update_all(db)
        .await
        .unwrap();
    let free = Account::filter(Account::tier.in_list(Encrypted::<Tier>::candidates("free")))
        .all(db)
        .await
        .unwrap();
    json!({"old": names(&old), "new": names(&new), "updated": n, "free": names(&free)})
}

/// SC08: duplicate unique deterministic value.
async fn sc08(db: &Db) -> Value {
    let before = Account::query().count(db).await.unwrap();
    let r = add(db, "dup", "tok-a1", "pro", "dup@example.com", None).await;
    let after = Account::query().count(db).await.unwrap();
    json!({"error": r.err().map(|e| e.label().to_string()), "before": before, "after": after})
}

/// SC09: a row written under the previous key.
async fn sc09(db: &Db) -> Value {
    OldAccount::new()
        .set(OldAccount::name, "oldie")
        .set(OldAccount::token, Encrypted::new("tok-old-1"))
        .set(OldAccount::tier, Encrypted::new("legacy"))
        .set(
            OldAccount::recovery,
            Some(Encrypted::<OldRecovery>::new("blue heron")),
        )
        .create(db)
        .await
        .unwrap();
    let a = by_name(db, "oldie").await;
    json!({"recovery": a.recovery.as_ref().map(|r| r.0.clone()), "token_found": names(&by_token(db, "tok-old-1").await)})
}

async fn stored(db: &Db, name: &str) -> Stored {
    Stored::filter(Stored::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

fn map(pairs: &[(&str, &str)]) -> IndexMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// SC10: serialized Hash.
async fn sc10(db: &Db) -> Value {
    let a = by_name(db, "alice").await;
    let before = a.prefs.as_ref().map(|p| p.0 .0.clone());
    let a = a
        .change()
        .set(
            Account::prefs,
            Some(AsText(Serialized(map(&[
                ("units", "metric"),
                ("tz", "UTC"),
            ])))),
        )
        .update(db)
        .await
        .unwrap();
    let set = a.prefs.as_ref().map(|p| p.0 .0.clone());
    let a = a
        .change()
        .set(
            Account::prefs,
            Some(AsText(Serialized(map(&[("units", "imperial")])))),
        )
        .update(db)
        .await
        .unwrap();
    let raw = stored(db, "alice").await.prefs;
    json!({"null_reads": before, "set": set, "replaced": a.prefs.as_ref().map(|p| p.0 .0.clone()),
           "raw": raw.map(|s| serde_json::from_str::<Value>(&s).unwrap())})
}

/// SC11: store accessors (theme, lang).
async fn sc11(db: &Db) -> Value {
    let a = by_name(db, "cara").await;
    let mut p = a
        .profile
        .as_ref()
        .map(|p| p.0 .0.clone())
        .unwrap_or_default();
    p.insert("theme".into(), "dark".into());
    p.insert("lang".into(), "fr".into());
    a.change()
        .set(Account::profile, Some(AsText(Serialized(p))))
        .update(db)
        .await
        .unwrap();
    let a = by_name(db, "cara").await;
    let mut p = a
        .profile
        .as_ref()
        .map(|p| p.0 .0.clone())
        .unwrap_or_default();
    p.insert("theme".into(), "light".into());
    a.change()
        .set(Account::profile, Some(AsText(Serialized(p))))
        .update(db)
        .await
        .unwrap();
    let a = by_name(db, "cara").await;
    let p = a
        .profile
        .as_ref()
        .map(|p| p.0 .0.clone())
        .unwrap_or_default();
    json!({"theme": p.get("theme"), "lang": p.get("lang"), "other": p.get("zzz"),
           "raw": stored(db, "cara").await.profile.map(|s| serde_json::from_str::<Value>(&s).unwrap())})
}

/// SC12: filter_attributes.
async fn sc12(db: &Db) -> Value {
    let a = by_name(db, "alice").await;
    json!({"token": loco_orm::filter::attribute_for_inspect(&a, Account::token),
           "pin": loco_orm::filter::attribute_for_inspect(&a, Account::pin),
           "name": loco_orm::filter::attribute_for_inspect(&a, Account::name),
           "filters": Account::filter_attributes()})
}

/// SC13: random column, equal plaintexts, distinct ciphertexts.
async fn sc13(db: &Db) -> Value {
    let pins = Account::filter(Account::pin.is_not_null()).all(db).await;
    let _ = pins;
    let rows: Vec<Stored> = Stored::query().order(Stored::id).all(db).await.unwrap();
    let a = by_name(db, "alice").await;
    let b = by_name(db, "bob").await;
    let (sa, sb) = (stored(db, "alice").await.pin, stored(db, "bob").await.pin);
    json!({"same_plain": a.pin.as_ref().map(|p| &p.0) == b.pin.as_ref().map(|p| &p.0),
           "different_cipher": sa != sb, "rows": rows.len()})
}

/// SC14: final view.
async fn sc14(db: &Db) -> Value {
    let rows = Account::query().order(Account::id).all(db).await.unwrap();
    json!(rows.iter().map(view).collect::<Vec<_>>())
}

/// SC15: the stored form of deterministic ciphertext (token, tier, email) of one account. Equal plaintext must give
/// equal ciphertext on both sides once key derivation matches Rails (D1838); EXPECTED_DIFF in corpus_diff.py tracks it.
async fn sc15(db: &Db) -> Value {
    let s = stored(db, "alice").await;
    json!({"token": s.token, "tier": s.tier, "email": s.email})
}
