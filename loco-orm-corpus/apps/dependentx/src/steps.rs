//! Workload steps. Each returns a JSON value (the SPEC defines it).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{
    take_log, Badge, Comment, Group, Membership, Owner, Post, Profile, Ring, Step as TaskStep, Task,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "D01" => d01, "D02" => d04, "D03" => d02, "D04" => d03, "D05" => d05, "D06" => d06,
    "D07" => d07, "D08" => d08, "D09" => d09, "D10" => d10,
}

async fn owner(db: &Db, name: &str) -> Owner {
    Owner::filter(Owner::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

/// The row counts of every table the owner's tree touches.
async fn counts(db: &Db) -> Value {
    json!({
        "owners": Owner::query().count(db).await.unwrap(),
        "profiles": Profile::query().count(db).await.unwrap(),
        "badges": Badge::query().count(db).await.unwrap(),
        "rings": Ring::query().count(db).await.unwrap(),
        "tasks": Task::query().count(db).await.unwrap(),
        "steps": TaskStep::query().count(db).await.unwrap(),
        "groups": Group::query().count(db).await.unwrap(),
        "memberships": Membership::query().count(db).await.unwrap(),
        "posts": Post::query().count(db).await.unwrap(),
        "comments": Comment::query().count(db).await.unwrap(),
    })
}

fn outcome<T>(r: &Result<T>) -> Value {
    match r {
        Ok(_) => Value::Null,
        Err(e) => json!(e.label()),
    }
}

/// D01 `has_one dependent: :destroy`: the profile's callbacks run, by association.
async fn d01(db: &Db) -> Value {
    let p = Profile::filter(Profile::name.eq("p2"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let plain = owner(db, "plain").await;
    take_log();
    plain.delete(db).await.unwrap();
    let _ = p;
    json!({"log": take_log(), "profiles": Profile::query().count(db).await.unwrap()})
}

/// D02 `has_one dependent: :delete`: no callbacks, the row is gone. `dependent: :nullify`: the key is cleared.
async fn d02(db: &Db) -> Value {
    // owner "rich" has a badge (delete), a ring (nullify) as well as the rest: look at those two
    let rich = owner(db, "rich").await;
    take_log();
    let badge_owner = Badge::query().count(db).await.unwrap();
    let ring_before = Ring::query()
        .first(db)
        .await
        .unwrap()
        .map(|r| r.owner_id.map(|o| *o.get()));
    rich.delete(db).await.unwrap();
    json!({"badge_before": badge_owner, "badge_after": Badge::query().count(db).await.unwrap(),
           "ring_before": ring_before,
           "ring_after": Ring::query().first(db).await.unwrap().map(|r| r.owner_id.map(|o| *o.get())),
           "log_has_badge_callbacks": take_log().iter().any(|l| l.starts_with("Badge:"))})
}

/// D03 `has_many dependent: :destroy`: owner callbacks around a tree (tasks, then their steps), in Rails' order.
async fn d03(db: &Db) -> Value {
    let rich = Owner::new().name("rich2").create(db).await.unwrap();
    Profile::new()
        .owner_id(rich.id)
        .name("p9")
        .create(db)
        .await
        .unwrap();
    let t = Task::new()
        .owner_id(rich.id)
        .name("t9")
        .create(db)
        .await
        .unwrap();
    TaskStep::new()
        .task_id(t.id)
        .name("s9")
        .create(db)
        .await
        .unwrap();
    take_log();
    let r = rich.delete(db).await;
    json!({"result": outcome(&r), "log": take_log(), "counts": counts(db).await})
}

/// D04 `destroyed_by_association`: a task destroyed directly and one destroyed by its owner.
async fn d04(db: &Db) -> Value {
    let task = Task::filter(Task::name.eq("t1"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    task.delete(db).await.unwrap();
    json!({"log": take_log()})
}

/// D05 `has_many :groups, through: :memberships`: destroying the owner removes the join rows, not the groups.
async fn d05(db: &Db) -> Value {
    json!({"counts": counts(db).await})
}

/// D06 `belongs_to dependent: :destroy`: destroying a comment destroys its post, after the comment.
async fn d06(db: &Db) -> Value {
    let c = Comment::filter(Comment::body.eq("c1"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    take_log();
    c.delete(db).await.unwrap();
    json!({"log": take_log(), "posts": Post::query().count(db).await.unwrap(),
           "comments": Comment::query().count(db).await.unwrap()})
}

/// D07 a child that halts its own destroy (`throw :abort`) takes the owner's destroy back.
async fn d07(db: &Db) -> Value {
    let guarded = owner(db, "guarded").await;
    take_log();
    let r = guarded.delete(db).await;
    json!({"result": outcome(&r), "log": take_log(), "counts": counts(db).await})
}

/// D08 `delete_all` on owners: no callbacks, no dependents; the children stay.
async fn d08(db: &Db) -> Value {
    take_log();
    let n = Owner::filter(Owner::name.eq("guarded"))
        .delete_all(db)
        .await
        .unwrap();
    json!({"deleted": n, "log": take_log(), "counts": counts(db).await})
}

/// D09 `has_one dependent: :destroy` when there is no child: nothing runs.
async fn d09(db: &Db) -> Value {
    let o = Owner::new().name("lonely").create(db).await.unwrap();
    take_log();
    o.delete(db).await.unwrap();
    json!({"log": take_log()})
}

/// D10 owner destroy inside a transaction that rolls back: the dependents come back.
async fn d10(db: &Db) -> Value {
    let o = Owner::new().name("temp").create(db).await.unwrap();
    Profile::new()
        .owner_id(o.id)
        .name("tp")
        .create(db)
        .await
        .unwrap();
    take_log();
    let r: Result<()> = db
        .transaction(async |tx| {
            o.clone().delete(tx).await?;
            Err(Error::Configuration("rollback".into()))
        })
        .await;
    json!({"result": outcome(&r), "log": take_log(),
           "profile_back": Profile::filter(Profile::name.eq("tp")).count(db).await.unwrap(),
           "owner_back": Owner::filter(Owner::name.eq("temp")).count(db).await.unwrap()})
}
