//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Base, ConnectOptions, Registry, Role, Scope, ShardKey};
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = fn() -> Pin<Box<dyn Future<Output = Value>>>;

pub const ALL: &[(&str, Step)] = &[
    ("H01", || Box::pin(h01())),
    ("H02", || Box::pin(h02())),
    ("H03", || Box::pin(h03())),
    ("H04", || Box::pin(h04())),
    ("H05", || Box::pin(h05())),
    ("H06", || Box::pin(h06())),
    ("H07", || Box::pin(h07())),
    ("H08", || Box::pin(h08())),
    ("H09", || Box::pin(h09())),
    ("H10", || Box::pin(h10())),
];

// Rails names a connection `ActiveRecord::Base` unless the class is a connection class.
const APP: Base = Base("ActiveRecord::Base");
const TWO: ShardKey = ShardKey("two");
const THREE: ShardKey = ShardKey("three");

static REGISTRY: OnceLock<Registry> = OnceLock::new();

fn reg() -> &'static Registry {
    REGISTRY.get().expect("prepare ran")
}

/// Create the two extra shards fresh and register all three (Rails `connects_to shards:`).
pub async fn prepare(path: &str) {
    let mut registry = Registry::new();
    if path.starts_with("postgres") {
        let admin = Db::connect(path).await.expect("connect");
        let join = if path.contains('?') { '&' } else { '?' };
        let url_of = |schema: Option<&str>| match schema {
            None => path.to_owned(),
            Some(s) => format!("{path}{join}options=-c%20search_path%3Dshard_{s}"),
        };
        for name in ["two", "three"] {
            raw::execute(&format!("DROP SCHEMA IF EXISTS shard_{name} CASCADE"))
                .run()
                .on(&admin)
                .await
                .expect("drop");
            raw::execute(&format!("CREATE SCHEMA shard_{name}"))
                .run()
                .on(&admin)
                .await
                .expect("create");
            let db = Db::connect(&url_of(Some(name))).await.expect("connect");
            migrate(&db).await;
            db.close().await;
        }
        admin.close().await;
        for (shard, schema) in [
            (ShardKey::DEFAULT, None),
            (TWO, Some("two")),
            (THREE, Some("three")),
        ] {
            let url = url_of(schema);
            let db = Db::connect_with(ConnectOptions::new(url.clone()).replica_url(url))
                .await
                .expect("connect");
            registry = registry.connect(APP, shard, db);
        }
    } else {
        for name in ["two", "three"] {
            let file = format!("{path}.{name}");
            let _ = std::fs::remove_file(&file);
            let db = Db::connect(&format!("sqlite:{file}?mode=rwc"))
                .await
                .expect("connect");
            migrate(&db).await;
            db.close().await;
        }
        for (shard, file) in [
            (ShardKey::DEFAULT, path.to_owned()),
            (TWO, format!("{path}.two")),
            (THREE, format!("{path}.three")),
        ] {
            let url = format!("sqlite:{file}");
            let db = Db::connect_with(ConnectOptions::new(url.clone()).replica_url(url))
                .await
                .expect("connect");
            registry = registry.connect(APP, shard, db);
        }
    }
    let _ = REGISTRY.set(registry);
}

fn msg(e: Error) -> String {
    match e {
        Error::Configuration(m) => m,
        other => other.to_string(),
    }
}

fn shard_name(scope: &Scope) -> String {
    reg().route(APP, scope).expect("route").shard().0.to_owned()
}

fn role_name(scope: &Scope) -> &'static str {
    match reg().route(APP, scope).expect("route").role() {
        Role::Writing => "writing",
        Role::Reading => "reading",
        Role::Named(name) => name,
    }
}

async fn names(scope: &Scope) -> Vec<String> {
    let r = reg().route(APP, scope).expect("route");
    Item::query()
        .order(Item::name)
        .select(Item::name)
        .all()
        .on(&r)
        .await
        .unwrap()
}

async fn add(scope: &Scope, name: &str) -> i64 {
    let r = reg().route(APP, scope).expect("route");
    *Item::new()
        .set(Item::name, name)
        .create()
        .on(&r)
        .await
        .unwrap()
        .id
        .get() as i64
}

/// H01 `current_shard` outside, inside `connected_to(shard:)` and after.
async fn h01() -> Value {
    let base = Scope::new();
    json!({"outside": shard_name(&base), "inside": shard_name(&base.shard(TWO)),
           "after": shard_name(&base)})
}

/// H02 writes land on the shard named.
async fn h02() -> Value {
    let base = Scope::new();
    add(&base, "default-1").await;
    add(&base.shard(TWO), "two-1").await;
    add(&base.shard(THREE), "three-1").await;
    add(&base.shard(THREE), "three-2").await;
    json!({"default": names(&base).await, "two": names(&base.shard(TWO)).await,
           "three": names(&base.shard(THREE)).await})
}

/// H03 ids are per shard.
async fn h03() -> Value {
    let base = Scope::new();
    json!({"default": add(&base, "id-d").await, "two": add(&base.shard(TWO), "id-t").await,
           "three": add(&base.shard(THREE), "id-h").await})
}

/// H04 nested shard swaps restore on the way out.
async fn h04() -> Value {
    let outer = Scope::new().shard(TWO);
    let inner = outer.shard(THREE);
    json!({"outer": shard_name(&outer), "inner": shard_name(&inner), "after_inner": shard_name(&outer),
           "default_inside": shard_name(&inner.shard(ShardKey::DEFAULT))})
}

/// H05 `connected_to(role: :reading, shard:)` reads; a write is refused.
async fn h05() -> Value {
    let scope = Scope::new().role(Role::Reading).shard(TWO);
    let r = reg().route(APP, &scope).expect("route");
    let count = Item::query().count().on(&r).await.unwrap();
    let write = Item::new().set(Item::name, "nope").create().on(&r).await;
    json!({"count": count, "write": write.map(|_| "ok".to_owned()).unwrap_or_else(|e| e.label().to_owned()),
           "shard": shard_name(&scope), "role": role_name(&scope)})
}

/// H06 a role swap inside a shard swap keeps the shard.
async fn h06() -> Value {
    let scope = Scope::new().shard(TWO).role(Role::Reading);
    json!({"shard": shard_name(&scope), "role": role_name(&scope),
           "back": role_name(&Scope::new().shard(TWO))})
}

/// H07 `prohibit_shard_swapping` refuses a shard swap and allows a role swap.
async fn h07() -> Value {
    let prohibited = Scope::new().on(&[APP]).prohibit_shard_swapping();
    let swap = reg().route(APP, &prohibited.shard(TWO));
    let role = prohibited.role(Role::Reading);
    json!({"swap": swap.err().map(msg), "role_ok": role_name(&role),
           "shard": shard_name(&role)})
}

/// H08 an unknown shard.
async fn h08() -> Value {
    let out = reg().route(APP, &Scope::new().shard(ShardKey("nope")));
    json!({"error": out.err().map(msg)})
}

/// H09 a rolled-back transaction on one shard leaves the others alone.
async fn h09() -> Value {
    let two = reg().route(APP, &Scope::new().shard(TWO)).expect("route");
    two.db()
        .transaction::<_, _, Error>(async |tx| {
            Item::new()
                .set(Item::name, "tx-two")
                .create()
                .on(tx)
                .await?;
            tx.set_rollback_only();
            Ok(())
        })
        .await
        .unwrap();
    let base = Scope::new();
    add(&base, "tx-default").await;
    json!({"two_has_tx": names(&base.shard(TWO)).await.contains(&"tx-two".to_owned()),
           "default_has": names(&base).await.contains(&"tx-default".to_owned())})
}

/// H10 per-shard totals.
async fn h10() -> Value {
    let mut out = serde_json::Map::new();
    for (label, shard) in [
        ("default", ShardKey::DEFAULT),
        ("two", TWO),
        ("three", THREE),
    ] {
        let r = reg().route(APP, &Scope::new().shard(shard)).expect("route");
        out.insert(
            label.to_owned(),
            json!(Item::query().count().on(&r).await.unwrap()),
        );
    }
    Value::Object(out)
}
