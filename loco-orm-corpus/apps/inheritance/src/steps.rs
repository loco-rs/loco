//! Workload steps. Each returns the JSON `value` of CONVENTIONS section 3.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("I01", |db| Box::pin(i01(db))),
    ("I02", |db| Box::pin(i02(db))),
    ("I03", |db| Box::pin(i03(db))),
    ("I04", |db| Box::pin(i04(db))),
    ("I05", |db| Box::pin(i05(db))),
    ("I06", |db| Box::pin(i06(db))),
    ("I07", |db| Box::pin(i07(db))),
    ("I08", |db| Box::pin(i08(db))),
    ("I09", |db| Box::pin(i09(db))),
    ("I10", |db| Box::pin(i10(db))),
    ("I11", |db| Box::pin(i11(db))),
    ("I12", |db| Box::pin(i12(db))),
    ("I13", |db| Box::pin(i13(db))),
    ("I14", |db| Box::pin(i14(db))),
    ("I15", |db| Box::pin(i15(db))),
    ("I16", |db| Box::pin(i16(db))),
    ("I17", |db| Box::pin(i17(db))),
    ("I18", |db| Box::pin(i18(db))),
];

fn label(e: &Error) -> String {
    match e {
        Error::NotFound { .. } => "not_found".into(),
        Error::Decode { .. } => "subclass_not_found".into(),
        other => format!("{other}"),
    }
}

fn ids<T>(v: &[Id<T>]) -> Vec<i64> {
    v.iter().map(|i| *i.get()).collect()
}

fn kname(k: Option<Kind>) -> Value {
    json!(k.map(|k| k.as_db()))
}

/// The class a row is read as (Rails `record.class.name`).
fn class_of(a: &AnyAsset) -> &'static str {
    match a {
        AnyAsset::Asset(_) => "Asset",
        AnyAsset::Image(_) => "Image",
        AnyAsset::Video(_) => "Video",
        AnyAsset::Clip(_) => "Clip",
        AnyAsset::Document(_) => "Document",
    }
}

fn id_of(a: &AnyAsset) -> i64 {
    match a {
        AnyAsset::Asset(x) => *x.id.get(),
        AnyAsset::Image(x) => *x.id.get(),
        AnyAsset::Video(x) => *x.id.get(),
        AnyAsset::Clip(x) => *x.id.get(),
        AnyAsset::Document(x) => *x.id.get(),
    }
}

/// I01 every asset read as its own class. Order: total by id.
async fn i01(db: &Db) -> Value {
    let all = AnyAsset::all(Asset::query().order(Asset::id), db)
        .await
        .unwrap();
    Value::Array(all.iter().map(|a| json!([id_of(a), class_of(a)])).collect())
}

/// I02 counts per class: a subtype counts its descendants.
async fn i02(db: &Db) -> Value {
    json!({"asset": Asset::query().count(db).await.unwrap(), "image": Image::query().count(db).await.unwrap(),
           "video": Video::query().count(db).await.unwrap(), "clip": Clip::query().count(db).await.unwrap(),
           "document": Document::query().count(db).await.unwrap()})
}

/// I03 create through a subtype writes its own kind; the base writes none.
async fn i03(db: &Db) -> Value {
    let img = Image::new()
        .set(Image::name, "new.png")
        .create(db)
        .await
        .unwrap();
    let clip = Clip::new()
        .set(Clip::name, "new.mp4")
        .set(Clip::size, 10)
        .create(db)
        .await
        .unwrap();
    let vid = Video::new()
        .set(Video::name, "plain.mp4")
        .create(db)
        .await
        .unwrap();
    let base = Asset::new()
        .set(Asset::name, "untyped")
        .create(db)
        .await
        .unwrap();
    let doc = Document::new()
        .set(Document::name, "new.pdf")
        .create(db)
        .await
        .unwrap();
    json!({"image": img.kind.as_db(), "clip": clip.kind.as_db(), "video": vid.kind.as_db(), "base": kname(base.kind),
           "document": doc.kind.as_db(), "ids": [img.id.get(), clip.id.get(), vid.id.get(), base.id.get(), doc.id.get()]})
}

/// I04 find: through the base each row comes back as its class; through a wrong subtype it is not found.
async fn i04(db: &Db) -> Value {
    let mut by_base = vec![];
    for i in [1, 4, 6, 8] {
        let a = AnyAsset::find(Id::new(i), db).await.unwrap();
        by_base.push(json!([i, class_of(&a)]));
    }
    let wrong_image = Image::find(Id::new(6), db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let clip_as_video = Video::find(Id::new(4), db).await.map(|v| v.kind.as_db());
    let video_as_clip = Clip::find(Id::new(3), db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    json!({"by_base": by_base, "image_for_doc": wrong_image.err(), "clip_as_video": clip_as_video.ok(),
           "video_as_clip": video_as_clip.err()})
}

/// I05 becomes keeps the stored kind; becomes! changes it and the change is saved.
async fn i05(db: &Db) -> Value {
    let img = Image::find(Id::new(1), db).await.unwrap();
    let doc: Document = img.becomes().unwrap();
    let kept = doc.kind.as_db();
    let saved_kept = Asset::find(Id::new(1), db)
        .await
        .unwrap()
        .kind
        .map(|k| k.as_db());
    let banner = Image::find(Id::new(2), db).await.unwrap();
    let flipped = banner.becomes_as::<Document>().unwrap().kind.as_db();
    banner
        .becomes_as_changes::<Document>()
        .unwrap()
        .set(Document::name, "banner.pdf")
        .update(db)
        .await
        .unwrap();
    let after = Asset::find(Id::new(2), db).await.unwrap();
    json!({"becomes_kind": kept, "db_after_becomes": saved_kept, "becomes_bang_kind": flipped,
           "db_after_bang_save": [kname(after.kind), after.name]})
}

/// I06 bulk writes through a subtype touch only its kinds.
async fn i06(db: &Db) -> Value {
    let n = Video::filter(Video::size.gt(1000))
        .change()
        .set(Video::size, Video::size + 1)
        .update_all(db)
        .await
        .unwrap();
    let sizes: Vec<(Id<Asset>, i32)> = Asset::query()
        .order(Asset::id)
        .select((Asset::id, Asset::size))
        .all(db)
        .await
        .unwrap();
    json!({"n": n, "sizes": sizes.iter().map(|(i, s)| json!([i.get(), s])).collect::<Vec<_>>()})
}

/// I07 a discriminator the family does not know.
async fn i07(db: &Db) -> Value {
    raw::execute("INSERT INTO assets (id, kind, name, size, created_at, updated_at) VALUES (99, 'Bogus', 'bogus', 0, '2026-03-01 12:00:00.000000', '2026-03-01 12:00:00.000000')")
        .run(db).await.unwrap();
    let all = AnyAsset::all(Asset::query(), db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let images = Image::query().count(db).await.unwrap();
    raw::execute("DELETE FROM assets WHERE id = 99")
        .run(db)
        .await
        .unwrap();
    json!({"all": all.err(), "images_ok": images})
}

/// I08 delete_all through a subtype keeps the siblings.
async fn i08(db: &Db) -> Value {
    let n = Clip::filter(Clip::size.lt(2000))
        .delete_all(db)
        .await
        .unwrap();
    let left = Asset::filter(Asset::kind.eq(Kind::Clip))
        .ids(db)
        .await
        .unwrap();
    json!({"deleted": n, "clips_left": ids(&left), "videos": Video::query().count(db).await.unwrap()})
}

/// I09 an association to a subtype reads the subtype's kinds only.
async fn i09(db: &Db) -> Value {
    let folders = Folder::query()
        .includes(Folder::videos)
        .includes(Folder::assets)
        .order(Folder::id)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        folders
            .iter()
            .map(|f| {
                json!({"folder": f.id.get(), "videos": f.videos().iter().map(|v| *v.id.get()).collect::<Vec<_>>(),
                       "assets": f.assets().iter().map(|a| *a.id.get()).collect::<Vec<_>>()})
            })
            .collect(),
    )
}

// ---- abstract superclass -------------------------------------------------------------

impl Content for Review {
    fn headline(&self) -> String {
        self.title.to_uppercase()
    }
    fn long_form(&self) -> bool {
        self.words >= 1000
    }
}
impl Content for Essay {
    fn headline(&self) -> String {
        self.title.to_uppercase()
    }
    fn long_form(&self) -> bool {
        self.words >= 1000
    }
}

/// I10 STI under an abstract class: the base_class is Article, Content has no table.
async fn i10(db: &Db) -> Value {
    let all = AnyArticle::all(Article::query().order(Article::id), db)
        .await
        .unwrap();
    Value::Array(
        all.iter()
            .map(|a| match a {
                AnyArticle::Article(x) => json!({"id": x.id.get(), "class": "Article", "base": "Article"}),
                AnyArticle::Review(x) => json!({"id": x.id.get(), "class": "Review", "base": "Article", "headline": x.headline(), "long": x.long_form()}),
                AnyArticle::Essay(x) => json!({"id": x.id.get(), "class": "Essay", "base": "Article", "headline": x.headline(), "long": x.long_form()}),
            })
            .collect(),
    )
}

/// I11 delegated_type reads. Order: total by entry id.
async fn i11(db: &Db) -> Value {
    let entries = Entry::query().order(Entry::id).all(db).await.unwrap();
    let mut out = vec![];
    for e in &entries {
        let msg = e.message(db).await.unwrap();
        out.push(json!({"id": e.id.get(), "class": e.entryable_class().name(), "message?": e.is_message(), "remark?": e.is_remark(),
                        "message_id": e.message_id().map(|i| *i.get()), "subject": msg.map(|m| m.subject)}));
    }
    let messages = Entry::messages().order(Entry::id).ids(db).await.unwrap();
    json!({"entries": out, "messages_scope": ids(&messages), "types": Entry::entryable_types().len()})
}

/// I12 delegated_type writes.
async fn i12(db: &Db) -> Value {
    let m = Message::new()
        .set(Message::subject, "third")
        .create(db)
        .await
        .unwrap();
    let e = Entry::new()
        .set_morph(Entry::entryable, m.id)
        .create(db)
        .await
        .unwrap();
    let r = Remark::new()
        .set(Remark::body, "second!")
        .create(db)
        .await
        .unwrap();
    let e2 = Entry::new()
        .set_morph(Entry::entryable, r.id)
        .create(db)
        .await
        .unwrap();
    let built = Entry::build_entryable(EntryEntryableClass::Remark);
    let counts: Vec<(String, i64)> = raw::query::<(String, i64)>("SELECT entryable_type, COUNT(*) FROM entries GROUP BY entryable_type ORDER BY entryable_type").all(db).await.unwrap();
    json!({"e1": e.entryable_class().name(), "e2": e2.entryable_class().name(), "built": built.class().name(), "stored": counts})
}

/// I13 polymorphic over STI: what is stored, and what loads. Order: total by note id.
async fn i13(db: &Db) -> Value {
    let notes = Note::query()
        .includes(Note::subject)
        .order(Note::id)
        .all(db)
        .await
        .unwrap();
    let stored: Vec<(i64, String)> =
        raw::query::<(i64, String)>("SELECT id, subject_type FROM notes ORDER BY id")
            .all(db)
            .await
            .unwrap();
    json!({"stored": stored, "loaded": notes.iter().map(|n| match n.subject() {
        NoteSubjectRecord::Asset(a) => json!(["Asset", a.id.get(), kname(a.kind)]),
        NoteSubjectRecord::Article(a) => json!(["Article", a.id.get(), a.title]),
    }).collect::<Vec<_>>()})
}

/// I14 a note written for a subtype stores the base class name.
async fn i14(db: &Db) -> Value {
    let clip = Clip::find(Id::new(5), db).await.unwrap();
    let n = Note::new()
        .set_morph(Note::subject, Id::<Asset>::new(*clip.id.get()))
        .set(Note::body, "on a clip")
        .create(db)
        .await
        .unwrap();
    let stored: Vec<(String,)> =
        raw::query::<(String,)>("SELECT subject_type FROM notes WHERE body = 'on a clip'")
            .all(db)
            .await
            .unwrap();
    let on_assets = Note::filter(Note::subject.is_a::<Asset>())
        .count(db)
        .await
        .unwrap();
    json!({"stored": stored[0].0, "id": n.id.get(), "on_assets": on_assets})
}

/// I15 two subtypes in one query (`or`). Order: total by id.
async fn i15(db: &Db) -> Value {
    let rows = Image::query()
        .widen::<Asset>()
        .or(Document::query().widen::<Asset>())
        .order(Asset::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|a| json!([a.id.get(), kname(a.kind)]))
        .collect::<Vec<_>>())
}

/// I16 rows per kind (NULL included). Order: total by kind, NULL first.
async fn i16(db: &Db) -> Value {
    let g: Vec<(Option<Kind>, i64)> = Asset::query()
        .group(Asset::kind)
        .select((Asset::kind, count()))
        .all(db)
        .await
        .unwrap();
    let mut g: Vec<(Option<&str>, i64)> = g
        .into_iter()
        .map(|(k, n)| (k.map(|k| k.as_db()), n))
        .collect();
    g.sort();
    json!(g)
}

/// I17 a subtype column and the kind of an update.
async fn i17(db: &Db) -> Value {
    let clip = Clip::find(Id::new(5), db).await.unwrap();
    let c = clip.change().set(Clip::size, 1).update(db).await.unwrap();
    let again = Asset::find(Id::new(*c.id.get()), db).await.unwrap();
    json!({"kind": c.kind.as_db(), "size": again.size, "name": again.name})
}

/// I18 a polymorphic reference whose target row is gone: `optional()` loads it as nil (Rails' default).
async fn i18(db: &Db) -> Value {
    let doc = Document::find(Id::new(7), db).await.unwrap();
    Note::new()
        .set_morph(Note::subject, Id::<Asset>::new(*doc.id.get()))
        .set(Note::body, "on readme")
        .create(db)
        .await
        .unwrap();
    doc.destroy(db).await.unwrap();
    let strict = Note::query()
        .includes(Note::subject)
        .all(db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let notes = Note::query()
        .includes(Note::subject.optional())
        .order(Note::id)
        .all(db)
        .await
        .unwrap();
    json!({"strict": strict.err(), "loaded": notes.iter().map(|n| match n.subject() {
        Some(NoteSubjectRecord::Asset(a)) => json!(["Asset", a.id.get()]),
        Some(NoteSubjectRecord::Article(a)) => json!(["Article", a.id.get()]),
        None => json!(null),
    }).collect::<Vec<_>>()})
}
