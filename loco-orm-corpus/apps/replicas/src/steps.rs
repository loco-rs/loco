//! Workload steps. A reading role is a second connection to the same database that refuses writes.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;
use std::sync::OnceLock;

use loco_orm::prelude::*;
use loco_orm::{raw, Base, ConnectOptions, Registry, Role, Scope, ShardKey};
use serde_json::{json, Value};

use crate::schema::Item;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);
/// The database URL: a reading role is a second pool on the same one.
pub static URL: OnceLock<String> = OnceLock::new();

const APP: Base = Base("primary");

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "R01" => r01, "R02" => r02, "R03" => r03, "R04" => r04, "R05" => r05, "R06" => r06,
    "R07" => r07, "R08" => r08, "R09" => r09, "R10" => r10, "R11" => r11, "R12" => r12,
    "R13" => r13, "R14" => r14, "R15" => r15, "R16" => r16, "R17" => r17, "R18" => r18,
}

/// `connects_to database: { writing: db, reading: db (replica) }`.
async fn registry() -> Registry {
    let url = URL.get().unwrap().clone();
    let db = Db::connect_with(
        ConnectOptions::new(url.clone())
            .replica_url(url)
            .max_connections(8),
    )
    .await
    .unwrap();
    Registry::new().connect(APP, ShardKey::DEFAULT, db)
}

fn reading() -> Scope {
    Scope::new().role(Role::Reading)
}

fn writing() -> Scope {
    Scope::new().role(Role::Writing)
}

fn failed<T>(r: &Result<T>) -> Value {
    json!(r.as_ref().err().map(|e| e.label().to_string()))
}

async fn names(e: &impl Executor) -> Vec<String> {
    Item::query()
        .order(Item::id)
        .all()
        .on(e)
        .await
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect()
}

async fn qty(e: &impl Executor, name: &str) -> Option<i32> {
    Item::filter(Item::name.eq(name))
        .first()
        .on(e)
        .await
        .unwrap()
        .map(|i| i.qty)
}

/// R01 a write through the writing role is seen at once through the reading role.
async fn r01(_db: &Db) -> Value {
    let r = registry().await;
    let w = r.route(APP, &writing()).unwrap();
    let rd = r.route(APP, &reading()).unwrap();
    Item::new()
        .set(Item::name, "fig")
        .set(Item::qty, 1)
        .create()
        .on(&w)
        .await
        .unwrap();
    json!({"reading_sees": qty(&rd, "fig").await, "names": names(&rd).await})
}

/// R02 reads through the reading role: filter, order, first, count.
async fn r02(_db: &Db) -> Value {
    let r = registry().await;
    let rd = r.route(APP, &reading()).unwrap();
    let big = Item::filter(Item::qty.ge(5))
        .order(Item::name)
        .select(Item::name)
        .all()
        .on(&rd)
        .await
        .unwrap();
    json!({"big": big, "count": Item::query().count().on(&rd).await.unwrap(),
           "first": Item::query().order(Item::id).first().on(&rd).await.unwrap().map(|i| i.name)})
}

/// R03 `create` through the reading role raises `ReadOnlyError` and stores nothing.
async fn r03(_db: &Db) -> Value {
    let r = registry().await;
    let rd = r.route(APP, &reading()).unwrap();
    let made = Item::new()
        .set(Item::name, "kiwi")
        .set(Item::qty, 1)
        .create()
        .on(&rd)
        .await;
    json!({"error": failed(&made), "stored": qty(&r.route(APP, &writing()).unwrap(), "kiwi").await})
}

/// R04 `update` through the reading role.
async fn r04(_db: &Db) -> Value {
    let r = registry().await;
    let w = r.route(APP, &writing()).unwrap();
    let rd = r.route(APP, &reading()).unwrap();
    let apple = Item::filter(Item::name.eq("apple"))
        .first()
        .on(&w)
        .await
        .unwrap()
        .unwrap();
    let done = apple.change().set(Item::qty, 99).update().on(&rd).await;
    json!({"error": failed(&done), "qty": qty(&w, "apple").await})
}

/// R05 `delete` through the reading role.
async fn r05(_db: &Db) -> Value {
    let r = registry().await;
    let w = r.route(APP, &writing()).unwrap();
    let rd = r.route(APP, &reading()).unwrap();
    let pear = Item::filter(Item::name.eq("pear"))
        .first()
        .on(&w)
        .await
        .unwrap()
        .unwrap();
    let done = pear.destroy().on(&rd).await;
    json!({"error": failed(&done), "left": names(&w).await.contains(&"pear".to_string())})
}

/// R06 `update_all` and `delete_all` through the reading role.
async fn r06(_db: &Db) -> Value {
    let r = registry().await;
    let w = r.route(APP, &writing()).unwrap();
    let rd = r.route(APP, &reading()).unwrap();
    let u = Item::filter(Item::qty.gt(0))
        .change()
        .set(Item::qty, 0)
        .update_all()
        .on(&rd)
        .await;
    let d = Item::filter(Item::qty.gt(0)).delete_all().on(&rd).await;
    json!({"update_all": failed(&u), "delete_all": failed(&d), "qty": qty(&w, "plum").await})
}

/// R07 a raw `INSERT` through the reading role raises; `SELECT` and `EXPLAIN` do not.
async fn r07(_db: &Db) -> Value {
    let rd = registry().await.route(APP, &reading()).unwrap();
    let insert = raw::execute("INSERT INTO items (name, qty) VALUES ('raw', 1)")
        .run()
        .on(&rd)
        .await;
    let select = raw::execute("SELECT 1").run().on(&rd).await;
    let explain = raw::execute("EXPLAIN SELECT * FROM items")
        .run()
        .on(&rd)
        .await;
    json!({"insert": failed(&insert), "select": failed(&select), "explain": failed(&explain)})
}

/// R08 reading outer, writing inner: the inner block writes.
async fn r08(_db: &Db) -> Value {
    let r = registry().await;
    let outer = reading();
    let inner = outer.role(Role::Writing);
    let a = Item::new()
        .set(Item::name, "lime")
        .set(Item::qty, 1)
        .create()
        .on(&r.route(APP, &outer).unwrap())
        .await;
    let b = Item::new()
        .set(Item::name, "lime")
        .set(Item::qty, 1)
        .create()
        .on(&r.route(APP, &inner).unwrap())
        .await;
    json!({"outer": failed(&a), "inner": failed(&b), "stored": qty(&r.route(APP, &writing()).unwrap(), "lime").await})
}

/// R09 writing outer, reading inner: the inner block refuses, the outer writes again after it.
async fn r09(_db: &Db) -> Value {
    let r = registry().await;
    let outer = writing();
    let inner = outer.role(Role::Reading);
    let a = Item::new()
        .set(Item::name, "date")
        .set(Item::qty, 1)
        .create()
        .on(&r.route(APP, &inner).unwrap())
        .await;
    let b = Item::new()
        .set(Item::name, "date")
        .set(Item::qty, 1)
        .create()
        .on(&r.route(APP, &outer).unwrap())
        .await;
    json!({"inner": failed(&a), "outer": failed(&b)})
}

/// R10 `while_preventing_writes`: reads pass, writes raise; a nested `(false)` writes.
async fn r10(_db: &Db) -> Value {
    let r = registry().await;
    let guard = writing().preventing_writes(true);
    let g = r.route(APP, &guard).unwrap();
    let read = Item::query().count().on(&g).await;
    let write = Item::new()
        .set(Item::name, "nut")
        .set(Item::qty, 1)
        .create()
        .on(&g)
        .await;
    let lifted = guard.preventing_writes(false);
    let ok = Item::new()
        .set(Item::name, "nut")
        .set(Item::qty, 1)
        .create()
        .on(&r.route(APP, &lifted).unwrap())
        .await;
    json!({"read": failed(&read), "write": failed(&write), "nested_false": failed(&ok)})
}

/// R11 a transaction under the reading role (`connected_to(role: :reading) { transaction { .. } }`):
/// reads pass, a write raises and nothing is stored.
async fn r11(_db: &Db) -> Value {
    let r = registry().await;
    let rd = r.route(APP, &reading()).unwrap();
    let before = Item::query().count().await.unwrap();
    let out = rd
        .transaction(async |tx| {
            let n = Item::query().count().await?;
            Item::new()
                .set(Item::name, "tx")
                .set(Item::qty, 1)
                .create()
                .on(tx)
                .await?;
            Ok::<_, Error>(n)
        })
        .await;
    json!({"error": failed(&out), "added": Item::query().count().await.unwrap() - before})
}

/// R12 aggregates through the reading role: sum, max, exists.
async fn r12(_db: &Db) -> Value {
    let r = registry().await;
    let rd = r.route(APP, &reading()).unwrap();
    let sum: Option<i64> = Item::query().sum(Item::qty).on(&rd).await.unwrap();
    let max = Item::query().maximum(Item::qty).on(&rd).await.unwrap();
    let any = Item::filter(Item::name.eq("apple"))
        .exists()
        .on(&rd)
        .await
        .unwrap();
    let none = Item::filter(Item::name.eq("nothing"))
        .exists()
        .on(&rd)
        .await
        .unwrap();
    json!({"sum": sum, "max": max, "exists": any, "missing": none})
}

/// R13 a transaction on the writing role: the reading role sees its rows after the commit.
async fn r13(db: &Db) -> Value {
    let r = registry().await;
    let rd = r.route(APP, &reading()).unwrap();
    db.transaction(async |_tx| {
        Item::new()
            .set(Item::name, "mango")
            .set(Item::qty, 2)
            .create()
            .await?;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    json!({"seen": qty(&rd, "mango").await})
}

/// R14 the role of each executor, and whether it prevents writes.
async fn r14(_db: &Db) -> Value {
    let r = registry().await;
    let role = |s: &Scope| {
        let e = r.route(APP, s).unwrap();
        json!([
            format!("{:?}", e.role()).to_lowercase(),
            e.is_preventing_writes()
        ])
    };
    json!({"writing": role(&writing()), "reading": role(&reading()),
           "prevented": role(&writing().preventing_writes(true))})
}

/// R15 a missing row through the reading role: `find` is not found; `first` is nothing.
async fn r15(_db: &Db) -> Value {
    let r = registry().await;
    let rd = r.route(APP, &reading()).unwrap();
    let found = Item::find(Id::new(9999)).on(&rd).await;
    let first = Item::filter(Item::name.eq("ghost")).first().on(&rd).await;
    json!({"find": failed(&found), "first": first.ok().map(|f| f.is_some())})
}

/// R16 a new record `save`d through the reading role raises.
async fn r16(_db: &Db) -> Value {
    let r = registry().await;
    let rd = r.route(APP, &reading()).unwrap();
    let made = Item::new()
        .set(Item::name, "pecan")
        .set(Item::qty, 0)
        .create()
        .on(&rd)
        .await;
    json!({"error": failed(&made), "stored": qty(&r.route(APP, &writing()).unwrap(), "pecan").await})
}

/// R17 find-or-create through the reading role: an existing row is found without a write, a missing
/// one raises.
async fn r17(_db: &Db) -> Value {
    let r = registry().await;
    let rd = r.route(APP, &reading()).unwrap();
    let have = Item::filter(Item::name.eq("apple"))
        .first()
        .on(&rd)
        .await
        .unwrap();
    let missing = match Item::filter(Item::name.eq("quince"))
        .first()
        .on(&rd)
        .await
        .unwrap()
    {
        Some(_) => Ok(()),
        None => Item::new()
            .set(Item::name, "quince")
            .set(Item::qty, 1)
            .create()
            .on(&rd)
            .await
            .map(|_| ()),
    };
    json!({"found": have.is_some(), "missing": failed(&missing)})
}

/// R18 the table after the run, read through the reading role.
async fn r18(_db: &Db) -> Value {
    let r = registry().await;
    let rd = r.route(APP, &reading()).unwrap();
    let all = Item::query().order(Item::id).all().on(&rd).await.unwrap();
    json!(all
        .iter()
        .map(|i| json!([i.name, i.qty]))
        .collect::<Vec<_>>())
}
