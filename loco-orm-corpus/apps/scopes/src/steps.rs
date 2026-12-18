//! Scopes steps S01..S18 (D1855): default scope, unscoped / unscope, named scopes with arguments,
//! merge (also of a joined model), rewhere / reorder / reselect, none, extending, scoping,
//! `create_with`, and the default scope in associations, aggregates and bulk writes.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::Clause;
use serde_json::{json, Value};

use crate::schema::{Article, ArticleScopes, Author};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "S01" => s01, "S02" => s02, "S03" => s03, "S04" => s04, "S05" => s05, "S06" => s06,
    "S07" => s07, "S08" => s08, "S09" => s09, "S10" => s10, "S11" => s11, "S12" => s12,
    "S13" => s13, "S14" => s14, "S15" => s15, "S16" => s16, "S17" => s17, "S18" => s18,
}

fn now() -> Timestamp {
    chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2025, 1, 1, 0, 30, 0).unwrap()
}

fn aid(n: i64) -> Id<Author> {
    Id::from(n)
}

fn nums(ids: Vec<Id<Article>>) -> Vec<i64> {
    ids.into_iter().map(Id::into_inner).collect()
}

async fn ids(q: Query<Article>, db: &Db) -> Vec<i64> {
    nums(
        q.order(Article::id)
            .select(Article::id)
            .all(db)
            .await
            .unwrap(),
    )
}

/// S01 default_scope on count; unscoped.
async fn s01(db: &Db) -> Value {
    json!({
        "scoped": Article::query().count(db).await.unwrap(),
        "unscoped": Article::unscoped().count(db).await.unwrap(),
        "deleted": Article::unscoped().filter(Article::deleted.eq(true)).count(db).await.unwrap(),
    })
}

/// S02 unscope of a column, of where, of order.
async fn s02(db: &Db) -> Value {
    let d = db.dialect();
    let ordered = Article::query().order(Article::title);
    json!({
        "where_deleted": Article::query().unscope(Article::deleted).count(db).await.unwrap(),
        "all_where": Article::query().published().unscope(Clause::Where).count(db).await.unwrap(),
        "order_kept": ordered.to_sql(d).unwrap().contains("ORDER BY"),
        "order_dropped": !ordered.unscope(Clause::Order).to_sql(d).unwrap().contains("ORDER BY"),
    })
}

/// S03 default_scope values of a new row.
async fn s03(_db: &Db) -> Value {
    json!({
        "new": Article::query().scope_for_create().get(Article::deleted),
        "unscoped_new": Article::unscoped().scope_for_create().get(Article::deleted),
        "published_new": Article::query().published().scope_for_create().get(Article::status),
        "through_where": Article::query().filter(Article::status.eq("draft")).scope_for_create().get(Article::status),
    })
}

/// S04 named scopes, with arguments, chained.
async fn s04(db: &Db) -> Value {
    json!({
        "published": ids(Article::query().published(), db).await,
        "popular": ids(Article::query().popular(100), db).await,
        "chained": ids(Article::query().published().popular(100), db).await,
        "titled": ids(Article::query().titled("A"), db).await,
    })
}

/// S05 merge.
async fn s05(db: &Db) -> Value {
    json!({
        "merged": ids(Article::query().published().merge(Article::query().popular(200)), db).await,
        "other": ids(Article::query().popular(100).merge(Article::query().titled("I")), db).await,
        "same_column": ids(
            Article::query().filter(Article::status.eq("draft")).merge(Article::query().filter(Article::status.eq("published"))),
            db,
        ).await,
    })
}

/// S06 merge of a joined model's scope.
async fn s06(db: &Db) -> Value {
    let authors = |q: Query<Article>| async move {
        let rows: Vec<Id<Author>> = Author::query()
            .joins(Author::articles)
            .merge_joined(q)
            .order(Author::id)
            .select(Author::id)
            .distinct()
            .all(db)
            .await
            .unwrap();
        rows.into_iter().map(Id::into_inner).collect::<Vec<_>>()
    };
    json!({
        "authors": authors(Article::query().published()).await,
        "popular": authors(Article::query().popular(300)).await,
    })
}

/// S07 rewhere.
async fn s07(db: &Db) -> Value {
    json!({
        "replaced": ids(Article::query().published().rewhere(Article::status.eq("draft")), db).await,
        "views": ids(Article::query().filter(Article::views.eq(20)).rewhere(Article::views.eq(70)), db).await,
        "kept_other": ids(Article::query().published().rewhere(Article::views.eq(150)), db).await,
    })
}

/// S08 reorder and reverse_order.
async fn s08(db: &Db) -> Value {
    let first = Article::query()
        .order(Article::title)
        .reorder(Article::views.desc())
        .first(db)
        .await
        .unwrap();
    json!({
        "first_by_views": first.map(|a| a.id.into_inner()),
        "reversed": nums(Article::query().order(Article::id).reverse_order().select(Article::id).all(db).await.unwrap()),
        "reordered": nums(Article::query().order(Article::title).reorder(Article::views).select(Article::id).all(db).await.unwrap()),
    })
}

/// S09 reselect.
async fn s09(db: &Db) -> Value {
    let views: Vec<i32> = Article::query()
        .order(Article::id)
        .select(Article::title)
        .reselect(Article::views)
        .all(db)
        .await
        .unwrap();
    json!({"views": views})
}

/// S10 none.
async fn s10(db: &Db) -> Value {
    json!({
        "count": Article::query().none().count(db).await.unwrap(),
        "all": Article::query().none().all(db).await.unwrap().len(),
        "chained": Article::query().published().none().exists(db).await.unwrap(),
        "merged": Article::query().published().merge(Article::query().none()).count(db).await.unwrap(),
        "still": Article::query().published().count(db).await.unwrap(),
    })
}

/// S11 extending.
async fn s11(db: &Db) -> Value {
    let rel = || Article::query().published().order(Article::id);
    json!({
        "page1": ids(rel().page(1, 2), db).await,
        "page2": ids(rel().page(2, 2), db).await,
        "page3": ids(rel().page(3, 2), db).await,
    })
}

/// S12 default_scope in associations.
async fn s12(db: &Db) -> Value {
    let a = Author::find(aid(1), db).await.unwrap();
    let scoped = || a.related(Author::articles);
    let all = || a.related(Author::articles).unscope(Article::deleted);
    json!({
        "articles": scoped().count(db).await.unwrap(),
        "all": all().count(db).await.unwrap(),
        "ids": nums(scoped().order(Article::id).select(Article::id).all(db).await.unwrap()),
        "all_ids": nums(all().order(Article::id).select(Article::id).all(db).await.unwrap()),
    })
}

/// S13 aggregates under the default scope.
async fn s13(db: &Db) -> Value {
    let by_status: Vec<(String, i64)> = Article::query()
        .group(Article::status)
        .order(Article::status)
        .select((Article::status, count()))
        .all(db)
        .await
        .unwrap();
    let by_status: serde_json::Map<String, Value> =
        by_status.into_iter().map(|(k, v)| (k, json!(v))).collect();
    json!({
        "sum": Article::query().sum(Article::views, db).await.unwrap(),
        "unscoped_sum": Article::unscoped().sum(Article::views, db).await.unwrap(),
        "max": Article::query().maximum(Article::views, db).await.unwrap(),
        "by_status": by_status,
        "exists_deleted": Article::query().filter(Article::id.eq(Id::from(3))).exists(db).await.unwrap(),
    })
}

/// S14 joins and the default scope.
async fn s14(db: &Db) -> Value {
    let per_author: Vec<(Id<Author>, i64)> = Author::query()
        .joins(Author::articles)
        .group(Author::id)
        .order(Author::id)
        .select((Author::id, count()))
        .all(db)
        .await
        .unwrap();
    let per_author: serde_json::Map<String, Value> = per_author
        .into_iter()
        .map(|(k, v)| (k.into_inner().to_string(), json!(v)))
        .collect();
    json!({
        "joined": Author::query().joins(Author::articles).count(db).await.unwrap(),
        "per_author": per_author,
    })
}

/// S15 scoping blocks.
async fn s15(db: &Db) -> Value {
    let scope = Article::query().published().scoping();
    json!({
        "count": scope.all().count(db).await.unwrap(),
        "ids": nums(scope.all().order(Article::id).select(Article::id).all(db).await.unwrap()),
        "unscoped": scope.unscoped().count(db).await.unwrap(),
    })
}

/// S16 unscoped blocks.
async fn s16(db: &Db) -> Value {
    json!({
        "count": Article::unscoped().count(db).await.unwrap(),
        "ids": nums(Article::unscoped().order(Article::id).select(Article::id).all(db).await.unwrap()),
    })
}

/// S17 create applies the default scope, create_with wins over where.
async fn s17(db: &Db) -> Value {
    // `Article.create!(..)`: a create through the model's relation, which holds the default scope.
    let a = Article::query()
        .create(
            Article::new()
                .set(Article::author_id, aid(1))
                .set(Article::title, "Kilo")
                .set(Article::status, "draft")
                .set(Article::views, 0)
                .set(Article::created_at, now()),
            db,
        )
        .await
        .unwrap();
    let b = Article::query()
        .filter(Article::status.eq("draft"))
        .create_with(Article::new().set(Article::views, 7))
        .create(
            Article::new()
                .set(Article::author_id, aid(2))
                .set(Article::title, "Lima")
                .set(Article::created_at, now()),
            db,
        )
        .await
        .unwrap();
    json!({
        "plain": [a.deleted, a.status],
        "with": [b.status, b.views, b.deleted],
        "count": Article::query().count(db).await.unwrap(),
    })
}

/// S18 update_all and delete_all go through the default scope.
async fn s18(db: &Db) -> Value {
    Article::filter(Article::status.eq("archived"))
        .change()
        .set(Article::views, 1)
        .update_all(db)
        .await
        .unwrap();
    let deleted_draft_views = Article::unscoped()
        .filter(Article::deleted.eq(true))
        .filter(Article::status.eq("draft"))
        .sum(Article::views, db)
        .await
        .unwrap();
    let removed = Article::filter(Article::status.eq("draft"))
        .delete_all(db)
        .await
        .unwrap();
    json!({
        "archived": ids(Article::query().filter(Article::views.eq(1)), db).await,
        "deleted_draft_views": deleted_draft_views,
        "removed": removed,
        "drafts_left": ids(Article::unscoped().filter(Article::status.eq("draft")), db).await,
    })
}
