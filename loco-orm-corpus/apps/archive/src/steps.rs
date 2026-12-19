//! Archive steps A01..A17 (D1841): strict_loading, preload / eager_load / includes with conditions, left joins,
//! merged association scopes, find_each with includes. Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::{count, count_of};
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Author, Collection, Document, Label, Review};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("A01", |db| Box::pin(a01(db))),
    ("A02", |db| Box::pin(a02(db))),
    ("A03", |db| Box::pin(a03(db))),
    ("A04", |db| Box::pin(a04(db))),
    ("A05", |db| Box::pin(a05(db))),
    ("A06", |db| Box::pin(a06(db))),
    ("A07", |db| Box::pin(a07(db))),
    ("A08", |db| Box::pin(a08(db))),
    ("A09", |db| Box::pin(a09(db))),
    ("A10", |db| Box::pin(a10(db))),
    ("A11", |db| Box::pin(a11(db))),
    ("A12", |db| Box::pin(a12(db))),
    ("A13", |db| Box::pin(a13(db))),
    ("A14", |db| Box::pin(a14(db))),
    ("A15", |db| Box::pin(a15(db))),
    ("A16", |db| Box::pin(a16(db))),
    ("A17", |db| Box::pin(a17(db))),
];

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn pairs(v: Vec<(String, i64)>) -> Vec<Value> {
    v.into_iter().map(|(n, c)| json!([n, c])).collect()
}

async fn titles(q: Query<Document>, db: &Db) -> Vec<String> {
    q.select(Document::title).all(db).await.unwrap()
}

/// A01 includes without a condition on the association: a preload.
async fn a01(db: &Db) -> Value {
    let cs = Collection::query()
        .order(Collection::id)
        .includes(Collection::documents)
        .all(db)
        .await
        .unwrap();
    json!(cs
        .iter()
        .map(|c| json!([
            c.name,
            sorted(c.documents().iter().map(|d| d.title.clone()).collect())
        ]))
        .collect::<Vec<_>>())
}

/// A02 includes with a condition on the association's table: a join, and the collection holds only the matches.
async fn a02(db: &Db) -> Value {
    let cs = Collection::query()
        .eager_load(Collection::documents)
        .filter(Document::published.eq(true))
        .order(Collection::id)
        .all(db)
        .await
        .unwrap();
    json!(cs
        .iter()
        .map(|c| json!([
            c.name,
            sorted(c.documents().iter().map(|d| d.title.clone()).collect())
        ]))
        .collect::<Vec<_>>())
}

/// A03 preload keeps whole collections; a condition on the parent only.
async fn a03(db: &Db) -> Value {
    let cs = Collection::query()
        .filter(Collection::tier.eq(1))
        .order(Collection::id)
        .includes(Collection::documents)
        .all(db)
        .await
        .unwrap();
    json!(cs
        .iter()
        .map(|c| json!([
            c.name,
            sorted(c.documents().iter().map(|d| d.title.clone()).collect())
        ]))
        .collect::<Vec<_>>())
}

/// A04 eager_load with a condition on the child, an order and a limit: the limit cuts parents, not joined rows.
async fn a04(db: &Db) -> Value {
    let flagged = || {
        Document::query()
            .eager_load(Document::reviews)
            .filter(Review::flagged.eq(true))
    };
    let page = flagged()
        .order(Document::id)
        .limit(2)
        .all(db)
        .await
        .unwrap();
    json!({
        "page": page.iter().map(|d| {
            let mut scores: Vec<i32> = d.reviews().iter().map(|r| r.score).collect();
            scores.sort();
            json!([d.title, scores])
        }).collect::<Vec<_>>(),
        "count": flagged().count(db).await.unwrap(),
        "ids": flagged().order(Document::id).ids(db).await.unwrap().into_iter().map(Id::into_inner).collect::<Vec<_>>(),
    })
}

/// A05 left_outer_joins: rows with no match, counts that keep the zero.
async fn a05(db: &Db) -> Value {
    let per_doc: Vec<(String, i64)> = Document::query()
        .left_joins(Document::reviews)
        .group(Document::title)
        .order(Document::title)
        .select((Document::title, count_of(Review::id)))
        .all(db)
        .await
        .unwrap();
    let per_author: Vec<(String, i64)> = Author::query()
        .left_joins(Author::documents)
        .group(Author::name)
        .order(Author::name)
        .select((Author::name, count_of(Document::id)))
        .all(db)
        .await
        .unwrap();
    json!({
        "no_reviews": Document::query().left_joins(Document::reviews).filter(Review::id.is_null()).order(Document::id).select(Document::title).all(db).await.unwrap(),
        "per_doc": pairs(per_doc),
        "per_author": pairs(per_author),
        "inner_rows": Document::query().joins(Document::reviews).count(db).await.unwrap(),
        "left_rows": Document::query().left_joins(Document::reviews).count(db).await.unwrap(),
        "left_distinct": Document::query().left_joins(Document::reviews).distinct().count(db).await.unwrap(),
    })
}

/// A06 joins repeat the parent; distinct, group and having tame it.
async fn a06(db: &Db) -> Value {
    let busy: Vec<(String, i64)> = Document::query()
        .joins(Document::reviews)
        .group(Document::title)
        .having(count_of(Review::id).gt(1))
        .order(Document::title)
        .select((Document::title, count_of(Review::id)))
        .all(db)
        .await
        .unwrap();
    json!({
        "rows": Document::query().joins(Document::reviews).count(db).await.unwrap(),
        "distinct": Document::query().joins(Document::reviews).distinct().count(db).await.unwrap(),
        "flagged": Document::query().joins(Document::reviews).filter(Review::flagged.eq(true)).distinct().order(Document::title).select(Document::title).all(db).await.unwrap(),
        "busy": pairs(busy),
        "multi": Document::query().joins(Document::reviews).joins(Document::labels).count(db).await.unwrap(),
        "multi_left": Document::query().left_joins(Document::reviews).left_joins(Document::labels).count(db).await.unwrap(),
    })
}

/// A07 merge of scopes of the same and of a joined model.
async fn a07(db: &Db) -> Value {
    let published = || Document::filter(Document::published.eq(true));
    json!({
        "joined": Collection::query().joins(Collection::documents).merge_joined(published()).distinct().order(Collection::name).select(Collection::name).all(db).await.unwrap(),
        "review_scopes": Document::query()
            .joins(Document::reviews)
            .merge_joined(Review::filter(Review::flagged.eq(true)))
            .merge_joined(Review::filter(Review::score.ge(2)))
            .distinct().order(Document::title).select(Document::title).all(db).await.unwrap(),
        "same_model": titles(Document::filter(Document::year.le(1990)).merge(published()).order(Document::id), db).await,
        "replaced": titles(Document::filter(Document::published.eq(false)).merge(published()).order(Document::id), db).await,
        "ordered": titles(Document::query().order(Document::year).merge(Document::query().order(Document::title)).limit(3), db).await,
    })
}

/// A08 merge into an association relation, and the scoped association itself.
async fn a08(db: &Db) -> Value {
    let c = Collection::find(1, db).await.unwrap();
    let pre = Collection::query()
        .order(Collection::id)
        .includes(Collection::published_documents)
        .all(db)
        .await
        .unwrap();
    json!({
        "merged": titles(c.related(Collection::documents).merge(Document::filter(Document::published.eq(true))).order(Document::id), db).await,
        "scoped": titles(c.related(Collection::published_documents), db).await,
        "preload": pre.iter().map(|x| json!([x.name, x.published_documents().iter().map(|d| d.title.clone()).collect::<Vec<_>>()])).collect::<Vec<_>>(),
        "narrowed": titles(c.related(Collection::published_documents).filter(Document::year.le(1960)), db).await,
    })
}

/// A09 includes and joins over a scoped association.
async fn a09(db: &Db) -> Value {
    let good = Document::query()
        .order(Document::id)
        .includes(Document::good_reviews)
        .all(db)
        .await
        .unwrap();
    json!({
        "good": good.iter().map(|d| json!([d.title, d.good_reviews().iter().map(|r| r.score).collect::<Vec<_>>()])).collect::<Vec<_>>(),
        "joined": Document::query().joins(Document::good_reviews).distinct().order(Document::title).select(Document::title).all(db).await.unwrap(),
        "missing": titles(Document::filter(Document::good_reviews.missing()).order(Document::id), db).await,
    })
}

/// A10 nested includes over several associations.
async fn a10(db: &Db) -> Value {
    let cs = Collection::query()
        .order(Collection::id)
        .includes(
            Collection::documents
                .order(Document::id)
                .includes(Document::reviews)
                .includes(Document::author)
                .includes(Document::labels),
        )
        .all(db)
        .await
        .unwrap();
    json!(cs
        .iter()
        .map(|c| json!([
            c.name,
            c.documents()
                .iter()
                .map(|d| json!([
                    d.title,
                    d.reviews().len(),
                    d.author().map(|a| a.name.clone()),
                    sorted(
                        d.labels()
                            .iter()
                            .map(|l| l.name.clone())
                            .collect::<Vec<String>>()
                    )
                ]))
                .collect::<Vec<_>>()
        ]))
        .collect::<Vec<_>>())
}

fn refusal<T>(r: Result<T>) -> Value {
    match r {
        Err(Error::StrictLoading { .. }) => json!("strict_loading"),
        Err(e) => json!(format!("{e:?}")),
        Ok(_) => json!("ok"),
    }
}

/// A11 strict_loading on a query: a lazy association read is refused, a preloaded one is not, and the mark
/// reaches the preloaded rows.
async fn a11(db: &Db) -> Value {
    let docs = Document::query()
        .strict_loading()
        .order(Document::id)
        .all(db)
        .await
        .unwrap();
    let loaded = Document::query()
        .strict_loading()
        .includes(Document::reviews)
        .order(Document::id)
        .all(db)
        .await
        .unwrap();
    let nested = Collection::query()
        .strict_loading()
        .includes(Collection::documents)
        .order(Collection::id)
        .all(db)
        .await
        .unwrap();
    let plain = Document::query()
        .order(Document::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({
        "marked": docs.iter().all(|d| d.is_strict_loading()),
        "lazy": refusal(docs[0].related(Document::reviews).all(db).await),
        "lazy_belongs": refusal(docs[0].related(Document::collection).sole(db).await),
        "preloaded": loaded[0].reviews().len(),
        "nested": refusal(nested[0].documents()[0].related(Document::reviews).all(db).await),
        "nested_mark": nested[0].documents().iter().all(|d| d.is_strict_loading()),
        "plain": plain.related(Document::reviews).count(db).await.unwrap(),
    })
}

/// A12 strict_loading on one record, and on one association (the option of the relation).
async fn a12(db: &Db) -> Value {
    let d = Document::query()
        .order(Document::id)
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .strict_loading();
    let authors = Author::query()
        .includes(Author::documents)
        .order(Author::id)
        .all(db)
        .await
        .unwrap();
    let lazy = Author::find(1, db)
        .await
        .unwrap()
        .related(Author::documents)
        .all(db)
        .await;
    let mut child: Vec<i32> = authors[0].documents()[0]
        .related(Document::reviews)
        .select(Review::score)
        .all(db)
        .await
        .unwrap_or_default();
    child.sort();
    json!({
        "record": refusal(d.related(Document::reviews).all(db).await),
        "flag": d.is_strict_loading(),
        "option_preload": authors[0].documents().iter().map(|x| x.title.clone()).collect::<Vec<_>>(),
        "option_marked": authors[0].documents().iter().all(|x| x.is_strict_loading()),
        "option_lazy": refusal(lazy),
        "option_child": child,
        "owner_marked": authors[0].is_strict_loading(),
    })
}

/// A13 find_each with includes.
async fn a13(db: &Db) -> Value {
    let out = std::sync::Mutex::new(Vec::new());
    Document::query()
        .includes(Document::reviews)
        .includes(Document::author)
        .batch_size(2)
        .find_each(db, async |d| {
            out.lock().unwrap().push(json!([
                d.title,
                d.reviews().len(),
                d.author().map(|a| a.name.clone())
            ]));
            Ok(())
        })
        .await
        .unwrap();
    json!(out.into_inner().unwrap())
}

/// A14 find_in_batches with includes and a condition.
async fn a14(db: &Db) -> Value {
    let out = std::sync::Mutex::new(Vec::new());
    Document::filter(Document::published.eq(true))
        .includes(Document::labels)
        .batch_size(3)
        .find_in_batches(db, async |batch| {
            out.lock().unwrap().push(json!(batch
                .iter()
                .map(|d| json!([
                    d.title,
                    sorted(d.labels().iter().map(|l: &Label| l.name.clone()).collect())
                ]))
                .collect::<Vec<_>>()));
            Ok(())
        })
        .await
        .unwrap();
    json!(out.into_inner().unwrap())
}

/// A15 where.missing and where.associated on a belongs_to and a has_many.
async fn a15(db: &Db) -> Value {
    json!({
        "no_author": titles(Document::filter(Document::author.missing()).order(Document::id), db).await,
        "with_author": titles(Document::filter(Document::author.exists()).order(Document::id), db).await,
        "reviewed": titles(Document::filter(Document::reviews.exists()).distinct().order(Document::title), db).await,
        "unreviewed": titles(Document::filter(Document::reviews.missing()).order(Document::id), db).await,
        "no_docs": Collection::filter(Collection::documents.missing()).select(Collection::name).all(db).await.unwrap(),
    })
}

/// A16 counts: eager_load counts parents once, a left join counts rows.
async fn a16(db: &Db) -> Value {
    json!({
        "eager": Collection::query().eager_load(Collection::documents).count(db).await.unwrap(),
        "left": Collection::query().left_joins(Collection::documents).count(db).await.unwrap(),
        "eager_filtered": Collection::query().eager_load(Collection::documents).filter(Document::published.eq(true)).count(db).await.unwrap(),
        "includes_ids": Collection::query().eager_load(Collection::documents).filter(Document::published.eq(false)).order(Collection::id).ids(db).await.unwrap().into_iter().map(Id::into_inner).collect::<Vec<_>>(),
        "distinct_names": Collection::query().left_joins(Collection::documents).distinct().order(Collection::name).select(Collection::name).all(db).await.unwrap(),
    })
}

/// A17 a has_many through, read in every way.
async fn a17(db: &Db) -> Value {
    let c = Collection::find(1, db).await.unwrap();
    let pre = Collection::query()
        .order(Collection::id)
        .includes(Collection::reviews)
        .all(db)
        .await
        .unwrap();
    let left: Vec<(String, i64)> = Collection::query()
        .left_joins(Collection::reviews)
        .group(Collection::name)
        .order(Collection::name)
        .select((Collection::name, count_of(Review::id)))
        .all(db)
        .await
        .unwrap();
    let _ = count();
    json!({
        "count": c.related(Collection::reviews).count(db).await.unwrap(),
        "scores": c.related(Collection::reviews).order(Review::id).select(Review::score).all(db).await.unwrap(),
        "preload": pre.iter().map(|x| json!([x.name, x.reviews().len()])).collect::<Vec<_>>(),
        "joined": Collection::query().joins(Collection::reviews).distinct().order(Collection::name).select(Collection::name).all(db).await.unwrap(),
        "left": pairs(left),
    })
}
