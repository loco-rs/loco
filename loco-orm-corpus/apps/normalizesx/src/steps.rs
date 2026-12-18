//! Normalizesx steps N01..N14 (D2001): `normalizes` with a blank result, `apply_to_nil`, `normalize_value_for`,
//! the finders normalising their argument, an encrypted attribute, and writes that skip the model.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Encrypted;
use serde_json::{json, Value};

use crate::schema::{Ssn, User};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "N01" => n01, "N02" => n02, "N03" => n03, "N04" => n04, "N05" => n05, "N06" => n06,
    "N07" => n07, "N08" => n08, "N09" => n09, "N10" => n10, "N11" => n11, "N12" => n12,
    "N13" => n13, "N14" => n14,
}

fn row(u: &User) -> Value {
    json!([u.id.into_inner(), u.email, u.phone, u.nickname, u.code])
}

async fn find(id: i64, db: &Db) -> User {
    User::find(Id::from(id), db).await.unwrap()
}

async fn raw_col(id: i64, col: &str, db: &Db) -> Option<String> {
    let r: (Option<String>,) = raw::query(&format!("SELECT {col} FROM users WHERE id = {id}"))
        .one(db)
        .await
        .unwrap();
    r.0
}

async fn ids(q: Query<User>, db: &Db) -> Vec<i64> {
    q.order(User::id)
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect()
}

/// N01 create with messy input, read back.
async fn n01(db: &Db) -> Value {
    let u = User::new()
        .set(User::email, " ANN2@Example.COM ")
        .set(User::phone, Some("(555) 100-5".to_owned()))
        .set(User::nickname, Some("  Nick ".to_owned()))
        .set(User::code, "z9")
        .create(db)
        .await
        .unwrap();
    row(&find(u.id.into_inner(), db).await)
}

/// N02 an assignment is normalized at once.
async fn n02(_db: &Db) -> Value {
    let u = User::new()
        .set(User::email, "  X@Y.Z ")
        .set(User::phone, Some("1-2-3".to_owned()))
        .set(User::nickname, Some(" nn ".to_owned()))
        .set(User::code, "ab");
    json!({
        "email": u.attribute(User::email), "phone": u.attribute(User::phone),
        "nickname": u.attribute(User::nickname), "code": u.attribute(User::code),
    })
}

/// N03 `normalize_value_for`.
async fn n03(_db: &Db) -> Value {
    json!({
        "email": User::normalize_email("  A@B.C "),
        "phone": User::normalize_phone("abc"),
        "phone_digits": User::normalize_phone("(1) 22"),
        "nickname_nil": User::normalize_nickname(None::<String>),
        "nickname": User::normalize_nickname(Some(" z ".to_owned())),
        "code": User::normalize_code("q"),
    })
}

/// N04 a value that normalizes to nothing is NULL.
async fn n04(db: &Db) -> Value {
    let u = User::new()
        .set(User::email, "n4@x")
        .set(User::phone, Some("---".to_owned()))
        .set(User::nickname, Some("n".to_owned()))
        .set(User::code, "c")
        .create(db)
        .await
        .unwrap();
    json!({"phone": u.phone, "stored": raw_col(u.id.into_inner(), "phone", db).await})
}

/// N05 `apply_to_nil` off: a nil is not normalized.
async fn n05(db: &Db) -> Value {
    let u = User::new()
        .set(User::email, "n5@x")
        .set(User::phone, None::<String>)
        .set(User::nickname, Some("n".to_owned()))
        .set(User::code, "c")
        .create(db)
        .await
        .unwrap();
    json!({"phone": u.phone, "stored": raw_col(u.id.into_inner(), "phone", db).await})
}

/// N06 `apply_to_nil` on: an assigned nil is normalized; a column never assigned stays NULL.
async fn n06(db: &Db) -> Value {
    let explicit = User::new()
        .set(User::email, "n6@x")
        .set(User::nickname, None::<String>)
        .set(User::code, "c")
        .create(db)
        .await
        .unwrap();
    let omitted = User::new()
        .set(User::email, "n6b@x")
        .set(User::code, "c")
        .create(db)
        .await
        .unwrap();
    json!({
        "explicit": explicit.nickname, "explicit_stored": raw_col(explicit.id.into_inner(), "nickname", db).await,
        "omitted": omitted.nickname, "omitted_stored": raw_col(omitted.id.into_inner(), "nickname", db).await,
        "normalize_value_for_nil": User::normalize_nickname(None::<String>),
    })
}

/// N07 finders normalize their argument.
async fn n07(db: &Db) -> Value {
    json!({
        "where": ids(User::filter(User::email.eq(" BOB@example.COM ")), db).await,
        "find_by": User::filter(User::email.eq(" Ann@Example.com")).first(db).await.unwrap().map(|u| u.id.into_inner()),
        "exists": User::filter(User::email.eq(" CLEO@example.com ")).exists(db).await.unwrap(),
        "exists_miss": User::filter(User::email.eq("nobody@example.com")).exists(db).await.unwrap(),
        "code": ids(User::filter(User::code.eq("b2")), db).await,
    })
}

/// N08 lists and negations.
async fn n08(db: &Db) -> Value {
    json!({
        "list": ids(User::filter(User::code.in_list(["a1", "b2"])), db).await,
        "not_list": ids(User::filter(User::code.not_in_list(["a1", "b2"])), db).await,
        "not_one": ids(User::filter(User::code.ne("d4")), db).await,
    })
}

/// N09 a blank argument that normalizes to nil finds the NULLs.
async fn n09(db: &Db) -> Value {
    json!({
        "blank_phone": ids(User::filter(User::phone.eq("--")), db).await,
        "nil_phone": ids(User::filter(User::phone.is_null()), db).await,
    })
}

/// N10 a nil argument is `IS NULL` even with `apply_to_nil`; a value is normalized.
async fn n10(db: &Db) -> Value {
    json!({
        "nil_nickname": ids(User::filter(User::nickname.is_null()), db).await,
        "anon": ids(User::filter(User::nickname.eq("anon")), db).await,
        "padded": ids(User::filter(User::nickname.eq("  cl ")), db).await,
    })
}

/// N11 an update is normalized.
async fn n11(db: &Db) -> Value {
    find(2, db)
        .await
        .change()
        .set(User::email, "  NEW@X.Org ")
        .set(User::code, "zz")
        .update(db)
        .await
        .unwrap();
    row(&find(2, db).await)
}

/// N12 an assignment that normalizes to the stored value is no change.
async fn n12(db: &Db) -> Value {
    let u = find(1, db).await;
    let same = u
        .change()
        .set(User::email, " ANN@example.com ")
        .has_changes_to_save();
    let c = u.change().set(User::email, " other@example.com ");
    let changes: Vec<Value> = c
        .changes()
        .iter()
        .map(|ch| json!([ch.column().name(), ch.was(User::email), ch.now(User::email)]))
        .collect();
    json!({"same": same, "different": c.has_changes_to_save(), "changes": changes})
}

/// N13 an encrypted attribute, normalized: stored encrypted, found by the plain or the dashed value.
async fn n13(db: &Db) -> Value {
    let u = User::new()
        .set(User::email, "ssn@x")
        .set(User::code, "s")
        .set(User::ssn, Some(Encrypted::<Ssn>::new("111-22-3333")))
        .create(db)
        .await
        .unwrap();
    let id = u.id.into_inner();
    json!({
        "value": find(id, db).await.ssn.map(|s| s.0),
        "found": ids(User::filter(User::ssn.eq(Encrypted::<Ssn>::new("111-22-3333"))), db).await,
        "found_plain": ids(User::filter(User::ssn.eq(Encrypted::<Ssn>::new("111223333"))), db).await,
        "missing": ids(User::filter(User::ssn.eq(Encrypted::<Ssn>::new("999-99-9999"))), db).await,
        "raw_present": raw_col(id, "ssn", db).await.is_some(),
    })
}

/// N14 `update_all` goes through the type: it normalizes.
async fn n14(db: &Db) -> Value {
    User::filter(User::id.eq(Id::from(3)))
        .change()
        .set(User::code, "lower")
        .set(User::email, "  UP@X ")
        .update_all(db)
        .await
        .unwrap();
    row(&find(3, db).await)
}
