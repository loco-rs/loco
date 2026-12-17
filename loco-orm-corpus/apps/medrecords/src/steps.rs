//! Medrecords steps M01..M10 (KPI 17 round, D1118): STI, deterministic encryption, counter caches,
//! polymorphic notes, has_many through with scopes, enum and validations, callbacks, optimistic
//! locking, batches. Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::Encrypted;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("M01", |db| Box::pin(m01(db))),
    ("M02", |db| Box::pin(m02(db))),
    ("M03", |db| Box::pin(m03(db))),
    ("M04", |db| Box::pin(m04(db))),
    ("M05", |db| Box::pin(m05(db))),
    ("M06", |db| Box::pin(m06(db))),
    ("M07", |db| Box::pin(m07(db))),
    ("M08", |db| Box::pin(m08(db))),
    ("M09", |db| Box::pin(m09(db))),
    ("M10", |db| Box::pin(m10(db))),
];

fn status_str(s: &Status) -> &'static str {
    match s {
        Status::Scheduled => "scheduled",
        Status::Completed => "completed",
        Status::Cancelled => "cancelled",
    }
}

fn kind_str(k: &PersonKind) -> &'static str {
    match k {
        PersonKind::Patient => "Patient",
        PersonKind::Physician => "Physician",
    }
}

fn outcome<T>(r: &loco_orm::Result<T>) -> Value {
    match r {
        Ok(_) => json!("ok"),
        Err(e) => json!({"error": e.label()}),
    }
}

fn pid(n: i64) -> Id<Patient> {
    Id::new(n)
}
fn vid(n: i64) -> Id<Visit> {
    Id::new(n)
}

async fn patient_counts(db: &Db, ids: &[i64]) -> Value {
    let mut out = Vec::new();
    for id in ids {
        let p = Patient::find(*id, db).await.unwrap();
        out.push(json!([*id, p.visits_count, p.notes_count]));
    }
    json!(out)
}

/// M01 sti: counts per class, the family reads each row as its class, creating a subtype
/// writes its discriminator, the callback squishes a name.
async fn m01(db: &Db) -> Value {
    let all = Person::query().count(db).await.unwrap();
    let patients = Patient::query().count(db).await.unwrap();
    let physicians = Physician::query().count(db).await.unwrap();
    let ids: Vec<i64> = vec![11, 12, 13, 14, 15];
    let rows = AnyPerson::all(
        Person::filter(
            Person::id.in_list(
                ids.iter()
                    .map(|i| Id::<Person>::new(*i))
                    .collect::<Vec<_>>(),
            ),
        )
        .order(Person::id),
        db,
    )
    .await
    .unwrap();
    let classes: Vec<Value> = rows
        .iter()
        .map(|r| match r {
            AnyPerson::Patient(p) => json!(["Patient", p.id.get(), p.name]),
            AnyPerson::Physician(p) => json!(["Physician", p.id.get(), p.name]),
            AnyPerson::Person(p) => json!(["Person", p.id.get(), p.name]),
        })
        .collect();
    let mia = Patient::new()
        .set(Patient::name, "  Mia   Vale ")
        .create(db)
        .await
        .unwrap();
    let dune = Physician::new()
        .set(Physician::name, "Dr Dune")
        .set(Physician::specialty, Some("ortho".to_owned()))
        .create(db)
        .await
        .unwrap();
    let base = Person::find(*mia.id.get(), db).await.unwrap();
    let doc = Person::find(*dune.id.get(), db).await.unwrap();
    let docs = Physician::query()
        .order(Physician::id)
        .all(db)
        .await
        .unwrap();
    let as_patient = Patient::find(*dune.id.get(), db).await.map(|_| ());
    json!({"counts": [all, patients, physicians], "classes": classes,
           "created": [mia.name, kind_str(&mia.kind), base.kind.as_ref().map(kind_str),
                       dune.name, kind_str(&dune.kind), doc.kind.as_ref().map(kind_str), doc.specialty],
           "physicians": docs.iter().map(|d| json!([d.id.get(), d.name])).collect::<Vec<_>>(),
           "physician_as_patient": outcome(&as_patient),
           "after": [Person::query().count(db).await.unwrap(), Patient::query().count(db).await.unwrap(),
                     Physician::query().count(db).await.unwrap()]})
}

async fn ssn_of(db: &Db, id: i64) -> Value {
    let p = Patient::find(id, db).await.unwrap();
    json!(p.ssn.map(|s| s.0))
}

async fn by_ssn(db: &Db, ssn: &str) -> Vec<i64> {
    Patient::filter(Patient::ssn.eq(Encrypted::<Ssn>::new(ssn)))
        .order(Patient::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|p| *p.id.get())
        .collect()
}

/// M02 encryption: deterministic ciphertext makes equality lookup work; uniqueness compares it.
async fn m02(db: &Db) -> Value {
    for (id, ssn) in [(1, "111-22-3333"), (2, "222-33-4444"), (3, "333-44-5555")] {
        Patient::find(id, db)
            .await
            .unwrap()
            .change()
            .set(Patient::ssn, Some(Encrypted::new(ssn)))
            .update(db)
            .await
            .unwrap();
    }
    let found = by_ssn(db, "222-33-4444").await;
    let miss = by_ssn(db, "999-99-9999").await;
    let dup = Patient::find(4, db)
        .await
        .unwrap()
        .change()
        .set(Patient::ssn, Some(Encrypted::new("111-22-3333")))
        .update(db)
        .await;
    let same = Patient::find(2, db)
        .await
        .unwrap()
        .change()
        .set(Patient::ssn, Some(Encrypted::new("222-33-4444")))
        .update(db)
        .await;
    let fresh = Patient::new()
        .set(Patient::name, "Nia Ford")
        .set(Patient::ssn, Some(Encrypted::new("111-22-3333")))
        .create(db)
        .await;
    Patient::find(1, db)
        .await
        .unwrap()
        .change()
        .set(Patient::ssn, Some(Encrypted::new("444-55-6666")))
        .update(db)
        .await
        .unwrap();
    json!({"found": found, "miss": miss, "dup": outcome(&dup), "same": outcome(&same), "fresh": outcome(&fresh),
           "ssn": [ssn_of(db, 1).await, ssn_of(db, 2).await, ssn_of(db, 4).await],
           "old_lookup": by_ssn(db, "111-22-3333").await, "new_lookup": by_ssn(db, "444-55-6666").await})
}

/// M03 counter caches: create, move a foreign key, destroy, drift and reset.
async fn m03(db: &Db) -> Value {
    let before = patient_counts(db, &[1, 2]).await;
    let v = Visit::new()
        .set(Visit::patient_id, pid(1))
        .set(Visit::physician_id, Id::new(13))
        .set(Visit::status, Status::Scheduled)
        .set(Visit::fee_cents, 9000)
        .create(db)
        .await
        .unwrap();
    let created = patient_counts(db, &[1, 2]).await;
    let v = v
        .change()
        .set(Visit::patient_id, pid(2))
        .update(db)
        .await
        .unwrap();
    let moved = patient_counts(db, &[1, 2]).await;
    let lock = v.lock_version;
    v.destroy(db).await.unwrap();
    let destroyed = patient_counts(db, &[1, 2]).await;
    Patient::counters([Id::new(3)])
        .add(Patient::visits_count, 5)
        .update(db)
        .await
        .unwrap();
    let drifted = patient_counts(db, &[3]).await;
    Patient::counters([Id::new(3)])
        .reset(Patient::visits)
        .update(db)
        .await
        .unwrap();
    let reset = patient_counts(db, &[3]).await;
    json!({"before": before, "created": created, "moved": moved, "lock_after_move": lock,
           "destroyed": destroyed, "drifted": drifted, "reset": reset})
}

/// M04 polymorphic notes on a Patient (stored as its base class) and on a Visit.
async fn m04(db: &Db) -> Value {
    let n1 = Note::new()
        .set_morph(Note::noteable, NoteNoteable::Patient(pid(1)))
        .set(Note::body, "fresh patient note")
        .create(db)
        .await
        .unwrap();
    let n2 = Note::new()
        .set_morph(Note::noteable, NoteNoteable::Visit(vid(1)))
        .set(Note::body, "fresh visit note")
        .create(db)
        .await
        .unwrap();
    let after_add = (patient_counts(db, &[1]).await, {
        let v = Visit::find(1, db).await.unwrap();
        json!([v.notes_count, v.lock_version])
    });
    let describe = |n: &Note| match &n.noteable {
        NoteNoteable::Patient(i) => json!(["Patient", i.get()]),
        NoteNoteable::Visit(i) => json!(["Visit", i.get()]),
    };
    let on_patients = Note::filter(Note::noteable.is_a::<Patient>())
        .count(db)
        .await
        .unwrap();
    let on_visits = Note::filter(Note::noteable.is_a::<Visit>())
        .count(db)
        .await
        .unwrap();
    let of_patient_1: Vec<i64> = Patient::find(1, db)
        .await
        .unwrap()
        .related(Patient::notes)
        .order(Note::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|n| *n.id.get())
        .collect();
    let of_visit_1 = Visit::find(1, db)
        .await
        .unwrap()
        .related(Visit::notes)
        .count(db)
        .await
        .unwrap();
    let listed: Vec<Value> = Note::query()
        .order(Note::id)
        .limit(3)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|n| json!([n.id.get(), describe(n), n.body]))
        .collect();
    let (id1, id2) = (n1.id.clone(), n2.id.clone());
    n1.destroy(db).await.unwrap();
    n2.destroy(db).await.unwrap();
    let v = Visit::find(1, db).await.unwrap();
    json!({"after_add": after_add, "on_patients": on_patients, "on_visits": on_visits,
           "of_patient_1": of_patient_1, "of_visit_1": of_visit_1, "listed": listed,
           "ids": [id1.get(), id2.get()],
           "after_delete": [patient_counts(db, &[1]).await, json!([v.notes_count, v.lock_version])]})
}

fn codes(cs: &[Condition]) -> Vec<String> {
    let mut v: Vec<String> = cs.iter().map(|c| c.code.clone()).collect();
    v.sort();
    v
}

/// M05 has_many through, with a scope on the join row and a scope on the target.
async fn m05(db: &Db) -> Value {
    let mut per_patient = Vec::new();
    for id in [1, 2, 3, 7] {
        let p = Patient::find(id, db).await.unwrap();
        let all = p.related(Patient::conditions).all(db).await.unwrap();
        let active = p.related(Patient::active_conditions).all(db).await.unwrap();
        let chronic = p
            .related(Patient::chronic_conditions)
            .all(db)
            .await
            .unwrap();
        per_patient.push(json!({"patient": id, "all": codes(&all), "active": codes(&active), "chronic": codes(&chronic)}));
    }
    let loaded = Patient::filter(Patient::id.in_list([pid(1), pid(2)]))
        .order(Patient::id)
        .includes(Patient::active_conditions)
        .all(db)
        .await
        .unwrap();
    let preloaded: Vec<Value> = loaded
        .iter()
        .map(|p| json!([p.id.get(), codes(p.active_conditions())]))
        .collect();
    Diagnosis::new()
        .set(Diagnosis::patient_id, pid(7))
        .set(Diagnosis::condition_id, Id::new(6))
        .set(Diagnosis::active, true)
        .create(db)
        .await
        .unwrap();
    let p7 = Patient::find(7, db).await.unwrap();
    let now_active = p7
        .related(Patient::active_conditions)
        .all(db)
        .await
        .unwrap();
    let with_active = Patient::query()
        .joins(Patient::active_conditions)
        .distinct()
        .count(db)
        .await
        .unwrap();
    json!({"per_patient": per_patient, "preloaded": preloaded, "p7_active": codes(&now_active), "with_active": with_active})
}

/// M06 enum column and validations.
async fn m06(db: &Db) -> Value {
    let completed = Visit::filter(Visit::status.eq(Status::Completed))
        .count(db)
        .await
        .unwrap();
    let v = Visit::find(2, db).await.unwrap();
    let was = status_str(&v.status);
    let v = v
        .change()
        .set(Visit::status, Status::Completed)
        .update(db)
        .await
        .unwrap();
    let now = status_str(&v.status);
    let by_status: Vec<Value> = {
        let mut out = Vec::new();
        for s in [Status::Scheduled, Status::Completed, Status::Cancelled] {
            let n = Visit::filter(Visit::status.eq(s.clone()))
                .count(db)
                .await
                .unwrap();
            out.push(json!([status_str(&s), n]));
        }
        out
    };
    let neg = Visit::new()
        .set(Visit::patient_id, pid(5))
        .set(Visit::physician_id, Id::new(13))
        .set(Visit::status, Status::Scheduled)
        .set(Visit::fee_cents, -5)
        .create(db)
        .await;
    let short = Patient::new().set(Patient::name, "ab").create(db).await;
    let blank = Patient::new().set(Patient::name, "   ").create(db).await;
    let long = Patient::new()
        .set(Patient::name, "x".repeat(41))
        .create(db)
        .await;
    let ok = Patient::new()
        .set(Patient::name, "Zed   Hart")
        .create(db)
        .await
        .unwrap();
    take_history();
    json!({"completed_before": completed, "was": was, "now": now, "by_status": by_status,
           "negative_fee": outcome(&neg), "short": outcome(&short), "blank": outcome(&blank),
           "long": outcome(&long), "squished": ok.name})
}

/// M07 callback order on create, update, a halted update and a failed validation.
async fn m07(db: &Db) -> Value {
    take_history();
    let created = Visit::new()
        .set(Visit::patient_id, pid(5))
        .set(Visit::physician_id, Id::new(14))
        .set(Visit::status, Status::Scheduled)
        .set(Visit::fee_cents, 7000)
        .create(db)
        .await
        .unwrap();
    let on_create = take_history();
    let updated = created
        .change()
        .set(Visit::fee_cents, 7100)
        .update(db)
        .await
        .unwrap();
    let on_update = take_history();
    let done = updated
        .change()
        .set(Visit::status, Status::Completed)
        .update(db)
        .await
        .unwrap();
    take_history();
    let done_id = *done.id.get();
    let halted = done
        .change()
        .set(Visit::status, Status::Scheduled)
        .update(db)
        .await;
    let on_halt = take_history();
    let stored = Visit::find(done_id, db).await.unwrap();
    let invalid = Visit::new()
        .set(Visit::patient_id, pid(5))
        .set(Visit::physician_id, Id::new(14))
        .set(Visit::status, Status::Scheduled)
        .set(Visit::fee_cents, -1)
        .create(db)
        .await;
    let on_invalid = take_history();
    json!({"create": on_create, "update": on_update, "halted": [halted.is_err(), on_halt],
           "stored_status": status_str(&stored.status), "invalid": [outcome(&invalid), on_invalid]})
}

/// M08 optimistic locking: two readers, the second loses; a counter cache moves lock_version.
async fn m08(db: &Db) -> Value {
    let a = Visit::find(5, db).await.unwrap();
    let b = Visit::find(5, db).await.unwrap();
    let r1 = a.change().set(Visit::fee_cents, 111).update(db).await;
    let r2 = b.change().set(Visit::fee_cents, 222).update(db).await;
    let after = Visit::find(5, db).await.unwrap();
    let c = Visit::find(5, db).await.unwrap();
    Note::new()
        .set_morph(Note::noteable, NoteNoteable::Visit(vid(5)))
        .set(Note::body, "locks")
        .create(db)
        .await
        .unwrap();
    let bumped = Visit::find(5, db).await.unwrap();
    let r3 = c.change().set(Visit::fee_cents, 333).update(db).await;
    let fresh = Visit::find(5, db).await.unwrap();
    let r4 = fresh.change().set(Visit::fee_cents, 444).update(db).await;
    take_history();
    json!({"first": outcome(&r1), "second": outcome(&r2), "after": [after.fee_cents, after.lock_version],
           "after_note": [bumped.notes_count, bumped.lock_version], "stale_after_note": outcome(&r3),
           "fresh": outcome(&r4), "final": Visit::find(5, db).await.map(|v| json!([v.fee_cents, v.lock_version, v.notes_count])).unwrap()})
}

/// M09 batches: find_in_batches sizes and sums, find_each with writes, a filtered walk.
async fn m09(db: &Db) -> Value {
    let mut sizes = Vec::new();
    let mut firsts = Vec::new();
    let mut sums = Vec::new();
    let n_batches = Visit::query()
        .batch_size(7)
        .find_in_batches(db, async |batch| {
            sizes.push(batch.len());
            firsts.push(*batch[0].id.get());
            sums.push(batch.iter().map(|v| i64::from(v.fee_cents)).sum::<i64>());
            Ok(())
        })
        .await
        .unwrap();
    let mut visited = Vec::new();
    let n_each = Visit::filter(Visit::status.eq(Status::Completed))
        .batch_size(4)
        .find_each(db, async |v| {
            visited.push(*v.id.get());
            let fee = v.fee_cents + 10;
            v.change().set(Visit::fee_cents, fee).update(db).await?;
            Ok(())
        })
        .await
        .unwrap();
    take_history();
    let total: i64 = Visit::query()
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|v| i64::from(v.fee_cents))
        .sum();
    json!({"batches": n_batches, "sizes": sizes, "firsts": firsts, "sums": sums,
           "each": n_each, "visited": visited, "total_fee": total})
}

/// M10 integrity: every cached counter equals the rows it counts.
async fn m10(db: &Db) -> Value {
    let mut bad = Vec::new();
    for p in Patient::query().order(Patient::id).all(db).await.unwrap() {
        let visits = Visit::filter(Visit::patient_id.eq(p.id.clone()))
            .count(db)
            .await
            .unwrap();
        let notes = Note::filter(Note::noteable.eq(NoteNoteable::Patient(p.id.clone())))
            .count(db)
            .await
            .unwrap();
        if i64::from(p.visits_count) != visits as i64 || i64::from(p.notes_count) != notes as i64 {
            bad.push(json!([
                "patient",
                p.id.get(),
                p.visits_count,
                visits,
                p.notes_count,
                notes
            ]));
        }
    }
    for v in Visit::query().order(Visit::id).all(db).await.unwrap() {
        let notes = Note::filter(Note::noteable.eq(NoteNoteable::Visit(v.id.clone())))
            .count(db)
            .await
            .unwrap();
        if i64::from(v.notes_count) != notes as i64 {
            bad.push(json!(["visit", v.id.get(), v.notes_count, notes]));
        }
    }
    json!({"mismatched": bad,
           "totals": [Person::query().count(db).await.unwrap(), Visit::query().count(db).await.unwrap(),
                      Note::query().count(db).await.unwrap(), Diagnosis::query().count(db).await.unwrap()]})
}
