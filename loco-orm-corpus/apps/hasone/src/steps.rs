//! Workload steps. Each returns the JSON `value` of CONVENTIONS section 3.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::Graph;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("H01", |db| Box::pin(h01(db))),
    ("H02", |db| Box::pin(h02(db))),
    ("H03", |db| Box::pin(h03(db))),
    ("H04", |db| Box::pin(h04(db))),
    ("H05", |db| Box::pin(h05(db))),
    ("H06", |db| Box::pin(h06(db))),
    ("H07", |db| Box::pin(h07(db))),
    ("H08", |db| Box::pin(h08(db))),
    ("H09", |db| Box::pin(h09(db))),
    ("H10", |db| Box::pin(h10(db))),
];

fn key<T>(k: Option<Id<T>>) -> Value {
    json!(k.map(|k| *k.get()))
}

async fn profiles(db: &Db) -> Value {
    let rows = Profile::query().order(Profile::id).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|p| json!([p.id.get(), key(p.account_id), p.bio]))
        .collect::<Vec<_>>())
}

/// H01 `create_profile` on an account that has one: the old one is nullified (`dependent: :nullify`).
async fn h01(db: &Db) -> Value {
    let a = Account::find(Id::new(1), db).await.unwrap();
    let (new, _old) = a
        .assoc(Account::profile)
        .create(Profile::new().set(Profile::bio, "two"), db)
        .await
        .map(|p| (p.bio, ()))
        .unwrap();
    json!({"new": new, "profiles": profiles(db).await})
}

/// H02 replacing a `dependent: :destroy` has_one destroys the old one.
async fn h02(db: &Db) -> Value {
    let a = Account::find(Id::new(1), db).await.unwrap();
    a.assoc(Account::badge)
        .create(Badge::new().set(Badge::label, "y"), db)
        .await
        .unwrap();
    let rows = Badge::query().order(Badge::id).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|b| json!([b.id.get(), key(b.account_id), b.label]))
        .collect::<Vec<_>>())
}

/// H03 replacing a `dependent: :delete` has_one deletes the old row.
async fn h03(db: &Db) -> Value {
    let a = Account::find(Id::new(1), db).await.unwrap();
    a.assoc(Account::note)
        .create(Note::new().set(Note::text, "y"), db)
        .await
        .unwrap();
    let rows = Note::query().order(Note::id).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|n| json!([n.id.get(), key(n.account_id), n.text]))
        .collect::<Vec<_>>())
}

/// H04 replacing a `restrict_with_error` has_one: the new one is created, the old one let go.
async fn h04(db: &Db) -> Value {
    let a = Account::find(Id::new(3), db).await.unwrap();
    let created = a
        .assoc(Account::guard)
        .create(Guard::new().set(Guard::text, "g2"), db)
        .await
        .map(|g| g.text)
        .map_err(|e| format!("{e}"));
    let rows = Guard::query().order(Guard::id).all(db).await.unwrap();
    json!({"created": created.ok(), "guards": rows.iter().map(|g| json!([g.id.get(), key(g.account_id), g.text])).collect::<Vec<_>>()})
}

/// H05 destroying the owner of a `restrict_with_error` has_one is refused with Rails' message.
async fn h05(db: &Db) -> Value {
    let a = Account::find(Id::new(3), db).await.unwrap();
    let r = a.destroy(db).await;
    let message = match &r {
        Err(Error::Validation(v)) => v.full_messages(),
        Err(other) => vec![format!("{other}")],
        Ok(()) => vec![],
    };
    json!({"deleted": r.is_ok(), "messages": message, "still_there": Account::find_by(Account::id.eq(Id::new(3)), db).await.unwrap().is_some()})
}

/// H06 destroying an owner applies each dependent: nullify, destroy, delete.
async fn h06(db: &Db) -> Value {
    let a = Account::find(Id::new(1), db).await.unwrap();
    a.destroy(db).await.unwrap();
    json!({"profiles": profiles(db).await, "badges": Badge::query().count(db).await.unwrap(), "notes": Note::query().count(db).await.unwrap()})
}

/// H07 `has_one :through`: read through the profile, and an account that has none.
async fn h07(db: &Db) -> Value {
    let a = Account::find(Id::new(2), db).await.unwrap();
    let url = a
        .related(Account::avatar)
        .first(db)
        .await
        .unwrap()
        .map(|x| x.url);
    let none = Account::find(Id::new(3), db)
        .await
        .unwrap()
        .related(Account::avatar)
        .first(db)
        .await
        .unwrap()
        .map(|x| x.url);
    let preloaded = Account::query()
        .includes(Account::avatar)
        .order(Account::id)
        .all(db)
        .await
        .unwrap();
    json!({"avatar": url, "none": none, "preloaded": preloaded.iter().map(|a| a.avatar().map(|x| x.url.clone())).collect::<Vec<_>>()})
}

/// H08 a required belongs_to: "Account must exist".
async fn h08(db: &Db) -> Value {
    let e = Badge::new()
        .set(Badge::label, "z")
        .create(db)
        .await
        .unwrap_err();
    let messages = match &e {
        Error::Validation(v) => v.full_messages(),
        other => vec![format!("{other}")],
    };
    json!({"messages": messages})
}

/// H09 autosave: a new owner saves its new child; a stored owner does not save an edited child.
async fn h09(db: &Db) -> Value {
    let a = Graph::create(Account::new().set(Account::name, "auto"))
        .has_one(Account::profile, Profile::new().set(Profile::bio, "child"))
        .save(db)
        .await
        .unwrap();
    let kids = a
        .related(Account::profile)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|p| p.bio.clone())
        .collect::<Vec<_>>();
    let child = a
        .related(Account::profile)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    Graph::of(&a)
        .has_one(
            Account::profile,
            Graph::update(child.change().set(Profile::bio, "edited")),
        )
        .save(db)
        .await
        .unwrap();
    let after = a
        .related(Account::profile)
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .bio;
    json!({"created_with_parent": kids, "after_edit_without_autosave": after})
}

/// H10 a has_one is read fresh: an external change shows.
async fn h10(db: &Db) -> Value {
    let a = Account::find(Id::new(2), db).await.unwrap();
    let before = a
        .related(Account::profile)
        .first(db)
        .await
        .unwrap()
        .map(|p| p.bio);
    Profile::filter(Profile::account_id.eq(Id::new(2)))
        .change()
        .set(Profile::bio, "ext")
        .update_all(db)
        .await
        .unwrap();
    let after = a
        .related(Account::profile)
        .first(db)
        .await
        .unwrap()
        .map(|p| p.bio);
    json!({"before": before, "after": after})
}
