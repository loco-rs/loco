//! Museum steps M01..M10 (KPI 17 round 2, D1042): polymorphic notes, STI by discriminator, enum, optimistic
//! locking, scopes with arguments, batches, touch, dependent destroy chains. Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use chrono::{TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{
    AnyArtwork, Artwork, Gallery, Kind, Loan, Note, Noteable, NoteableRecord, Painting, Sculpture,
    Status,
};

fn class(k: Option<Kind>) -> &'static str {
    match k {
        Some(k) => loco_orm::__private::DbEnum::as_db(&k),
        None => "Artwork",
    }
}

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

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn label(s: &Status) -> &'static str {
    match s {
        Status::Draft => "draft",
        Status::OnView => "on_view",
        Status::Loaned => "loaned",
        Status::Retired => "retired",
    }
}

fn outcome<T>(r: &Result<T, Error>) -> &'static str {
    match r {
        Ok(_) => "ok",
        Err(Error::Stale { .. }) => "stale",
        Err(_) => "other",
    }
}

async fn table_counts(db: &Db) -> Value {
    json!({
        "galleries": Gallery::query().count(db).await.unwrap(),
        "artworks": Artwork::query().count(db).await.unwrap(),
        "loans": Loan::query().count(db).await.unwrap(),
        "notes": Note::query().count(db).await.unwrap(),
    })
}

/// museum.01 polymorphic: notes on two target types, filtered, loaded, read from the owning side.
async fn m01(db: &Db) -> Value {
    Note::new()
        .set_morph(Note::noteable, Id::<Gallery>::new(3))
        .set(Note::body, "Empty for now")
        .create(db)
        .await
        .unwrap();
    Note::new()
        .set_morph(Note::noteable, Noteable::Artwork(Id::new(7)))
        .set(Note::body, "Deaccession")
        .create(db)
        .await
        .unwrap();
    let of_artworks = Note::filter(Note::noteable.is_a::<Artwork>())
        .count(db)
        .await
        .unwrap();
    let of_g2: Vec<String> = Note::filter(Note::noteable.eq(Noteable::Gallery(Id::new(2))))
        .select(Note::body)
        .all(db)
        .await
        .unwrap();
    let loaded = Note::query()
        .includes(Note::noteable)
        .order(Note::id)
        .all(db)
        .await
        .unwrap();
    let targets: Vec<Value> = loaded
        .iter()
        .map(|n| {
            let t = match n.noteable() {
                NoteableRecord::Gallery(g) => format!("gallery:{}", g.name),
                NoteableRecord::Artwork(a) => format!("artwork:{}", a.title),
            };
            json!([n.body, t])
        })
        .collect();
    let art1 = Artwork::find(1, db).await.unwrap();
    let owned: Vec<String> = art1
        .related(Artwork::notes)
        .order(Note::id)
        .select(Note::body)
        .all(db)
        .await
        .unwrap();
    json!({"of_artworks": of_artworks, "g2": of_g2, "loaded": targets, "art1": owned})
}

/// museum.02 single table inheritance: subtype queries, kind written on create, the closed family, `becomes`.
async fn m02(db: &Db) -> Value {
    let per_kind: Vec<(Option<Kind>, i64, Option<i64>)> = Artwork::query()
        .order(Artwork::kind)
        .group(Artwork::kind)
        .select((Artwork::kind, count(), sum(Artwork::value)))
        .all(db)
        .await
        .unwrap();
    let paintings = Painting::query().count(db).await.unwrap();
    let new = Sculpture::new()
        .set(Sculpture::gallery_id, Id::new(3))
        .set(Sculpture::title, "Kinetic")
        .set(Sculpture::status, Status::Draft)
        .set(Sculpture::year, 1970)
        .set(Sculpture::value, 200)
        .create(db)
        .await
        .unwrap();
    let sculptures: Vec<String> = Sculpture::query()
        .order(Sculpture::id)
        .select(Sculpture::title)
        .all(db)
        .await
        .unwrap();
    let family: Vec<&str> = AnyArtwork::all(Artwork::query().order(Artwork::id.asc()), db)
        .await
        .unwrap()
        .iter()
        .map(|a| match a {
            AnyArtwork::Artwork(r) => class(r.kind),
            AnyArtwork::Painting(r) => class(Some(r.kind)),
            AnyArtwork::Sculpture(r) => class(Some(r.kind)),
        })
        .collect();
    let first = Artwork::find(1, db).await.unwrap();
    let as_sculpture: Sculpture = first.becomes().unwrap();
    let bang: Sculpture = first.becomes_as().unwrap();
    let wrong = Sculpture::find(1, db).await.is_err();
    json!({"per_kind": per_kind.iter().map(|(k, n, s)| json!([class(*k), n, s])).collect::<Vec<_>>(),
           "paintings": paintings, "new_id": new.id.into_inner(), "new_kind": class(Some(new.kind)),
           "sculptures": sculptures, "family": family,
           "becomes": <Sculpture as loco_orm::model::Model>::NAME, "becomes_kind": class(Some(as_sculpture.kind)), "becomes_bang": class(Some(bang.kind)),
           "sculpture_find_painting_fails": wrong})
}

/// museum.03 enum: grouped by status, a transition, negation and a list over the enum.
async fn m03(db: &Db) -> Value {
    let by: Vec<(Status, i64, Option<i64>)> = Artwork::query()
        .order(Artwork::status)
        .group(Artwork::status)
        .select((Artwork::status, count(), sum(Artwork::value)))
        .all(db)
        .await
        .unwrap();
    let a6 = Artwork::find(6, db).await.unwrap();
    let a6 = a6
        .change()
        .set(Artwork::status, Status::OnView)
        .update(db)
        .await
        .unwrap();
    let not_retired = Artwork::filter(Artwork::status.ne(Status::Retired))
        .count(db)
        .await
        .unwrap();
    let live: Vec<i64> = Artwork::filter(Artwork::status.in_list([Status::OnView, Status::Loaned]))
        .order(Artwork::id)
        .select(Artwork::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|i: Id<Artwork>| i.into_inner())
        .collect();
    json!({"by": by.iter().map(|(s, n, v)| json!([label(s), n, v])).collect::<Vec<_>>(),
           "a6": label(&a6.status), "lock": a6.lock_version, "not_retired": not_retired, "live": live})
}

/// museum.04 optimistic locking: the second writer of a stale copy loses, on update and on delete.
async fn m04(db: &Db) -> Value {
    let mine = Artwork::find(4, db).await.unwrap();
    let theirs = Artwork::find(4, db).await.unwrap();
    let first = mine
        .change()
        .set(Artwork::title, "Composition 8")
        .update(db)
        .await
        .unwrap();
    let lost = theirs
        .clone()
        .change()
        .set(Artwork::title, "Composition IX")
        .update(db)
        .await;
    let lost_delete = theirs.destroy(db).await;
    let now = Artwork::find(4, db).await.unwrap();
    json!({"first_lock": first.lock_version, "update": outcome(&lost), "delete": outcome(&lost_delete),
           "title": now.title, "lock": now.lock_version})
}

/// museum.05 scopes with arguments, composed.
async fn m05(db: &Db) -> Value {
    let a: Vec<i64> = Painting::filter(Painting::year.lt(1920) & Painting::value.ge(100))
        .order(Painting::id)
        .select(Painting::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|i: Id<Painting>| i.into_inner())
        .collect();
    let b: Vec<String> =
        Artwork::filter(Artwork::between_years(1900, 1930) & Artwork::in_gallery(2))
            .order(Artwork::id)
            .select(Artwork::title)
            .all(db)
            .await
            .unwrap();
    let c = Artwork::filter(Artwork::on_view() | Artwork::worth_at_least(500))
        .count(db)
        .await
        .unwrap();
    let d = Sculpture::filter(!Sculpture::status.eq(Status::OnView))
        .count(db)
        .await
        .unwrap();
    json!({"old_paintings": a, "g2_1900_1930": b, "view_or_rich": c, "sculpt_not_view": d})
}

/// museum.06 find_in_batches / find_each walk the table by key.
async fn m06(db: &Db) -> Value {
    let mut sizes: Vec<usize> = vec![];
    let batches = Artwork::query()
        .batch_size(3)
        .find_in_batches(db, async |rows: Vec<Artwork>| {
            sizes.push(rows.len());
            Ok(())
        })
        .await
        .unwrap();
    let mut seen: Vec<i64> = vec![];
    let mut total = 0i64;
    Artwork::filter(Artwork::on_view())
        .batch_size(2)
        .find_each(db, async |a: Artwork| {
            seen.push(a.id.into_inner());
            total += a.value as i64;
            Ok(())
        })
        .await
        .unwrap();
    json!({"batches": batches, "sizes": sizes, "on_view": seen, "total": total})
}

/// museum.07 in_batches: bulk writes per batch (no counters, no hooks), then a batched delete_all.
async fn m07(db: &Db) -> Value {
    let written = Artwork::filter(Artwork::in_gallery(2))
        .batch_size(2)
        .in_batches()
        .update_all(db, |c| c.set(Artwork::value, 1))
        .await
        .unwrap();
    let deleted = Artwork::filter(Artwork::status.eq(Status::Retired))
        .batch_size(1)
        .in_batches()
        .delete_all(db)
        .await
        .unwrap();
    let rows: Vec<(Id<Artwork>, i32, i32)> = Artwork::filter(Artwork::in_gallery(2))
        .order(Artwork::id)
        .select((Artwork::id, Artwork::value, Artwork::lock_version))
        .all(db)
        .await
        .unwrap();
    let g2 = Gallery::find(2, db).await.unwrap();
    json!({"written": written, "deleted": deleted,
           "g2": rows.iter().map(|(i, v, l)| json!([i.into_inner(), v, l])).collect::<Vec<_>>(),
           "g2_count": g2.artworks_count, "g2_updated": ts(&g2.updated_at)})
}

/// museum.08 touch: a child create, a child update and `touch` itself reach the parent's updated_at.
async fn m08(db: &Db) -> Value {
    let made = Painting::new()
        .set(Painting::gallery_id, Id::new(3))
        .set(Painting::title, "Fresco")
        .set(Painting::status, Status::Draft)
        .set(Painting::year, 1500)
        .set(Painting::value, 10)
        .create(db)
        .await
        .unwrap();
    let g3 = Gallery::find(3, db).await.unwrap();
    let a2 = Artwork::find(2, db).await.unwrap();
    let a2 = a2
        .change()
        .set(Artwork::title, "Haystacks II")
        .update(db)
        .await
        .unwrap();
    let g1 = Gallery::find(1, db).await.unwrap();
    let a4 = Artwork::find(4, db).await.unwrap().touch(db).await.unwrap();
    let g2 = Gallery::find(2, db).await.unwrap();
    json!({"made": [made.id.into_inner(), ts(&made.created_at), ts(&made.updated_at)],
           "g3": [g3.artworks_count, ts(&g3.updated_at)],
           "a2": [ts(&a2.updated_at), a2.lock_version], "g1": ts(&g1.updated_at),
           "a4": [ts(&a4.updated_at), a4.lock_version], "g2": ts(&g2.updated_at)})
}

/// museum.09 dependent destroy chains: an artwork (loans, notes), then a whole gallery.
async fn m09(db: &Db) -> Value {
    let before = table_counts(db).await;
    Artwork::find(5, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let after_artwork = table_counts(db).await;
    Gallery::find(2, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let after_gallery = table_counts(db).await;
    let notes_left: Vec<String> = Note::query()
        .order(Note::id)
        .select(Note::body)
        .all(db)
        .await
        .unwrap();
    let g1 = Gallery::find(1, db).await.unwrap();
    json!({"before": before, "after_artwork": after_artwork, "after_gallery": after_gallery,
           "notes_left": notes_left, "g1_count": g1.artworks_count})
}

/// museum.10 joins over the associations: per-gallery sums, polymorphic join counts, exists.
async fn m10(db: &Db) -> Value {
    let sums: Vec<(String, i64, Option<i64>)> = Gallery::query()
        .left_joins(Gallery::artworks)
        .order(Gallery::name)
        .group(Gallery::name)
        .select((Gallery::name, count_of(Artwork::id), sum(Artwork::value)))
        .all(db)
        .await
        .unwrap();
    let notes: Vec<(String, i64)> = Gallery::query()
        .left_joins(Gallery::notes)
        .order(Gallery::name)
        .group(Gallery::name)
        .select((Gallery::name, count_of(Note::id)))
        .all(db)
        .await
        .unwrap();
    let with_notes: Vec<String> = Gallery::filter(Gallery::notes.exists())
        .order(Gallery::id)
        .select(Gallery::name)
        .all(db)
        .await
        .unwrap();
    let on_loan: Vec<i64> = Artwork::filter(Artwork::loans.exists())
        .order(Artwork::id)
        .select(Artwork::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|i: Id<Artwork>| i.into_inner())
        .collect();
    json!({"sums": sums.iter().map(|(n, c, s)| json!([n, c, s])).collect::<Vec<_>>(),
           "notes": notes.iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>(),
           "with_notes": with_notes, "on_loan": on_loan})
}

#[allow(dead_code)]
fn _now() -> Timestamp {
    Utc.with_ymd_and_hms(2025, 1, 1, 0, 30, 0).unwrap()
}
