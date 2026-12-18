//! Estate steps E01..E18 (D1841): dependent chains, autosave, validates_associated, before_destroy aborts.
//! Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::{Destroy, Graph};
use serde_json::{json, Value};

use crate::schema::{take_history, Deed, Estate, Heir, Lease, Lien, Note, Parcel, Tenant};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("E01", |db| Box::pin(e01(db))),
    ("E02", |db| Box::pin(e02(db))),
    ("E03", |db| Box::pin(e03(db))),
    ("E04", |db| Box::pin(e04(db))),
    ("E05", |db| Box::pin(e05(db))),
    ("E06", |db| Box::pin(e06(db))),
    ("E07", |db| Box::pin(e07(db))),
    ("E08", |db| Box::pin(e08(db))),
    ("E09", |db| Box::pin(e09(db))),
    ("E10", |db| Box::pin(e10(db))),
    ("E11", |db| Box::pin(e11(db))),
    ("E12", |db| Box::pin(e12(db))),
    ("E13", |db| Box::pin(e13(db))),
    ("E14", |db| Box::pin(e14(db))),
    ("E15", |db| Box::pin(e15(db))),
    ("E16", |db| Box::pin(e16(db))),
    ("E17", |db| Box::pin(e17(db))),
    ("E18", |db| Box::pin(e18(db))),
];

async fn counts(db: &Db) -> Value {
    json!({
        "estates": Estate::query().count(db).await.unwrap(),
        "parcels": Parcel::query().count(db).await.unwrap(),
        "leases": Lease::query().count(db).await.unwrap(),
        "tenants": Tenant::query().count(db).await.unwrap(),
        "deeds": Deed::query().count(db).await.unwrap(),
        "notes": Note::query().count(db).await.unwrap(),
        "orphan_notes": Note::filter(Note::estate_id.is_null()).count(db).await.unwrap(),
        "liens": Lien::query().count(db).await.unwrap(),
        "heirs": Heir::query().count(db).await.unwrap(),
    })
}

/// The outcome label of a destroy: the class of the refusal.
fn outcome(r: Result<()>) -> Value {
    match r {
        Ok(()) => json!("destroyed"),
        Err(Error::ForeignKeyViolation(_)) => json!("restrict_with_exception"),
        // A destroy a `before_destroy` halted: Rails `destroy` answers false, here `Aborted` or `NotDestroyed`.
        Err(Error::Aborted { .. } | Error::NotDestroyed { .. }) => json!("aborted"),
        Err(e) => json!(format!("{e:?}")),
    }
}

fn messages(e: &Error) -> Vec<String> {
    let mut m = e
        .validation()
        .map(|v| v.full_messages())
        .unwrap_or_default();
    m.sort();
    m
}

async fn orphans(db: &Db) -> Vec<String> {
    Note::filter(Note::estate_id.is_null())
        .order(Note::id)
        .select(Note::body)
        .all(db)
        .await
        .unwrap()
}

/// E01 destroy a small estate: parcel, its lease, the deed (destroy), a note (nullify).
async fn e01(db: &Db) -> Value {
    let r = outcome(Estate::find(4, db).await.unwrap().destroy(db).await);
    let note4 = Note::find(4, db)
        .await
        .unwrap()
        .estate_id
        .map(Id::into_inner);
    json!({"result": r, "log": take_history(), "counts": counts(db).await, "note4": note4})
}

/// E02 restrict_with_exception: heirs refuse the destroy.
async fn e02(db: &Db) -> Value {
    let before = counts(db).await;
    let r = outcome(Estate::find(2, db).await.unwrap().destroy(db).await);
    json!({"result": r, "unchanged": counts(db).await == before, "log": take_history()})
}

/// E03 restrict_with_error: a tenant with leases is refused with an error on base, one without goes.
async fn e03(db: &Db) -> Value {
    let refused = Tenant::find(3, db).await.unwrap().destroy(db).await;
    let dot = Tenant::find(4, db).await.unwrap().destroy(db).await;
    json!({
        "refused": refused.is_ok(),
        "messages": refused.as_ref().err().map(|e| e.validation().map(|v| v.full_messages()).unwrap_or_default()).unwrap_or_default(),
        "still": Tenant::filter(Tenant::id.eq(Id::<Tenant>::new(3))).exists(db).await.unwrap(),
        "dot": dot.is_ok(),
        "dot_gone": !Tenant::filter(Tenant::id.eq(Id::<Tenant>::new(4))).exists(db).await.unwrap(),
    })
}

/// E04 a nested before_destroy abort rolls the whole destroy back.
async fn e04(db: &Db) -> Value {
    let before = counts(db).await;
    let r = outcome(Estate::find(5, db).await.unwrap().destroy(db).await);
    json!({"result": r, "unchanged": counts(db).await == before, "log": take_history()})
}

/// E05 direct destroy of a locked lease aborts; delete_all skips callbacks.
async fn e05(db: &Db) -> Value {
    let r = outcome(Lease::find(6, db).await.unwrap().destroy(db).await);
    let log = take_history();
    let removed = Lease::filter(Lease::id.eq(Id::<Lease>::new(6)))
        .delete_all(db)
        .await
        .unwrap();
    json!({
        "result": r,
        "log": log,
        "delete_all": removed,
        "gone": !Lease::filter(Lease::id.eq(Id::<Lease>::new(6))).exists(db).await.unwrap(),
        "log_after": take_history(),
    })
}

/// E06 the big chain: two parcels, three leases, deed, two notes nullified, two liens delete_all (no callbacks).
async fn e06(db: &Db) -> Value {
    let r = outcome(Estate::find(1, db).await.unwrap().destroy(db).await);
    json!({"result": r, "log": take_history(), "counts": counts(db).await, "orphans": orphans(db).await})
}

/// E07 destroying a parcel directly: its leases are destroyed by the association, the parcel is not.
async fn e07(db: &Db) -> Value {
    let r = outcome(Parcel::find(3, db).await.unwrap().destroy(db).await);
    json!({
        "result": r,
        "log": take_history(),
        "leases": Lease::query().count(db).await.unwrap(),
        "parcels": Parcel::filter(Parcel::estate_id.eq(Id::<Estate>::new(2))).order(Parcel::id).select(Parcel::label).all(db).await.unwrap(),
    })
}

/// E08 autosave creates new children and a new has_one with the new owner.
async fn e08(db: &Db) -> Value {
    let e = Graph::create(
        Estate::new()
            .set(Estate::name, "Newhall")
            .set(Estate::status, "idle"),
    )
    .has_many(
        Estate::parcels,
        Parcel::new().set(Parcel::label, "N1").set(Parcel::acres, 4),
    )
    .has_many(
        Estate::parcels,
        Parcel::new().set(Parcel::label, "N2").set(Parcel::acres, 6),
    )
    .has_one(Estate::deed, Deed::new().set(Deed::title, "New deed"))
    .save(db)
    .await;
    let saved = e.is_ok();
    let e = e.unwrap();
    let parcels: Vec<(String, i32)> = e
        .related(Estate::parcels)
        .order(Parcel::label)
        .select((Parcel::label, Parcel::acres))
        .all(db)
        .await
        .unwrap();
    json!({
        "saved": saved,
        "parcels": parcels.iter().map(|(l, a)| json!([l, a])).collect::<Vec<_>>(),
        "deed": e.related(Estate::deed).select(Deed::title).all(db).await.unwrap(),
    })
}

/// E09 autosave saves the changes of a stored child; a relation without autosave leaves them.
async fn e09(db: &Db) -> Value {
    let e = Estate::find(2, db).await.unwrap();
    let p1 = e
        .related(Estate::parcels)
        .order(Parcel::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let l = e
        .related(Estate::liens)
        .order(Lien::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let saved = Graph::of(&e)
        .has_many(
            Estate::parcels,
            Graph::update(p1.change().set(Parcel::acres, 99)),
        )
        .has_many(
            Estate::liens,
            Graph::update(l.change().set(Lien::amount, 1)),
        )
        .save(db)
        .await
        .is_ok();
    json!({
        "saved": saved,
        "acres": Parcel::find(p1.id, db).await.unwrap().acres,
        "amount": Lien::find(l.id, db).await.unwrap().amount,
    })
}

/// E10 a child marked for destruction goes with the owner's save.
async fn e10(db: &Db) -> Value {
    let e = Estate::find(2, db).await.unwrap();
    let p1 = e
        .related(Estate::parcels)
        .order(Parcel::id.desc())
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let saved = Graph::of(&e)
        .has_many(Estate::parcels, Destroy(p1))
        .save(db)
        .await
        .is_ok();
    json!({
        "saved": saved,
        "left": Parcel::filter(Parcel::estate_id.eq(Id::<Estate>::new(2))).order(Parcel::id).select(Parcel::label).all(db).await.unwrap(),
        "log": take_history(),
    })
}

/// E11 an invalid child blocks the save and files its errors under the relation.
async fn e11(db: &Db) -> Value {
    let e = Estate::find(2, db).await.unwrap();
    let before = Parcel::query().count(db).await.unwrap();
    let r = Graph::of(&e)
        .has_many(
            Estate::parcels,
            Parcel::new().set(Parcel::label, "").set(Parcel::acres, 0),
        )
        .save(db)
        .await;
    json!({
        "saved": r.is_ok(),
        "messages": r.as_ref().err().map(messages).unwrap_or_default(),
        "parcels": Parcel::query().count(db).await.unwrap() - before,
    })
}

/// E12 validates_associated on a has_one.
async fn e12(db: &Db) -> Value {
    let r = Graph::create(
        Estate::new()
            .set(Estate::name, "Bare")
            .set(Estate::status, "idle"),
    )
    .has_one(Estate::deed, Deed::new().set(Deed::title, ""))
    .save(db)
    .await;
    json!({
        "saved": r.is_ok(),
        "messages": r.as_ref().err().map(messages).unwrap_or_default(),
        "created": Estate::filter(Estate::name.eq("Bare")).exists(db).await.unwrap(),
    })
}

/// E13 a new belongs_to parent is saved first.
async fn e13(db: &Db) -> Value {
    let r = Graph::create(Parcel::new().set(Parcel::label, "Z1").set(Parcel::acres, 2))
        .belongs_to(
            Parcel::estate,
            Estate::new()
                .set(Estate::name, "Zeta")
                .set(Estate::status, "idle"),
        )
        .save(db)
        .await;
    let p = Parcel::filter(Parcel::label.eq("Z1"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"saved": r.is_ok(), "estate": p.related(Parcel::estate).first(db).await.unwrap().unwrap().name})
}

/// E14 the second child is invalid: nothing is written, not even the owner or the first child.
async fn e14(db: &Db) -> Value {
    let r = Graph::create(
        Estate::new()
            .set(Estate::name, "Atomic")
            .set(Estate::status, "idle"),
    )
    .has_many(
        Estate::parcels,
        Parcel::new().set(Parcel::label, "G").set(Parcel::acres, 1),
    )
    .has_many(
        Estate::parcels,
        Parcel::new().set(Parcel::label, "").set(Parcel::acres, 1),
    )
    .save(db)
    .await;
    json!({
        "saved": r.is_ok(),
        "estate": Estate::filter(Estate::name.eq("Atomic")).exists(db).await.unwrap(),
        "parcel": Parcel::filter(Parcel::label.eq("G")).exists(db).await.unwrap(),
        "messages": r.as_ref().err().map(messages).unwrap_or_default(),
    })
}

/// E15 replacing a has_one destroys the old one first (dependent destroy, callbacks run).
async fn e15(db: &Db) -> Value {
    let e = Estate::find(2, db).await.unwrap();
    e.assoc(Estate::deed)
        .set_new(Deed::new().set(Deed::title, "Second deed"), db)
        .await
        .unwrap();
    json!({
        "log": take_history(),
        "deeds": Deed::filter(Deed::estate_id.eq(Id::<Estate>::new(2))).select(Deed::title).all(db).await.unwrap(),
    })
}

/// E16 clearing a nullify has_many keeps the rows.
async fn e16(db: &Db) -> Value {
    let e = Estate::find(2, db).await.unwrap();
    let before = e.related(Estate::notes).count(db).await.unwrap();
    e.assoc(Estate::notes).clear(db).await.unwrap();
    json!({
        "before": before,
        "after": e.related(Estate::notes).count(db).await.unwrap(),
        "orphans": Note::filter(Note::estate_id.is_null()).count(db).await.unwrap(),
    })
}

/// E17 destroy_all runs the callbacks, delete_all does not.
async fn e17(db: &Db) -> Value {
    let e = Estate::find(2, db).await.unwrap();
    for a in [7, 8] {
        Lien::new()
            .set(Lien::estate_id, e.id)
            .set(Lien::amount, a)
            .create(db)
            .await
            .unwrap();
    }
    let destroyed = e.assoc(Estate::liens).destroy_all(db).await.unwrap().len();
    let norm = |v: Vec<String>| -> Vec<String> {
        v.into_iter()
            .map(|s| {
                format!(
                    "lien:N{}",
                    s.trim_start_matches("lien:")
                        .trim_start_matches(|c: char| c.is_ascii_digit())
                )
            })
            .collect()
    };
    let log = norm(take_history());
    for a in [9, 10] {
        Lien::new()
            .set(Lien::estate_id, e.id)
            .set(Lien::amount, a)
            .create(db)
            .await
            .unwrap();
    }
    let deleted = e.assoc(Estate::liens).clear(db).await.unwrap();
    json!({
        "destroyed": destroyed,
        "log": log,
        "deleted": deleted,
        "log_after": take_history(),
        "liens": Lien::filter(Lien::estate_id.eq(e.id)).count(db).await.unwrap(),
    })
}

/// E18 closing state.
async fn e18(db: &Db) -> Value {
    json!({
        "counts": counts(db).await,
        "estates": Estate::query().order(Estate::id).select(Estate::name).all(db).await.unwrap(),
        "deeds": Deed::query().order(Deed::id).select(Deed::title).all(db).await.unwrap(),
    })
}
