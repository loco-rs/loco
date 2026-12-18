//! Workload steps W01..W08 (D2106): `all_queries` default scope on a record's own writes and reload,
//! a default scope's where on new records, `scoping`, an association over a default scope,
//! `unscope` inside a scope.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Account, Owner, Ticket, TicketScopes};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "W01" => w01, "W02" => w02, "W03" => w03, "W04" => w04,
    "W05" => w05, "W06" => w06, "W07" => w07, "W08" => w08,
}

fn outcome<T>(r: loco_orm::Result<T>) -> Value {
    match r {
        Ok(_) => json!("ok"),
        Err(e) => json!(e.label()),
    }
}

async fn account(db: &Db, id: i64) -> Account {
    Account::unscoped()
        .filter(Account::id.eq(Id::new(id)))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn name_of(db: &Db, id: i64) -> String {
    account(db, id).await.name
}

async fn titles(q: Query<Ticket>, db: &Db) -> Vec<String> {
    q.order(Ticket::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.title)
        .collect()
}

/// W01 all_queries: a record's own UPDATE carries the default scope.
async fn w01(db: &Db) -> Value {
    let b1 = account(db, 3).await;
    let outside = b1.change().set(Account::name, "b1x").update(db).await;
    let a1 = Account::find(Id::new(1), db).await.unwrap();
    let inside = a1.change().set(Account::name, "a1x").update(db).await;
    assert!(
        matches!(outside, Err(Error::NotFound { .. })),
        "{outside:?}"
    );
    json!({"outside": {"n_a": "update returns the stored record in Rust: a row the scope hides is NotFound; Rails answers true and writes nothing"},
           "outside_name": name_of(db, 3).await, "inside": outcome(inside), "inside_name": name_of(db, 1).await})
}

/// W02 reload.
async fn w02(db: &Db) -> Value {
    let b1 = account(db, 3).await;
    let a1 = Account::find(Id::new(1), db).await.unwrap();
    json!({"outside": outcome(b1.reload(db).await), "inside": outcome(a1.reload(db).await),
           "find": outcome(Account::find(Id::new(3), db).await),
           "unscoped": outcome(Account::unscoped().filter(Account::id.eq(Id::new(3))).first(db).await.map(|r| r.unwrap()))})
}

/// W03 destroy and delete outside the scope.
async fn w03(db: &Db) -> Value {
    let b1 = account(db, 3).await;
    let destroyed = b1.destroy(db).await;
    let again = account(db, 3).await;
    let deleted = again.destroy(db).await;
    assert!(destroyed.is_err() && deleted.is_err());
    json!({"outside": {"n_a": "delete is NotFound for a row the scope hides; Rails answers the record and removes nothing"},
           "still_there": Account::unscoped().filter(Account::tenant_id.eq(2)).count(db).await.unwrap()})
}

/// W04 relation writes: the default scope on `update_all`, `unscoped` without it.
async fn w04(db: &Db) -> Value {
    let scoped = Account::query()
        .change()
        .set(Account::balance, Account::balance + 1)
        .update_all(db)
        .await
        .unwrap();
    let all = Account::unscoped()
        .all_rows()
        .change()
        .set(Account::balance, Account::balance + 1000)
        .update_all(db)
        .await
        .unwrap();
    let balances: Vec<i32> = Account::unscoped()
        .order(Account::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|a| a.balance)
        .collect();
    json!({"scoped": scoped, "unscoped": all, "balances": balances})
}

/// W05 a default scope's where sets the attribute of a new record.
async fn w05(db: &Db) -> Value {
    let new = Ticket::query().scope_for_create().get(Ticket::open);
    let created = Ticket::query()
        .create(
            Ticket::new()
                .set(Ticket::owner_id, Id::new(1))
                .set(Ticket::title, "w05"),
            db,
        )
        .await
        .unwrap();
    let closed = Ticket::new()
        .set(Ticket::open, false)
        .attribute(Ticket::open);
    let unscoped = Ticket::unscoped().scope_for_create().get(Ticket::open);
    let closed_created = Ticket::unscoped()
        .create(
            Ticket::new()
                .set(Ticket::owner_id, Id::new(1))
                .set(Ticket::title, "w05b")
                .set(Ticket::open, false),
            db,
        )
        .await
        .unwrap();
    json!({"new": new, "created": created.open, "explicit": closed, "unscoped": unscoped,
           "created_visible": Ticket::filter(Ticket::title.eq("w05")).count(db).await.unwrap(),
           "closed_created": closed_created.open,
           "closed_visible": Ticket::filter(Ticket::title.eq("w05b")).count(db).await.unwrap()})
}

/// W06 `scoping { create }`: the scope is a value; the finder or `create` starts from it.
async fn w06(db: &Db) -> Value {
    let scope = Ticket::filter(Ticket::title.eq("scoped")).scoping();
    let made = scope
        .all()
        .create(Ticket::new().set(Ticket::owner_id, Id::new(2)), db)
        .await
        .unwrap();
    let outer = Ticket::filter(Ticket::title.eq("outer")).scoping();
    let nested = outer.scoping(Ticket::filter(Ticket::owner_id.eq(Id::new(1))));
    let n = nested.all().create(Ticket::new(), db).await.unwrap();
    let unscoped_new = outer.unscoped().scope_for_create().get(Ticket::title);
    json!({"made": [made.title, made.open], "nested": [n.title, n.owner_id.get(), n.open], "unscoped_new": unscoped_new})
}

/// W07 an association over a default scope.
async fn w07(db: &Db) -> Value {
    let ann = Owner::find(Id::new(1), db).await.unwrap();
    json!({"default": titles(ann.related(Owner::tickets), db).await,
           "unscope": titles(ann.related(Owner::tickets).unscope(Ticket::open), db).await,
           "everything": titles(ann.related(Owner::tickets).everything(), db).await,
           "closed": titles(ann.related(Owner::tickets).closed(), db).await,
           "unscoped_is_all": Ticket::unscoped().filter(Ticket::owner_id.eq(Id::new(1))).count(db).await.unwrap(),
           "through_scope": titles(Ticket::filter(Ticket::owner_id.eq(Id::new(2))), db).await,
           "count": ann.related(Owner::tickets).count(db).await.unwrap(),
           "unscope_count": ann.related(Owner::tickets).unscope(Ticket::open).count(db).await.unwrap()})
}

/// W08 unscope inside a scope, and the order of chaining.
async fn w08(db: &Db) -> Value {
    json!({"everything": titles(Ticket::query().everything(), db).await,
           "closed": titles(Ticket::query().closed(), db).await,
           "closed_titled": titles(Ticket::query().closed().filter(Ticket::title.eq("t2")), db).await,
           "titled_closed": titles(Ticket::filter(Ticket::title.eq("t2")).closed(), db).await,
           "titled_everything": titles(Ticket::filter(Ticket::title.eq("t2")).everything(), db).await,
           "rewhere": titles(Ticket::query().rewhere(Ticket::open.eq(false)), db).await})
}
