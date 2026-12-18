//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

use loco_orm::expr::{count, JsonPath};
use loco_orm::pg::{to_tsvector, websearch_to_tsquery, TsvectorOps, Weight};
use loco_orm::prelude::*;
use loco_orm::LikePattern;
use serde_json::{json, Map, Value};

use crate::schema::{Article, Author, Revision, Section, Tag, Tagging};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (full-text search and jsonb containment apply).
pub static PG: AtomicBool = AtomicBool::new(false);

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
    ("N10", |db| Box::pin(n10(db))),
    ("N11", |db| Box::pin(n11(db))),
    ("N12", |db| Box::pin(n12(db))),
    ("N13", |db| Box::pin(n13(db))),
    ("N14", |db| Box::pin(n14(db))),
    ("N15", |db| Box::pin(n15(db))),
    ("N16", |db| Box::pin(n16(db))),
    ("N17", |db| Box::pin(n17(db))),
];

fn now() -> Timestamp {
    chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS, 0).unwrap()
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn label(e: &Error) -> String {
    e.label().to_string()
}

/// N01 published articles per section (zero-filled), by section name.
async fn n01(db: &Db) -> Value {
    let rows: Vec<(String, i64)> = Article::query()
        .joins(Article::section)
        .filter(Article::status.eq("published") & Article::published_at.le(now()))
        .group(Section::name)
        .select((Section::name, count()))
        .all(db)
        .await
        .unwrap();
    let sections = Section::query().order(Section::name).all(db).await.unwrap();
    json!(sections
        .iter()
        .map(|s| {
            let n = rows.iter().find(|r| r.0 == s.name).map_or(0, |r| r.1);
            json!({"section": s.name, "published": n})
        })
        .collect::<Vec<_>>())
}

/// N02 scheduled articles whose `publish_at` has passed (inclusive of NOW), then the ones still waiting.
async fn n02(db: &Db) -> Value {
    let due = Article::filter(Article::status.eq("scheduled") & Article::publish_at.le(now()))
        .order(Article::publish_at)
        .order(Article::id)
        .all(db)
        .await
        .unwrap();
    let later = Article::filter(Article::status.eq("scheduled") & Article::publish_at.gt(now()))
        .order(Article::id)
        .all(db)
        .await
        .unwrap();
    json!({"due": due.iter().map(|a| json!([a.id.get(), a.publish_at.map(ts)])).collect::<Vec<_>>(),
           "waiting": later.iter().map(|a| a.id.get()).collect::<Vec<_>>()})
}

/// N03 front page: five newest published, with author names.
async fn n03(db: &Db) -> Value {
    front_page(db).await
}

async fn front_page(db: &Db) -> Value {
    let rows: Vec<(Id<Article>, String, String, Option<Timestamp>)> = Article::query()
        .joins(Article::author)
        .filter(Article::status.eq("published") & Article::published_at.le(now()))
        .select((
            Article::id,
            Article::title,
            Author::name,
            Article::published_at,
        ))
        .order(Article::published_at.desc().nulls_last())
        .order(Article::id)
        .limit(5)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(i, t, a, p)| json!({"id": i.get(), "title": t, "by": a, "at": p.map(ts)}))
        .collect::<Vec<_>>())
}

/// Tag cloud rows: (tag, published articles tagged), count desc then name; `section` narrows it.
async fn cloud(db: &Db, section: Option<i64>) -> Value {
    let mut cond = Article::status.eq("published") & Article::published_at.le(now());
    if let Some(s) = section {
        cond = cond & Article::section_id.eq(Id::new(s));
    }
    let rows: Vec<(String, i64)> = Tagging::query()
        .joins(Tagging::tag)
        .joins(Tagging::article)
        .filter(cond)
        .group(Tag::name)
        .having(count().ge(1))
        .select((Tag::name, count()))
        .order(count().desc())
        .order(Tag::name)
        .all(db)
        .await
        .unwrap();
    // Weight 1..=5 by linear bucket between the smallest and largest count (display-only, app side).
    let (min, max) = (
        rows.iter().map(|r| r.1).min().unwrap_or(0),
        rows.iter().map(|r| r.1).max().unwrap_or(0),
    );
    json!(rows
        .into_iter()
        .map(|(t, n)| {
            let w = if max == min {
                3
            } else {
                1 + (4 * (n - min)) / (max - min)
            };
            json!({"tag": t, "n": n, "weight": w})
        })
        .collect::<Vec<_>>())
}

/// N04 tag cloud over all published articles.
async fn n04(db: &Db) -> Value {
    cloud(db, None).await
}

/// N05 tag cloud for the culture section.
async fn n05(db: &Db) -> Value {
    cloud(db, Some(3)).await
}

/// N06 articles per author with at least one published (zero-filled), views summed.
async fn n06(db: &Db) -> Value {
    let rows: Vec<(String, i64)> = Article::query()
        .joins(Article::author)
        .filter(Article::status.eq("published"))
        .group(Author::name)
        .select((Author::name, count()))
        .all(db)
        .await
        .unwrap();
    let busy: Vec<(String, i64)> = Article::query()
        .joins(Article::author)
        .filter(Article::status.eq("published"))
        .group(Author::name)
        .having(count().ge(2))
        .select((Author::name, count()))
        .order(count().desc())
        .order(Author::name)
        .all(db)
        .await
        .unwrap();
    let authors = Author::query().order(Author::name).all(db).await.unwrap();
    json!({"all": authors.iter().map(|a| json!([a.name, rows.iter().find(|r| r.0 == a.name).map_or(0, |r| r.1)])).collect::<Vec<_>>(),
           "busy": busy})
}

/// N07 pages of 3 over the published stream, page 2 and a page past the end.
async fn n07(db: &Db) -> Value {
    let q = || {
        Article::filter(Article::status.eq("published"))
            .order(Article::published_at.desc().nulls_last())
            .order(Article::id)
    };
    let p2 = q().paginate(2, 3, db).await.unwrap();
    let p9 = q().paginate(9, 3, db).await.unwrap();
    json!({"page2": p2.items.iter().map(|a| a.id.get()).collect::<Vec<_>>(),
           "total_items": p2.total_items, "total_pages": p2.total_pages,
           "past_end": p9.items.len(), "past_end_total": p9.total_items})
}

/// Search published articles. PostgreSQL: ranked full text (`websearch_to_tsquery`, `ts_rank` over the
/// weighted tsvector, GIN-backed) through `raw::query` (SPEC gap G1: no typed match/rank form).
/// SQLite: every term (or the quoted phrase) must appear in title or body, typed `LIKE`, by id.
async fn search(db: &Db, q: &str) -> Value {
    if PG.load(Ordering::Relaxed) {
        let doc = to_tsvector("english", Article::title)
            .set_weight(Weight::A)
            .concat_vector(to_tsvector("english", Article::body).set_weight(Weight::B));
        let query = websearch_to_tsquery("english", q);
        let rows: Vec<(Id<Article>, f64)> = Article::query()
            .filter(Article::status.eq("published") & doc.clone().matches(query.clone()))
            .select((Article::id, doc.clone().rank(query.clone())))
            .order(doc.rank(query).desc())
            .order(Article::id)
            .all(db)
            .await
            .unwrap();
        let rows: Vec<(i64, String)> = rows
            .into_iter()
            .map(|(i, r)| (*i.get(), format!("{r:.4}")))
            .collect();
        json!(rows
            .into_iter()
            .map(|(i, r)| json!([i, r]))
            .collect::<Vec<_>>())
    } else {
        let terms: Vec<String> = if q.starts_with('"') && q.ends_with('"') && q.len() > 1 {
            vec![q[1..q.len() - 1].to_string()]
        } else {
            q.split_whitespace().map(str::to_string).collect()
        };
        let mut cond = Article::status.eq("published");
        for t in &terms {
            let pat = format!(
                "%{}%",
                t.replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_")
            );
            cond = cond
                & (Article::title.ilike(LikePattern::new(pat.clone()).escape('\\'))
                    | Article::body.ilike(LikePattern::new(pat).escape('\\')));
        }
        let rows = Article::filter(cond)
            .order(Article::id)
            .all(db)
            .await
            .unwrap();
        json!(rows.iter().map(|a| json!([a.id.get()])).collect::<Vec<_>>())
    }
}

/// N08 single-term search.
async fn n08(db: &Db) -> Value {
    json!({"election": search(db, "election").await, "database": search(db, "database").await})
}

/// N09 two-term search (both must match).
async fn n09(db: &Db) -> Value {
    json!({"database fast": search(db, "database fast").await,
           "climate deal": search(db, "climate deal").await})
}

/// N10 phrase search and a query with no match.
async fn n10(db: &Db) -> Value {
    json!({"phrase": search(db, "\"full text\"").await, "none": search(db, "zeppelin").await})
}

/// N11 revision history of article 1, oldest first.
async fn n11(db: &Db) -> Value {
    let revs = Revision::filter(Revision::article_id.eq(Id::new(1)))
        .order(Revision::number)
        .all(db)
        .await
        .unwrap();
    json!(revs
        .iter()
        .map(|r| json!({"n": r.number, "diff": r.diff.0, "at": ts(r.created_at)}))
        .collect::<Vec<_>>())
}

/// N12 which revisions changed `status`: a typed JSON key read on both dialects, and jsonb
/// containment (`@>`) on PostgreSQL, `unsupported` on SQLite.
async fn n12(db: &Db) -> Value {
    let with_status = Revision::filter(Revision::diff.text_at(&["status", "to"]).is_not_null())
        .order(Revision::id)
        .all(db)
        .await
        .unwrap();
    let published =
        Revision::filter(Revision::diff.contains(Json(json!({"status": {"to": "published"}}))))
            .order(Revision::id)
            .all(db)
            .await
            .map(|v| v.iter().map(|r| json!(r.id.get())).collect::<Vec<_>>())
            .map_err(|e| label(&e));
    json!({"has_status": with_status.iter().map(|r| r.id.get()).collect::<Vec<_>>(),
           "contains": published.map_err(Value::from).map_or_else(|e| e, |v| json!(v))})
}

/// N13 constraint errors: duplicate slug, unknown status, delete of a section that has articles.
async fn n13(db: &Db) -> Value {
    let dup = Article::new()
        .set(Article::section_id, Id::new(1))
        .set(Article::author_id, Id::new(1))
        .set(Article::slug, "election-results")
        .set(Article::title, "Dup")
        .set(Article::body, "dup")
        .set(Article::status, "draft")
        .set(Article::views, 0)
        .set(Article::revision_no, 0)
        .create(db)
        .await
        .err()
        .map(|e| label(&e));
    let bad = Article::new()
        .set(Article::section_id, Id::new(1))
        .set(Article::author_id, Id::new(1))
        .set(Article::slug, "bogus")
        .set(Article::title, "Bogus")
        .set(Article::body, "bogus")
        .set(Article::status, "live")
        .set(Article::views, 0)
        .set(Article::revision_no, 0)
        .create(db)
        .await
        .err()
        .map(|e| label(&e));
    let fk = Section::find(Id::new(1), db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .err()
        .map(|e| label(&e));
    json!({"dup_slug": dup, "bad_status": bad, "delete_section": fk,
           "articles": Article::query().count(db).await.unwrap()})
}

/// JSON diff of two field sets: `{field: {"from": old, "to": new}}` for each field that differs.
fn diff(old: &[(&str, Value)], new: &[(&str, Value)]) -> Value {
    // Ruby iterates `old.sort` (D1363): field names in sorted order, and Json<Value> keeps that order (D1036).
    let mut pairs: Vec<_> = old.iter().zip(new).collect();
    pairs.sort_by_key(|((k, _), _)| *k);
    let mut m = Map::new();
    for ((k, a), (_, b)) in pairs {
        if a != b {
            m.insert((*k).to_string(), json!({"from": a, "to": b}));
        }
    }
    Value::Object(m)
}

/// Edit an article, recording a revision whose diff is the changed fields; no change, no revision.
async fn edit(db: &Db, id: i64, title: &str, body: &str) -> Value {
    let r: Result<Value, Error> = db
        .transaction(async |tx| {
            let a = Article::find(Id::new(id), tx).await?;
            let d = diff(
                &[("title", json!(a.title)), ("body", json!(a.body))],
                &[("title", json!(title)), ("body", json!(body))],
            );
            if d.as_object().unwrap().is_empty() {
                return Ok(json!({"revision": null}));
            }
            let n = a.revision_no + 1;
            Revision::new()
                .set(Revision::article_id, a.id)
                .set(Revision::number, n)
                .set(Revision::diff, Json(d.clone()))
                .set(Revision::created_at, now())
                .create(tx)
                .await?;
            a.change()
                .set(Article::title, title)
                .set(Article::body, body)
                .set(Article::revision_no, n)
                .update(tx)
                .await?;
            Ok(json!({"revision": n, "diff": d}))
        })
        .await;
    r.unwrap_or_else(|e| json!({"error": label(&e)}))
}

/// N14 edit article 4 (two fields change), then the same edit again (no change, no revision).
async fn n14(db: &Db) -> Value {
    let first = edit(
        db,
        4,
        "A database written in Rust, benchmarked",
        "The new database engine is written in Rust; published benchmarks show fast queries and safe concurrency.",
    )
    .await;
    let again = edit(
        db,
        4,
        "A database written in Rust, benchmarked",
        "The new database engine is written in Rust; published benchmarks show fast queries and safe concurrency.",
    )
    .await;
    let revs = Revision::filter(Revision::article_id.eq(Id::new(4)))
        .order(Revision::number)
        .all(db)
        .await
        .unwrap();
    json!({"first": first, "again": again, "revisions": revs.len()})
}

/// N15 search after the edit: the new word is found (vector regenerated), the old title still is.
async fn n15(db: &Db) -> Value {
    json!({"benchmarks": search(db, "benchmarks").await, "rust": search(db, "rust").await})
}

/// N16 scheduled publish: every scheduled article with `publish_at <= NOW` becomes published at its
/// own `publish_at`, in one bulk update; a second run publishes nothing.
async fn n16(db: &Db) -> Value {
    let run = || async {
        db.transaction(async |tx| {
            Article::filter(Article::status.eq("scheduled") & Article::publish_at.le(now()))
                .change()
                .set(Article::status, "published")
                .set(Article::published_at, Article::publish_at)
                .update_all(tx)
                .await
        })
        .await
        .map_err(|e: Error| label(&e))
    };
    let first = run().await.unwrap();
    let second = run().await.unwrap();
    let rows = Article::filter(Article::id.in_list([Id::new(9), Id::new(10), Id::new(11)]))
        .order(Article::id)
        .all(db)
        .await
        .unwrap();
    json!({"first": first, "second": second,
           "rows": rows.iter().map(|a| json!([a.id.get(), a.status, a.published_at.map(ts)])).collect::<Vec<_>>()})
}

/// N17 front page and tag cloud after the publish run.
async fn n17(db: &Db) -> Value {
    json!({"front": front_page(db).await, "cloud": cloud(db, None).await})
}
