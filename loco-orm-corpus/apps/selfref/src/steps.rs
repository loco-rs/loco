//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("Z01", |db| Box::pin(z01(db))),
    ("Z02", |db| Box::pin(z02(db))),
    ("Z03", |db| Box::pin(z03(db))),
    ("Z04", |db| Box::pin(z04(db))),
    ("Z05", |db| Box::pin(z05(db))),
    ("Z06", |db| Box::pin(z06(db))),
];

async fn names(q: Query<Category>, db: &Db) -> Vec<String> {
    q.order(Category::id)
        .select(Category::name)
        .all(db)
        .await
        .unwrap()
}

async fn counts(db: &Db) -> Vec<Value> {
    let rows: Vec<(Id<Category>, i32)> = Category::query()
        .order(Category::id)
        .select((Category::id, Category::children_count))
        .all(db)
        .await
        .unwrap();
    rows.into_iter()
        .map(|(id, n)| json!([i64::from(*id.get()), n]))
        .collect()
}

/// Z01 roots, children, parent, siblings.
async fn z01(db: &Db) -> Value {
    let a1 = Category::find(2, db).await.unwrap();
    let a1a = Category::find(4, db).await.unwrap();
    let parent: Vec<String> = a1a
        .related(Category::parent)
        .select(Category::name)
        .all(db)
        .await
        .unwrap();
    let siblings = names(
        Category::filter(Category::parent_id.eq(a1.parent_id.unwrap()) & Category::id.ne(a1.id)),
        db,
    )
    .await;
    json!({
        "roots": names(Category::filter(Category::parent_id.is_null()), db).await,
        "children_of_a1": names(Category::filter(Category::parent_id.eq(a1.id)), db).await,
        "parent_of_a1a": parent,
        "siblings_of_a1": siblings,
    })
}

/// Z02 counter cache on self: create, reparent, delete.
async fn z02(db: &Db) -> Value {
    let mut out = serde_json::Map::new();
    let kid = Category::new()
        .set(Category::name, "Bx")
        .set(Category::parent_id, Some(Id::new(8)))
        .create(db)
        .await
        .unwrap();
    out.insert("after_create".into(), json!(counts(db).await));
    let a1a1 = Category::find(7, db).await.unwrap();
    a1a1.change()
        .set(Category::parent_id, Some(Id::new(5)))
        .update(db)
        .await
        .unwrap();
    out.insert("after_reparent".into(), json!(counts(db).await));
    kid.destroy(db).await.unwrap();
    out.insert("after_delete".into(), json!(counts(db).await));
    Value::Object(out)
}

/// Z03 recursive traversal.
async fn z03(db: &Db) -> Value {
    let below = names(
        Query::<Category>::descendants_of(Category::id, Category::parent_id, Id::new(2)),
        db,
    )
    .await;
    let chain = names(
        Query::<Category>::ancestors_of(Category::id, Category::parent_id, Id::new(7)),
        db,
    )
    .await;
    json!({"below_a1": below, "chain_of_a1a1": chain})
}

async fn user_names(q: Query<User>, db: &Db) -> Vec<String> {
    q.order(User::id).select(User::name).all(db).await.unwrap()
}

/// Z04 followers and following through the join table.
async fn z04(db: &Db) -> Value {
    let u1 = User::find(1, db).await.unwrap();
    let following = user_names(u1.related(User::following), db).await;
    let followers = user_names(u1.related(User::followers), db).await;
    let loaded = User::query()
        .includes(User::following)
        .order(User::id)
        .all(db)
        .await
        .unwrap();
    let per_user: Vec<Value> = loaded
        .iter()
        .map(|u| {
            json!([
                u.name,
                u.following()
                    .iter()
                    .map(|f| f.name.clone())
                    .collect::<Vec<_>>()
            ])
        })
        .collect();
    json!({"following": following, "followers": followers, "per_user": per_user})
}

/// Z05 `dependent` down a tree.
async fn z05(db: &Db) -> Value {
    let before = counts(db).await;
    Category::find(2, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let left = names(Category::query(), db).await;
    json!({"before": before, "left": left, "counts": counts(db).await})
}

/// Z06 the join SQL of the self tables, alias names.
async fn z06(db: &Db) -> Value {
    let d = db.dialect();
    json!({
        "children": Category::query().joins(Category::children).to_sql_inline(d).unwrap(),
        "parent": Category::query().left_joins(Category::parent).to_sql_inline(d).unwrap(),
        "following": User::query().joins(User::following).to_sql_inline(d).unwrap(),
    })
}
