//! Throughx steps THX01..THX14 (D1929): has_many through, reads, scopes, source_type, nested through, writes, counts.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, Once};

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{
    Appointment, City, Country, Doctor, Patient, Person, Pet, Post, Tag, Tagging, TaggingTaggable,
    Video,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("THX01", |db| Box::pin(t01(db))),
    ("THX02", |db| Box::pin(t02(db))),
    ("THX03", |db| Box::pin(t03(db))),
    ("THX04", |db| Box::pin(t04(db))),
    ("THX05", |db| Box::pin(t05(db))),
    ("THX06", |db| Box::pin(t06(db))),
    ("THX07", |db| Box::pin(t07(db))),
    ("THX08", |db| Box::pin(t08(db))),
    ("THX09", |db| Box::pin(t09(db))),
    ("THX10", |db| Box::pin(t10(db))),
    ("THX11", |db| Box::pin(t11(db))),
    ("THX12", |db| Box::pin(t12(db))),
    ("THX13", |db| Box::pin(t13(db))),
    ("THX14", |db| Box::pin(t14(db))),
];

static VERBS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static HOOK: Once = Once::new();

/// The value of `f` and the verbs of the statements it sent (SELECT, INSERT, UPDATE, DELETE), in order.
async fn logged<T>(db: &Db, f: impl Future<Output = T>) -> (T, Vec<String>) {
    HOOK.call_once(|| {
        db.on_statement(|event| {
            let verb = event
                .sql()
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_uppercase();
            if matches!(verb.as_str(), "SELECT" | "INSERT" | "UPDATE" | "DELETE") {
                VERBS.lock().unwrap().push(verb);
            }
        });
    });
    VERBS.lock().unwrap().clear();
    let value = f.await;
    let verbs = std::mem::take(&mut *VERBS.lock().unwrap());
    (value, verbs)
}

fn pair(v: Value, verbs: Vec<String>) -> Value {
    json!([v, verbs])
}

async fn doctor(db: &Db, id: i64) -> Doctor {
    Doctor::find(Id::new(id), db).await.unwrap()
}
async fn patient(db: &Db, id: i64) -> Patient {
    Patient::find(Id::new(id), db).await.unwrap()
}
async fn tag(db: &Db, id: i64) -> Tag {
    Tag::find(Id::new(id), db).await.unwrap()
}
async fn post(db: &Db, id: i64) -> Post {
    Post::find(Id::new(id), db).await.unwrap()
}
async fn video(db: &Db, id: i64) -> Video {
    Video::find(Id::new(id), db).await.unwrap()
}

/// `[id, doctor_id, patient_id, status, fee]` of every appointment.
async fn apps(db: &Db) -> Vec<Value> {
    Appointment::query()
        .order_by(Appointment::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|a| {
            json!([
                a.id.into_inner(),
                a.doctor_id.into_inner(),
                a.patient_id.into_inner(),
                a.status,
                a.fee
            ])
        })
        .collect()
}

async fn tagged(db: &Db) -> Vec<Value> {
    Tagging::query()
        .order_by(Tagging::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|t| {
            let (ty, id) = match &t.taggable {
                TaggingTaggable::Post(i) => ("Post", i.into_inner()),
                TaggingTaggable::Video(i) => ("Video", i.into_inner()),
            };
            json!([t.id.into_inner(), t.tag_id.into_inner(), ty, id])
        })
        .collect()
}

fn last<T: Clone>(v: Vec<T>, n: usize) -> Vec<T> {
    v[v.len().saturating_sub(n)..].to_vec()
}

/// The patients of a doctor relation, by name, in id order.
macro_rules! pnames {
    ($q:expr, $db:expr) => {
        $q.order_by(Patient::id)
            .select((Patient::id, Patient::name))
            .all($db)
            .await
            .unwrap()
            .into_iter()
            .map(|(_, v)| v)
            .collect::<Vec<_>>()
    };
}

macro_rules! titles {
    ($q:expr, $db:expr, $m:ident) => {
        $q.order_by($m::id)
            .select(($m::id, $m::title))
            .all($db)
            .await
            .unwrap()
            .into_iter()
            .map(|(_, v)| v)
            .collect::<Vec<_>>()
    };
}

/// throughx.01 reading a through: duplicates, distinct, counts, ids.
async fn t01(db: &Db) -> Value {
    let house = doctor(db, 1).await;
    let rel = || house.related(Doctor::patients);
    let ids: Vec<i64> = {
        let mut v: Vec<i64> = rel()
            .select(Patient::id)
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(Id::into_inner)
            .collect();
        v.sort_unstable();
        v
    };
    json!({"patients": pnames!(rel(), db), "distinct": pnames!(rel().distinct(), db),
           "count": rel().count(db).await.unwrap(), "distinct_count": rel().distinct().count(db).await.unwrap(),
           "size": rel().size(db).await.unwrap(), "ids": ids,
           "ann_doctors": patient(db, 1).await.related(Patient::doctors).order_by(Doctor::id).select(Doctor::name).all(db).await.unwrap(),
           "who": pnames!(doctor(db, 3).await.related(Doctor::patients), db)})
}

/// throughx.02 the join row's columns through the relation.
async fn t02(db: &Db) -> Value {
    let house = doctor(db, 1).await;
    let rel = || house.related_through(Doctor::patients);
    let by_status: Vec<(String, i64)> = house
        .related(Doctor::appointments)
        .group_by(Appointment::status)
        .order_by(Appointment::status)
        .select((Appointment::status, count()))
        .all(db)
        .await
        .unwrap();
    json!({"fees": house.related(Doctor::appointments).sum(Appointment::fee, db).await.unwrap(),
           "by_status": by_status,
           "through_sum": rel().sum(Appointment::fee, db).await.unwrap(),
           "max_fee": house.related(Doctor::appointments).maximum(Appointment::fee, db).await.unwrap(),
           "pricey": pnames!(rel().filter(Appointment::fee.gt(60)), db),
           "pricey_distinct": pnames!(rel().filter(Appointment::fee.gt(60)).distinct(), db),
           "status": pnames!(rel().filter(Appointment::status.eq("pending")), db)})
}

/// throughx.03 source and source_type over a polymorphic join.
async fn t03(db: &Db) -> Value {
    let rust = tag(db, 1).await;
    json!({"posts": titles!(rust.related(Tag::posts), db, Post), "videos": titles!(rust.related(Tag::videos), db, Video),
           "counts": [rust.related(Tag::posts).count(db).await.unwrap(), rust.related(Tag::videos).count(db).await.unwrap(), rust.related(Tag::posts).size(db).await.unwrap()],
           "post_tags": post(db, 1).await.related(Post::tags).order_by(Tag::id).select(Tag::name).all(db).await.unwrap(),
           "video_tags": video(db, 1).await.related(Video::tags).order_by(Tag::id).select(Tag::name).all(db).await.unwrap(),
           "joined": Tag::query().join(Tag::posts).distinct().order_by(Tag::id).select((Tag::id, Tag::name)).all(db).await.unwrap().into_iter().map(|(_, n)| n).collect::<Vec<_>>(),
           "joined_videos": Tag::query().join(Tag::videos).distinct().order_by(Tag::id).select((Tag::id, Tag::name)).all(db).await.unwrap().into_iter().map(|(_, n)| n).collect::<Vec<_>>(),
           "missing": Tag::filter(Tag::videos.missing()).order_by(Tag::id).select(Tag::name).all(db).await.unwrap(),
           "post_ruby": Post::query().join(Post::tags).filter(Tag::name.eq("ruby")).order_by(Post::id).select(Post::title).all(db).await.unwrap(),
           "sql": true})
}

/// throughx.04 a through of a through.
async fn t04(db: &Db) -> Value {
    let norway = Country::find(Id::new(1), db).await.unwrap();
    let chile = Country::find(Id::new(2), db).await.unwrap();
    let by_name: Vec<(String, i64)> = Country::query()
        .join(Country::pets)
        .group_by(Country::name)
        .order_by(Country::name)
        .select((Country::name, count()))
        .all(db)
        .await
        .unwrap();
    json!({"people": norway.related(Country::people).order_by(Person::id).select(Person::name).all(db).await.unwrap(),
           "pets": norway.related(Country::pets).order_by(Pet::id).select(Pet::name).all(db).await.unwrap(),
           "chile_pets": chile.related(Country::pets).order_by(Pet::id).select(Pet::name).all(db).await.unwrap(),
           "city_pets": City::find(Id::new(3), db).await.unwrap().related(City::pets).order_by(Pet::id).select(Pet::name).all(db).await.unwrap(),
           "counts": [norway.related(Country::pets).count(db).await.unwrap(), chile.related(Country::pets).count(db).await.unwrap(),
                      norway.related(Country::people).size(db).await.unwrap(), City::find(Id::new(1), db).await.unwrap().related(City::pets).count(db).await.unwrap()],
           "birds": chile.related(Country::pets).filter(Pet::kind.eq("bird")).order_by(Pet::id).select(Pet::name).all(db).await.unwrap(),
           "joined": Country::query().join(Country::pets).distinct().order_by(Country::id).select((Country::id, Country::name)).all(db).await.unwrap().into_iter().map(|(_, n)| n).collect::<Vec<_>>(),
           "chain": Pet::query().join(Pet::person).join(Person::city).join(City::country).filter(Country::name.eq("Chile")).count(db).await.unwrap(),
           "grouped": by_name,
           "missing": City::filter(City::pets.missing()).order_by(City::id).select(City::name).all(db).await.unwrap()})
}

/// throughx.05 a scope on the join relation and on the through relation.
async fn t05(db: &Db) -> Value {
    let house = doctor(db, 1).await;
    let confirmed: Vec<i64> = house
        .related(Doctor::confirmed_appointments)
        .order_by(Appointment::id)
        .select(Appointment::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect();
    json!({"confirmed": confirmed, "patients": pnames!(house.related(Doctor::confirmed_patients), db),
           "vip": pnames!(house.related(Doctor::vip_patients), db),
           "vip_count": [house.related(Doctor::vip_patients).count(db).await.unwrap(), house.related(Doctor::vip_patients).distinct().count(db).await.unwrap()],
           "joined": Doctor::query().join(Doctor::confirmed_patients).distinct().order_by(Doctor::id).select((Doctor::id, Doctor::name)).all(db).await.unwrap().into_iter().map(|(_, n)| n).collect::<Vec<_>>(),
           "grey_confirmed": pnames!(doctor(db, 2).await.related(Doctor::confirmed_patients), db),
           "who_vip": pnames!(doctor(db, 3).await.related(Doctor::vip_patients), db)})
}

/// throughx.06 counts, groups and missing through.
async fn t06(db: &Db) -> Value {
    let grouped: Vec<(String, i64)> = Doctor::query()
        .join(Doctor::patients)
        .group_by(Doctor::name)
        .order_by(Doctor::name)
        .select((Doctor::name, count()))
        .all(db)
        .await
        .unwrap();
    let left: Vec<(String, i64)> = Doctor::query()
        .left_join(Doctor::patients)
        .group_by(Doctor::name)
        .order_by(Doctor::name)
        .select((Doctor::name, count_of(Patient::id)))
        .all(db)
        .await
        .unwrap();
    let distinct_patients: Vec<(String, i64)> = Doctor::query()
        .join(Doctor::patients)
        .group_by(Doctor::name)
        .order_by(Doctor::name)
        .select((Doctor::name, count_distinct(Patient::id)))
        .all(db)
        .await
        .unwrap();
    let patient_docs: Vec<(String, i64)> = Patient::query()
        .join(Patient::doctors)
        .group_by(Patient::name)
        .order_by(Patient::name)
        .select((Patient::name, count()))
        .all(db)
        .await
        .unwrap();
    json!({"grouped": grouped, "left": left, "distinct_patients": distinct_patients, "patient_docs": patient_docs,
           "total": Doctor::query().join(Doctor::patients).distinct().count(db).await.unwrap(),
           "missing": Patient::filter(Patient::doctors.missing()).order_by(Patient::id).select(Patient::name).all(db).await.unwrap(),
           "none": Doctor::filter(Doctor::patients.missing()).select(Doctor::name).all(db).await.unwrap(),
           "assoc": Doctor::filter(Doctor::patients.exists()).distinct().order_by(Doctor::id).select((Doctor::id, Doctor::name)).all(db).await.unwrap().into_iter().map(|(_, n)| n).collect::<Vec<_>>()})
}

/// throughx.07 `<<` creates the join row, again and again.
async fn t07(db: &Db) -> Value {
    let house = doctor(db, 1).await;
    let fay = patient(db, 6).await;
    let (r, one) = logged(db, house.assoc(Doctor::patients).push(&fay, db)).await;
    r.unwrap();
    let (r, again) = logged(db, house.assoc(Doctor::patients).push(&fay, db)).await;
    r.unwrap();
    let (r, many) = logged(db, async {
        let targets = [patient(db, 5).await, patient(db, 4).await];
        for target in &targets {
            house.assoc(Doctor::patients).push(target, db).await?;
        }
        Ok::<_, Error>(())
    })
    .await;
    r.unwrap();
    json!({"one": one, "again": again, "many": many, "patients": pnames!(house.related(Doctor::patients), db),
           "count": house.related(Doctor::patients).count(db).await.unwrap(), "appointments": last(apps(db).await, 5),
           "reloaded": pnames!(doctor(db, 1).await.related(Doctor::patients).distinct(), db)})
}

/// throughx.08 writes through a polymorphic source_type.
async fn t08(db: &Db) -> Value {
    let ruby = tag(db, 2).await;
    let (r, a) = logged(db, async {
        ruby.assoc(Tag::posts).push(&post(db, 2).await, db).await
    })
    .await;
    r.unwrap();
    let (r, b) = logged(db, async {
        ruby.assoc(Tag::videos).push(&video(db, 1).await, db).await
    })
    .await;
    r.unwrap();
    let (r, c) = logged(db, async {
        let sql = tag(db, 3).await;
        let targets = [post(db, 1).await, post(db, 2).await];
        for target in &targets {
            sql.assoc(Tag::posts).push(target, db).await?;
        }
        Ok::<_, Error>(())
    })
    .await;
    r.unwrap();
    json!({"a": a, "b": b, "c": c, "taggings": last(tagged(db).await, 5), "ruby_posts": titles!(ruby.related(Tag::posts), db, Post),
           "ruby_videos": titles!(ruby.related(Tag::videos), db, Video),
           "post_two": post(db, 2).await.related(Post::tags).order_by(Tag::id).select(Tag::name).all(db).await.unwrap()})
}

/// throughx.09 `create` through: the target and its join row; a scope on the through fills the target.
async fn t09(db: &Db) -> Value {
    let house = doctor(db, 1).await;
    let (r, made) = logged(
        db,
        house
            .assoc(Doctor::patients)
            .create(Patient::new().name("Gus"), db),
    )
    .await;
    let gus = r.unwrap();
    let (r, vip) = logged(db, async {
        doctor(db, 2)
            .await
            .assoc(Doctor::vip_patients)
            .create(Patient::new().name("Hal"), db)
            .await
    })
    .await;
    let hal = r.unwrap();
    let (r, bang) = logged(
        db,
        house
            .assoc(Doctor::patients)
            .create(Patient::new().name("Ivy").vip(false), db),
    )
    .await;
    let ivy = r.unwrap();
    let (r, t) = logged(db, async {
        tag(db, 1)
            .await
            .assoc(Tag::videos)
            .create(Video::new().title("Clip"), db)
            .await
    })
    .await;
    let clip = r.unwrap();
    let all: Vec<(String, bool)> = Patient::query()
        .order_by(Patient::id)
        .select((Patient::name, Patient::vip))
        .all(db)
        .await
        .unwrap();
    json!({"made": [gus.name, gus.vip, true, made], "vip": [hal.name, hal.vip, true, vip], "bang": [ivy.name, bang],
           "tag": [clip.title, true, t], "apps": last(apps(db).await, 3), "tagged": last(tagged(db).await, 1),
           "patients": last(all, 3), "house": pnames!(house.related(Doctor::patients).filter(Patient::name.in_list(["Gus", "Ivy"])), db)})
}

/// throughx.10 delete and destroy through: the join rows go, the target stays.
async fn t10(db: &Db) -> Value {
    let house = doctor(db, 1).await;
    let ann = patient(db, 1).await;
    let before = Appointment::query().count(db).await.unwrap();
    let (r, deleted) = logged(db, house.assoc(Doctor::patients).delete(&ann, db)).await;
    r.unwrap();
    let removed = before - Appointment::query().count(db).await.unwrap();
    let after = json!({"patients": pnames!(house.related(Doctor::patients), db), "ann_exists": Patient::filter(Patient::id.eq(Id::new(1))).exists(db).await.unwrap(),
                       "apps_for_ann": Appointment::filter(Appointment::doctor_id.eq(Id::new(1)) & Appointment::patient_id.eq(Id::new(1))).count(db).await.unwrap(),
                       "total": Appointment::query().count(db).await.unwrap()});
    let bob = patient(db, 2).await;
    let before = Appointment::query().count(db).await.unwrap();
    let (r, destroyed) = logged(db, house.assoc(Doctor::patients).destroy(&bob, db)).await;
    r.unwrap();
    let gone = before - Appointment::query().count(db).await.unwrap();
    let (r, tag_delete) = logged(db, async {
        tag(db, 1)
            .await
            .assoc(Tag::posts)
            .delete(&post(db, 1).await, db)
            .await
    })
    .await;
    r.unwrap();
    let rows: Vec<Value> = tagged(db)
        .await
        .into_iter()
        .filter(|t| t[1] == json!(1))
        .map(|t| json!([t[1], t[2], t[3]]))
        .collect();
    json!({"deleted": [removed, deleted], "after": after, "destroyed": [gone, destroyed],
           "patients": pnames!(house.related(Doctor::patients), db), "bob_exists": Patient::filter(Patient::id.eq(Id::new(2))).exists(db).await.unwrap(),
           "total": Appointment::query().count(db).await.unwrap(), "tag_delete": [["Intro"], tag_delete, rows]})
}

/// throughx.11 ids=, replace and clear.
async fn t11(db: &Db) -> Value {
    let who = doctor(db, 3).await;
    let (r, ids) = logged(
        db,
        who.assoc(Doctor::patients)
            .set_ids([Id::new(1), Id::new(2)], db),
    )
    .await;
    r.unwrap();
    let after_ids = pnames!(who.related(Doctor::patients), db);
    let (r, replaced) = logged(db, async {
        who.assoc(Doctor::patients)
            .replace(&[patient(db, 2).await, patient(db, 6).await], db)
            .await
    })
    .await;
    r.unwrap();
    let after_replace = pnames!(who.related(Doctor::patients), db);
    let grey = doctor(db, 2).await;
    let (r, cleared) = logged(db, grey.assoc(Doctor::patients).clear(db)).await;
    r.unwrap();
    json!({"ids": ids, "after_ids": after_ids, "replaced": replaced, "after_replace": after_replace, "cleared": cleared.iter().filter(|v| *v == "DELETE").count(),
           "grey": pnames!(grey.related(Doctor::patients), db), "apps": apps(db).await, "patients_left": Patient::query().count(db).await.unwrap()})
}

fn raised(e: &Error) -> Value {
    match e {
        Error::NotFound { model, .. } => json!(["RecordNotFound", model]),
        e => json!(["other", e.to_string()]),
    }
}

/// throughx.12 finders through: first, last, find, exists, include, take, empty.
async fn t12(db: &Db) -> Value {
    let house = doctor(db, 1).await;
    let rel = || house.related(Doctor::patients);
    let found = match rel().find(Id::new(2), db).await {
        Ok(p) => json!(p.name),
        Err(e) => raised(&e),
    };
    let missing = rel()
        .find(Id::new(99), db)
        .await
        .map_or_else(|e| raised(&e), |p| json!(p.name));
    let other = match doctor(db, 3)
        .await
        .related(Doctor::patients)
        .find(Id::new(2), db)
        .await
    {
        Ok(p) => json!(p.name),
        Err(e) => raised(&e),
    };
    let (taken, v) = logged(db, rel().take(db)).await;
    let who = doctor(db, 3).await;
    json!({"first": rel().order_by(Patient::id).first(db).await.unwrap().map(|p| p.name),
           "last": rel().order_by(Patient::id).last(db).await.unwrap().map(|p| p.name),
           "find": found, "missing": missing, "find_other": other,
           "exists": [rel().filter(Patient::name.eq("Cat")).exists(db).await.unwrap(), rel().filter(Patient::name.eq("Fay")).exists(db).await.unwrap(), rel().exists(db).await.unwrap()],
           "include": [rel().filter(Patient::id.eq(Id::new(3))).exists(db).await.unwrap(), rel().filter(Patient::id.eq(Id::new(6))).exists(db).await.unwrap()],
           "pluck": pnames!(rel(), db), "take": [taken.unwrap().is_some(), v],
           "empty": [rel().is_empty(db).await.unwrap(), who.related(Doctor::patients).has_none(db).await.unwrap(), who.related(Doctor::patients).exists(db).await.unwrap()],
           "limit": pnames!(rel().limit(2), db)})
}

/// throughx.13 preloading a through (statements counted).
async fn t13(db: &Db) -> Value {
    let (r, v) = logged(
        db,
        Doctor::query()
            .order_by(Doctor::id)
            .with(Doctor::patients)
            .all(db),
    )
    .await;
    let includes = pair(
        json!(r
            .unwrap()
            .iter()
            .map(|d| {
                let mut n: Vec<String> = d.patients().iter().map(|p| p.name.clone()).collect();
                n.sort();
                json!([d.name, n])
            })
            .collect::<Vec<_>>()),
        v,
    );
    let (r, v) = logged(
        db,
        Doctor::query()
            .order_by(Doctor::id)
            .with(Doctor::confirmed_patients)
            .all(db),
    )
    .await;
    let preload = pair(
        json!(r
            .unwrap()
            .iter()
            .map(|d| {
                let mut n: Vec<String> = d
                    .confirmed_patients()
                    .iter()
                    .map(|p| p.name.clone())
                    .collect();
                n.sort();
                json!([d.name, n])
            })
            .collect::<Vec<_>>()),
        v,
    );
    let (r, v) = logged(
        db,
        Country::query()
            .order_by(Country::id)
            .with(Country::pets)
            .all(db),
    )
    .await;
    let nested = pair(
        json!(r
            .unwrap()
            .iter()
            .map(|c| {
                let mut n: Vec<String> = c.pets().iter().map(|p| p.name.clone()).collect();
                n.sort();
                json!([c.name, n])
            })
            .collect::<Vec<_>>()),
        v,
    );
    let (r, v) = logged(
        db,
        Tag::query()
            .order_by(Tag::id)
            .with(Tag::posts)
            .with(Tag::videos)
            .all(db),
    )
    .await;
    let polymorphic = pair(
        json!(r
            .unwrap()
            .iter()
            .map(|t| {
                let mut p: Vec<String> = t.posts().iter().map(|x| x.title.clone()).collect();
                p.sort();
                let mut vv: Vec<String> = t.videos().iter().map(|x| x.title.clone()).collect();
                vv.sort();
                json!([t.name, p, vv])
            })
            .collect::<Vec<_>>()),
        v,
    );
    let (r, v) = logged(
        db,
        Doctor::query()
            .eager_load(Doctor::patients)
            .filter(Patient::vip.eq(true))
            .order_by(Doctor::id)
            .all(db),
    )
    .await;
    let eager = pair(
        json!(r
            .unwrap()
            .iter()
            .map(|d| {
                let mut n: Vec<String> = d.patients().iter().map(|p| p.name.clone()).collect();
                n.sort();
                json!([d.name, n])
            })
            .collect::<Vec<_>>()),
        v,
    );
    json!({"includes": includes, "preload": preload, "nested": nested, "polymorphic": polymorphic, "eager": eager})
}

/// throughx.14 joins through with conditions on the target and on the join table.
async fn t14(db: &Db) -> Value {
    json!({"vip_doctors": Doctor::query().join(Doctor::patients).filter(Patient::vip.eq(true)).distinct().order_by(Doctor::id).select((Doctor::id, Doctor::name)).all(db).await.unwrap().into_iter().map(|(_, n)| n).collect::<Vec<_>>(),
           "grey_patients": Patient::query().join(Patient::doctors).filter(Doctor::name.eq("Grey")).order_by(Patient::id).select(Patient::name).all(db).await.unwrap(),
           "ola": Country::query().join(Country::people).filter(Person::name.eq("Ola")).select(Country::name).all(db).await.unwrap(),
           "merged": Doctor::query().join(Doctor::vip_patients).distinct().order_by(Doctor::id).select((Doctor::id, Doctor::name)).all(db).await.unwrap().into_iter().map(|(_, n)| n).collect::<Vec<_>>(),
           "through_count": Doctor::query().join(Doctor::appointments).join(Appointment::patient).filter(Appointment::status.eq("done")).count(db).await.unwrap(),
           "left": Country::query().left_join(Country::pets).group_by(Country::name).order_by(Country::name).select((Country::name, count_of(Pet::id))).all(db).await.unwrap(),
           "tags": Tag::query().join(Tag::posts).join(Tag::videos).distinct().order_by(Tag::id).select((Tag::id, Tag::name)).all(db).await.unwrap().into_iter().map(|(_, n)| n).collect::<Vec<_>>(),
           "exists": [Doctor::query().join(Doctor::patients).filter(Patient::name.eq("Ann")).exists(db).await.unwrap(), Country::query().join(Country::pets).filter(Pet::kind.eq("cat")).exists(db).await.unwrap()]})
}
