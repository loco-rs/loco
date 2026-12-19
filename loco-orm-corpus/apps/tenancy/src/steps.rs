//! Workload steps T01..T09.

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::{ConnectOptions, Dialect};
use serde_json::{json, Value};

use crate::schema::{acme, beta, set_tenant, tenant, with_tenant, Doc, Member, CURRENT};

pub type Step = for<'a> fn(&'a Db, &'a str) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db, url| Box::pin(
            CURRENT.scope(Cell::new(None), $f(db, url))
        ))),+];
    };
}

steps! {
    "T01" => t01, "T02" => t02, "T03" => t03, "T04" => t04, "T05" => t05,
    "T06" => t06, "T07" => t07, "T08" => t08, "T09" => t09,
}

fn na(why: &str) -> Value {
    json!({"n_a": why})
}

async fn emails(_db: &Db) -> Vec<String> {
    Member::query()
        .order(Member::id)
        .select(Member::email)
        .all()
        .await
        .unwrap()
}

/// T01 the default scope follows the current tenant.
async fn t01(db: &Db, _: &str) -> Value {
    set_tenant(Some(1));
    let acme = emails(db).await;
    let acme_count = Member::query().count().await.unwrap();
    set_tenant(Some(2));
    let beta = emails(db).await;
    let unscoped = Member::unscoped()
        .order(Member::id)
        .select((Member::tenant_id, Member::email))
        .all()
        .await
        .unwrap();
    set_tenant(None);
    let none = emails(db).await;
    json!({"acme": acme, "acme_count": acme_count, "beta": beta,
           "unscoped": unscoped.iter().map(|(t, e)| json!([t, e])).collect::<Vec<_>>(), "none": none})
}

/// T02 writes are stamped with the tenant.
async fn t02(_db: &Db, _: &str) -> Value {
    set_tenant(Some(1));
    let fresh = Member::query().build(
        Member::new()
            .set(Member::email, "fresh")
            .set(Member::name, "f"),
    );
    let m = Member::new()
        .set(Member::email, "cat@x.io")
        .set(Member::name, "Cat")
        .create()
        .await
        .unwrap();
    set_tenant(Some(2));
    Member::new()
        .set(Member::email, "dee@x.io")
        .set(Member::name, "Dee")
        .create()
        .await
        .unwrap();
    let moved = Member::query()
        .change()
        .set(Member::name, "renamed")
        .update_all()
        .await
        .unwrap();
    set_tenant(Some(1));
    let again = Member::find(m.id).await.unwrap();
    let acme_names = Member::query()
        .order(Member::id)
        .select(Member::name)
        .all()
        .await
        .unwrap();
    set_tenant(Some(2));
    let beta_names = Member::query()
        .order(Member::id)
        .select(Member::name)
        .all()
        .await
        .unwrap();
    let deleted = Member::filter(Member::email.eq("dee@x.io"))
        .delete_all()
        .await
        .unwrap();
    let raw = Member::unscoped()
        .order(Member::id)
        .select((Member::tenant_id, Member::email, Member::name))
        .all()
        .await
        .unwrap();
    json!({"new_tenant": fresh.get(Member::tenant_id), "created": [m.tenant_id, again.tenant_id],
           "acme_names": acme_names, "renamed": moved, "beta_names": beta_names, "deleted": deleted,
           "raw": raw.iter().map(|(t, e, n)| json!([t, e, n])).collect::<Vec<_>>()})
}

fn errors(e: &loco_orm::Error) -> Value {
    match e {
        loco_orm::Error::Validation(v) => json!(v
            .details()
            .map(|(c, k, _)| json!([c, k.code()]))
            .collect::<Vec<_>>()),
        other => json!(format!("{other}")),
    }
}

/// T03 uniqueness is scoped to the tenant.
async fn t03(_db: &Db, _: &str) -> Value {
    set_tenant(Some(1));
    let dup = Member::new()
        .set(Member::email, "cat@x.io")
        .set(Member::name, "Dup")
        .create()
        .await;
    let same_tenant = json!([dup.is_ok(), dup.as_ref().err().map_or(json!([]), errors)]);
    set_tenant(Some(2));
    let other = Member::new()
        .set(Member::email, "cat@x.io")
        .set(Member::name, "Other")
        .create()
        .await;
    let other_tenant = json!([true, other.is_ok()]);
    set_tenant(Some(1));
    let bob = Member::filter(Member::email.eq("bob@x.io"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let taken = bob.change().set(Member::email, "ann@x.io").update().await;
    let update_to_taken = json!([
        taken.is_ok(),
        taken.as_ref().err().map_or(json!([]), errors)
    ]);
    let counts = Member::unscoped()
        .group(Member::tenant_id)
        .order(Member::tenant_id)
        .select((Member::tenant_id, loco_orm::expr::count()))
        .all()
        .await
        .unwrap();
    json!({"same_tenant": same_tenant, "other_tenant": other_tenant, "update_to_taken": update_to_taken,
           "counts": counts.iter().map(|(t, n)| json!([t, n])).collect::<Vec<_>>()})
}

/// T04 a block sets the tenant and puts it back, also when it fails.
async fn t04(db: &Db, _: &str) -> Value {
    set_tenant(Some(1));
    let inner = with_tenant(2, async { json!([tenant(), emails(db).await]) }).await;
    let after = json!([tenant(), emails(db).await.len()]);
    let _ = std::panic::AssertUnwindSafe(with_tenant(2, async { panic!("boom") }));
    let raised =
        futures::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(with_tenant(2, async {
            panic!("boom")
        })))
        .await;
    let after_raise = if raised.is_err() {
        json!(tenant())
    } else {
        Value::Null
    };
    let nested = with_tenant(2, with_tenant(1, async { tenant() })).await;
    json!({"inner": inner, "after": after, "after_raise": after_raise, "nested": nested})
}

/// T05 other tenants' rows are not found; unscoped finds them.
async fn t05(_db: &Db, _: &str) -> Value {
    set_tenant(Some(1));
    let other = Member::unscoped()
        .filter(Member::tenant_id.eq(2))
        .first()
        .await
        .unwrap()
        .unwrap();
    let found = match Member::find(other.id).await {
        Ok(m) => json!(m.email),
        Err(loco_orm::Error::NotFound { .. }) => json!("not_found"),
        Err(e) => json!(format!("{e}")),
    };
    json!({"find_other": found,
           "unscoped_find": Member::unscoped().filter(Member::id.eq(other.id)).first().await.unwrap().map(|m| m.email),
           "exists": Member::filter(Member::id.eq(other.id)).exists().await.unwrap(),
           "where": Member::filter(Member::id.eq(other.id)).count().await.unwrap(),
           "find_by": Member::filter(Member::id.eq(other.id)).first().await.unwrap().map(|m| m.email)})
}

/// T06 a table name prefix per tenant: one model per prefix.
async fn t06(_db: &Db, _: &str) -> Value {
    let a_before = acme::Widget::query()
        .order(acme::Widget::id)
        .select(acme::Widget::name)
        .all()
        .await
        .unwrap();
    acme::Widget::new()
        .set(acme::Widget::name, "new-acme_")
        .create()
        .await
        .unwrap();
    let a_after = acme::Widget::query()
        .order(acme::Widget::id)
        .select(acme::Widget::name)
        .all()
        .await
        .unwrap();
    let b_before = beta::Widget::query()
        .order(beta::Widget::id)
        .select(beta::Widget::name)
        .all()
        .await
        .unwrap();
    beta::Widget::new()
        .set(beta::Widget::name, "new-beta_")
        .create()
        .await
        .unwrap();
    let b_after = beta::Widget::query()
        .order(beta::Widget::id)
        .select(beta::Widget::name)
        .all()
        .await
        .unwrap();
    json!({"acme_": {"table": "acme_widgets", "before": a_before, "after": a_after.clone(), "count": a_after.len()},
           "beta_": {"table": "beta_widgets", "before": b_before, "after": b_after.clone(), "count": b_after.len()}})
}

async fn tenant_db(url: &str, schema: &str) -> Db {
    Db::connect_with(
        ConnectOptions::new(url)
            .schema_search_path(&[schema])
            .max_connections(2),
    )
    .await
    .unwrap()
}

async fn show_path(db: &impl Executor) -> String {
    raw::query::<(String,)>("show search_path")
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

/// T07 PostgreSQL: one table name in two schemas, a pool per tenant.
async fn t07(db: &Db, url: &str) -> Value {
    if db.dialect() != Dialect::Postgres {
        return na("sqlite has no schemas");
    }
    let mut out = serde_json::Map::new();
    for schema in ["t_acme", "t_beta"] {
        let tdb = tenant_db(url, schema).await;
        let before = Doc::query()
            .order(Doc::id)
            .select(Doc::title)
            .all()
            .on(&tdb)
            .await
            .unwrap();
        let current = raw::query::<(String,)>("select current_schema()")
            .one()
            .on(&tdb)
            .await
            .unwrap()
            .0;
        Doc::new()
            .set(Doc::title, format!("doc-{schema}"))
            .create()
            .on(&tdb)
            .await
            .unwrap();
        let after = Doc::query()
            .order(Doc::id)
            .select(Doc::title)
            .all()
            .on(&tdb)
            .await
            .unwrap();
        out.insert(schema.to_owned(), json!({"path": show_path(&tdb).await, "schema": current, "before": before, "after": after}));
    }
    let acme = tenant_db(url, "t_acme").await;
    out.insert(
        "back".into(),
        json!(Doc::query()
            .order(Doc::id)
            .select(Doc::title)
            .all()
            .on(&acme)
            .await
            .unwrap()),
    );
    let mut schemas: Vec<String> = db
        .schema()
        .schema_names()
        .await
        .unwrap()
        .into_iter()
        .filter(|s| s.starts_with("t_"))
        .collect();
    schemas.sort();
    out.insert("schemas".into(), json!(schemas));
    out.insert(
        "qualified".into(),
        json!(
            raw::query::<(i64,)>("select count(*) from t_beta.docs")
                .one()
                .await
                .unwrap()
                .0
        ),
    );
    Value::Object(out)
}

/// `SET LOCAL search_path` inside a transaction block: the path is back when the block ends.
async fn count_in(db: &Db, schema: &str) -> i64 {
    db.transaction(async |_tx| -> Result<i64> {
        raw::execute(&format!("SET LOCAL search_path TO {schema}"))
            .run()
            .await?;
        Doc::query().count().await
    })
    .await
    .unwrap()
}

/// T08 PostgreSQL: a block restores the previous path, also on error and when nested.
async fn t08(db: &Db, _: &str) -> Value {
    if db.dialect() != Dialect::Postgres {
        return na("sqlite has no schemas");
    }
    let a = count_in(db, "t_acme").await;
    let b = count_in(db, "t_beta").await;
    let nested = db
        .transaction(async |tx| -> Result<Value> {
            raw::execute("SET LOCAL search_path TO t_acme")
                .run()
                .await?;
            let outer = Doc::query().count().await?;
            let inner = tx
                .transaction(async |_sp| -> Result<i64> {
                    raw::execute("SET LOCAL search_path TO t_beta")
                        .run()
                        .await?;
                    Doc::query().count().await
                })
                .await?;
            // The savepoint's SET LOCAL outlives its release: put the outer path back.
            raw::execute("SET LOCAL search_path TO t_acme")
                .run()
                .await?;
            Ok(json!([outer, inner, Doc::query().count().await?]))
        })
        .await
        .unwrap();
    let path_before = show_path(db).await;
    let raised: Result<()> = db
        .transaction(async |_tx| -> Result<()> {
            raw::execute("SET LOCAL search_path TO t_beta")
                .run()
                .await?;
            Err(loco_orm::Error::Configuration("boom".into()))
        })
        .await;
    let after_raise = if raised.is_err() {
        json!(show_path(db).await == path_before)
    } else {
        Value::Null
    };
    let exists = raw::query::<(Option<String>,)>("select to_regclass('docs')::text")
        .one()
        .await
        .unwrap()
        .0
        .is_some();
    json!({"a": a, "b": b, "nested": nested, "raised": after_raise, "table_missing_in_public": exists})
}

/// T09 each task keeps its own tenant.
async fn t09(db: &Db, _: &str) -> Value {
    set_tenant(None);
    let mut handles = Vec::new();
    for t in [1_i64, 2] {
        let db = db.clone();
        handles.push(tokio::spawn(async move {
            db.scope_with(move || {
                CURRENT.scope(Cell::new(Some(t)), async move {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    (t, tenant(), Member::query().count().await.unwrap())
                })
            })
            .await
        }));
    }
    let mut results = Vec::new();
    for h in handles {
        let (t, cur, n) = h.await.unwrap();
        results.push(json!([t, cur, n]));
    }
    results.sort_by_key(|v| v.to_string());
    json!({"threads": results, "main": tenant()})
}
