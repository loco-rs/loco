//! Workload steps. Each returns the JSON `value` of CONVENTIONS section 3.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;
use loco_orm::Encrypted;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("N01", |db| Box::pin(n01(db))),
    ("N02", |db| Box::pin(n02(db))),
    ("N03", |db| Box::pin(n03(db))),
    ("N04", |db| Box::pin(n04(db))),
    ("N05", |db| Box::pin(n05(db))),
    ("N06", |db| Box::pin(n06(db))),
    ("N07", |db| Box::pin(n07(db))),
    ("N08", |db| Box::pin(n08(db))),
    ("N09", |db| Box::pin(n09(db))),
];

fn label(e: &Error) -> String {
    match e {
        Error::NotFound { .. } => "not_found".into(),
        Error::Validation(_) => "validation".into(),
        Error::UniqueViolation(_) => "unique_violation".into(),
        other => format!("{other}"),
    }
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn row(u: &User) -> Value {
    json!({"id": u.id.get(), "email": u.email, "name": u.name, "nickname": u.nickname, "phone": u.phone,
           "first": u.first_name, "last": u.last_name, "country": u.country})
}

/// N01 every normalizer runs on create (several attributes, nullable ones included).
async fn n01(db: &Db) -> Value {
    let u = User::new()
        .email("  Grace@Example.ORG ")
        .name("  Grace   Brewster\tHopper ")
        .phone("+1 (555) 010-0101")
        .first_name("  gRACE ")
        .last_name("hopper")
        .country(" us ")
        .create(db)
        .await
        .unwrap();
    let blank = User::new()
        .email("blank@example.org")
        .name("B")
        .phone("no digits")
        .first_name("b")
        .last_name("b")
        .country("   ")
        .create(db)
        .await
        .unwrap();
    json!({"messy": row(&u), "to_null": row(&blank)})
}

/// N02 a changeset normalizes; writing a value that normalizes to the stored one changes nothing.
async fn n02(db: &Db) -> Value {
    let ada = User::find(Id::new(1), db).await.unwrap();
    let same = ada
        .change()
        .email("  ADA@example.org ")
        .update(db)
        .await
        .unwrap();
    let moved = same.change().name(" Ada   King ").update(db).await.unwrap();
    json!({"same_updated_at": ts(same.updated_at), "same_email": same.email, "moved": row(&moved), "moved_updated_at": ts(moved.updated_at)})
}

/// N03 finders compare with the normalized value.
async fn n03(db: &Db) -> Value {
    let by_find = User::find_by(User::email.eq("  LINUS@Example.org"), db)
        .await
        .unwrap()
        .map(|u| *u.id.get());
    let by_filter = User::filter(User::email.eq(" Ada@Example.org "))
        .ids(db)
        .await
        .unwrap();
    let in_list = User::filter(User::email.in_list(["  ADA@example.org", "LINUS@example.org "]))
        .order_by(User::id)
        .ids(db)
        .await
        .unwrap();
    let ne = User::filter(User::email.ne(" ADA@example.org"))
        .order_by(User::id)
        .ids(db)
        .await
        .unwrap();
    let by_phone = User::filter(User::phone.eq("555-1234"))
        .ids(db)
        .await
        .unwrap();
    json!({"find_by": by_find, "filter": by_filter.iter().map(|i| *i.get()).collect::<Vec<_>>(),
           "in_list": in_list.iter().map(|i| *i.get()).collect::<Vec<_>>(),
           "ne": ne.iter().map(|i| *i.get()).collect::<Vec<_>>(), "phone": by_phone.iter().map(|i| *i.get()).collect::<Vec<_>>()})
}

/// N04 `normalize_value_for`.
async fn n04(_db: &Db) -> Value {
    json!({"email": User::normalize_email(" X@Y.Z ".to_owned()), "name": User::normalize_name("a   b".to_owned()),
           "phone": User::normalize_phone("(1) 2".to_owned()), "country": User::normalize_country(" ".to_owned())})
}

/// N05 uniqueness is checked on the normalized value; a row nobody normalized is not matched.
async fn n05(db: &Db) -> Value {
    let dup = User::new()
        .email(" ADA@example.org")
        .name("x")
        .first_name("x")
        .last_name("x")
        .create(db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let legacy = User::new()
        .email("legacy@example.org")
        .name("x")
        .first_name("x")
        .last_name("x")
        .create(db)
        .await
        .map(|u| *u.id.get())
        .map_err(|e| label(&e));
    json!({"dup": dup.err(), "legacy_twin": legacy.ok().is_some()})
}

/// N06 bulk writes normalize too (Rails' normalizes decorates the attribute type).
async fn n06(db: &Db) -> Value {
    let n = User::filter(User::id.eq(Id::new(3)))
        .change()
        .country("  de ")
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let ins = User::insert_many([User::new()
        .email(" BULK@Example.org ")
        .name(" b  k ")
        .first_name("bulk")
        .last_name("k")])
    .run(db)
    .await
    .unwrap();
    let bulk = User::find_by(User::email.eq("bulk@example.org"), db)
        .await
        .unwrap()
        .map(|u| row(&u));
    let three = User::find(Id::new(3), db).await.unwrap();
    json!({"update_all": n, "insert_many": ins, "bulk": bulk, "country": three.country})
}

/// N07 rows read from the database are not normalized.
async fn n07(db: &Db) -> Value {
    let legacy = User::find(Id::new(2), db).await.unwrap();
    let miss = User::find_by(User::email.eq(" Legacy@Example.org "), db)
        .await
        .unwrap()
        .map(|u| *u.id.get());
    json!({"raw_email": legacy.email, "raw_name": legacy.name, "raw_first": legacy.first_name, "raw_country": legacy.country, "miss": miss})
}

/// N09 `encrypts :tax_id, deterministic: true` with `normalizes`: the normalized value is encrypted,
/// so a differently written equal value finds the row and the stored text is one ciphertext.
async fn n09(db: &Db) -> Value {
    let a = User::new()
        .email("tax1@example.org")
        .name("t")
        .first_name("t")
        .last_name("t")
        .tax_id(Encrypted::<Det>::new("12-34-56"))
        .create(db)
        .await
        .unwrap();
    let b = User::new()
        .email("tax2@example.org")
        .name("t")
        .first_name("t")
        .last_name("t")
        .tax_id(Encrypted::<Det>::new("123456"))
        .create(db)
        .await
        .unwrap();
    let dashed = User::filter(User::tax_id.eq(Encrypted::<Det>::new("12-34-56")))
        .order_by(User::id)
        .ids(db)
        .await
        .unwrap();
    let plain = User::filter(User::tax_id.eq(Encrypted::<Det>::new("123456")))
        .order_by(User::id)
        .ids(db)
        .await
        .unwrap();
    let stored: Vec<(String,)> = loco_orm::raw::query::<(String,)>(
        "SELECT tax_id FROM users WHERE email LIKE 'tax%@example.org' ORDER BY id",
    )
    .all(db)
    .await
    .unwrap();
    json!({"read": [a.tax_id.map(|t| t.0), b.tax_id.map(|t| t.0)],
           "dashed": dashed.iter().map(|i| *i.get()).collect::<Vec<_>>(), "plain": plain.iter().map(|i| *i.get()).collect::<Vec<_>>(),
           "same_ciphertext": stored[0].0 == stored[1].0, "encrypted": stored.iter().all(|s| Encrypted::<Det>::is_encrypted(&s.0))})
}

/// N08 `apply_to_nil: true`: an explicit nil goes through the normalizer, an unset attribute does not.
async fn n08(db: &Db) -> Value {
    let base = || User::new().name("n").first_name("n").last_name("n");
    let unset = base().email("n1@example.org").create(db).await.unwrap();
    let nil = base()
        .email("n2@example.org")
        .nickname(None::<String>)
        .create(db)
        .await
        .unwrap();
    let padded = base()
        .email("n3@example.org")
        .nickname("  x ")
        .create(db)
        .await
        .unwrap();
    let cleared = padded
        .change()
        .nickname(None::<String>)
        .update(db)
        .await
        .unwrap();
    let null_rows = User::filter(User::nickname.is_null())
        .order_by(User::id)
        .ids(db)
        .await
        .unwrap();
    json!({"unset": unset.nickname, "nil": nil.nickname, "padded": padded.nickname,
           "cleared": cleared.nickname, "value_for_nil": User::normalize_nickname(None::<String>),
           "null_rows": null_rows.iter().map(|i| *i.get()).collect::<Vec<_>>()})
}
