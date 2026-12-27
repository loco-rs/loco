//! Workflow steps W01..W18 (D1836): enums, optimistic locking, nested attributes, callbacks, transactions.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{Graph, NestedMany};
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("W01", |db| Box::pin(w01(db))),
    ("W02", |db| Box::pin(w02(db))),
    ("W03", |db| Box::pin(w03(db))),
    ("W04", |db| Box::pin(w04(db))),
    ("W05", |db| Box::pin(w05(db))),
    ("W06", |db| Box::pin(w06(db))),
    ("W07", |db| Box::pin(w07(db))),
    ("W08", |db| Box::pin(w08(db))),
    ("W09", |db| Box::pin(w09(db))),
    ("W10", |db| Box::pin(w10(db))),
    ("W11", |db| Box::pin(w11(db))),
    ("W12", |db| Box::pin(w12(db))),
    ("W13", |db| Box::pin(w13(db))),
    ("W14", |db| Box::pin(w14(db))),
    ("W15", |db| Box::pin(w15(db))),
    ("W16", |db| Box::pin(w16(db))),
    ("W17", |db| Box::pin(w17(db))),
    ("W18", |db| Box::pin(w18(db))),
];

fn status_s(s: Status) -> &'static str {
    match s {
        Status::Draft => "draft",
        Status::Active => "active",
        Status::Archived => "archived",
    }
}

fn state_s(s: State) -> &'static str {
    match s {
        State::Todo => "todo",
        State::Doing => "doing",
        State::Done => "done",
    }
}

async fn counts(_db: &Db) -> Value {
    json!({"projects": Project::query().count().await.unwrap(), "tasks": Task::query().count().await.unwrap()})
}

async fn pstate(_db: &Db, id: i64) -> Value {
    let p = Project::find(id).await.unwrap();
    json!([p.name, status_s(p.status), p.priority, p.lock_version])
}

async fn tasks_of(_db: &Db, id: i64) -> Vec<Value> {
    Task::filter(Task::project_id.eq(Id::<Project>::new(id)))
        .order(Task::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|t| json!([t.id.into_inner(), t.title, state_s(t.state), t.hours]))
        .collect()
}

fn task(title: &str, state: State, hours: i32) -> TaskParams {
    TaskParams::new().title(title).state(state).hours(hours)
}

/// workflow.01 enum scopes, predicates and groupings.
async fn w01(_db: &Db) -> Value {
    let counts: Vec<Value> = Project::query()
        .order(Project::status)
        .group(Project::status)
        .select((Project::status, count()))
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|(s, n): (Status, i64)| json!([status_s(s), n]))
        .collect();
    let names = |q: Query<Project>| q.order(Project::id).select(Project::name);
    let active = names(Project::filter(Project::status.eq(Status::Active)))
        .all()
        .await
        .unwrap();
    let not_archived: Vec<String> = names(Project::filter(Project::status.ne(Status::Archived)))
        .all()
        .await
        .unwrap();
    let predicates: Vec<Value> = Project::query()
        .order(Project::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|p| {
            json!([
                p.name,
                p.status == Status::Active,
                p.status == Status::Draft,
                p.status == Status::Archived
            ])
        })
        .collect();
    let task_states: Vec<Value> = Task::query()
        .order(Task::state)
        .group(Task::state)
        .select((Task::state, count()))
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|(s, n): (State, i64)| json!([state_s(s), n]))
        .collect();
    let done = Task::filter(Task::state.eq(State::Done))
        .count()
        .await
        .unwrap();
    let not_done: Vec<String> = Task::filter(Task::state.ne(State::Done))
        .order(Task::id)
        .select(Task::title)
        .all()
        .await
        .unwrap();
    let active_or_draft: Vec<String> = names(Project::filter(
        Project::status.eq(Status::Active) | Project::status.eq(Status::Draft),
    ))
    .all()
    .await
    .unwrap();
    let combo: Vec<String> = names(Project::filter(
        Project::status.ne(Status::Archived) & Project::priority.ge(2),
    ))
    .all()
    .await
    .unwrap();
    let summed: Vec<Value> = Project::query()
        .joins(Project::tasks)
        .order(Project::status)
        .group(Project::status)
        .select((Project::status, sum(Task::hours)))
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|(s, n): (Status, Option<i64>)| json!([status_s(s), n]))
        .collect();
    json!({"counts": counts, "active": active, "not_archived": not_archived, "predicates": predicates,
           "statuses": ["draft", "active", "archived"], "task_states": task_states, "done": done, "not_done": not_done,
           "active_or_draft": active_or_draft, "combo": combo, "summed": summed})
}

/// workflow.02 enum writes: a bang transition, a bulk update, an update.
async fn w02(db: &Db) -> Value {
    let p = Project::find(2).await.unwrap();
    let p = p
        .change()
        .set(Project::status, Status::Active)
        .update()
        .await
        .unwrap();
    let mid = json!([status_s(p.status), p.lock_version, pstate(db, 2).await]);
    let n = Project::filter(Project::status.eq(Status::Draft))
        .change()
        .set(Project::status, Status::Archived)
        .no_touch()
        .update_all()
        .await
        .unwrap();
    p.change().set(Project::priority, 7).update().await.unwrap();
    Project::find(4)
        .await
        .unwrap()
        .change()
        .set(Project::status, Status::Archived)
        .update()
        .await
        .unwrap();
    let after: Vec<Value> = Project::query()
        .order(Project::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|x| json!([x.name, status_s(x.status), x.lock_version]))
        .collect();
    let archived: Vec<String> = Project::filter(Project::status.eq(Status::Archived))
        .order(Project::id)
        .select(Project::name)
        .all()
        .await
        .unwrap();
    let t = Task::find(1)
        .await
        .unwrap()
        .change()
        .set(Task::state, State::Doing)
        .update()
        .await
        .unwrap();
    let doing: Vec<i64> = Task::filter(Task::state.eq(State::Doing))
        .order(Task::id)
        .select(Task::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect();
    json!({"bang": true, "mid": mid, "n": n, "after": after, "archived": archived, "task": state_s(t.state), "tasks_doing": doing})
}

/// workflow.03 two copies of one row: the second write is stale, so is a destroy.
async fn w03(db: &Db) -> Value {
    let a = Project::find(1).await.unwrap();
    let b = Project::find(1).await.unwrap();
    let a = a
        .change()
        .set(Project::name, "Alpha A")
        .update()
        .await
        .unwrap();
    let stale = match b
        .clone()
        .change()
        .set(Project::name, "Alpha B")
        .update()
        .await
    {
        Ok(_) => "ok",
        Err(Error::Stale { .. }) => "stale",
        Err(e) => panic!("{e}"),
    };
    let del = match b.destroy().await {
        Ok(_) => "ok",
        Err(Error::Stale { .. }) => "stale",
        Err(e) => panic!("{e}"),
    };
    let tasks_left = Task::filter(Task::project_id.eq(Id::<Project>::new(1)))
        .count()
        .await
        .unwrap();
    let b = Project::find(1).await.unwrap();
    let b = b
        .change()
        .set(Project::name, "Alpha B")
        .update()
        .await
        .unwrap();
    let c = Project::find(1).await.unwrap();
    let c = c
        .change()
        .set(Project::name, "Alpha B")
        .update()
        .await
        .unwrap();
    json!({"a_lock": a.lock_version, "stale": stale, "del": del, "tasks_left": tasks_left, "final": pstate(db, 1).await,
           "b_lock": b.lock_version, "same_value": c.lock_version})
}

async fn lock_of(_db: &Db, id: i64) -> i32 {
    Project::find(id).await.unwrap().lock_version
}

/// workflow.04 what bulk writes, touch, counters and an unlocked write do to lock_version.
async fn w04(db: &Db) -> Value {
    let by_id = || Project::filter(Project::id.eq(Id::<Project>::new(4)));
    by_id()
        .change()
        .set(Project::priority, 9)
        .no_touch()
        .update_all()
        .await
        .unwrap();
    let l1 = lock_of(db, 4).await;
    by_id()
        .change()
        .set(Project::priority, Project::priority + 1)
        .keep_version()
        .no_touch()
        .update_all()
        .await
        .unwrap();
    let l2 = lock_of(db, 4).await;
    let p = Project::find(4).await.unwrap();
    let p = p.touch().await.unwrap();
    let l3 = json!([p.lock_version, lock_of(db, 4).await]);
    by_id()
        .change()
        .set(Project::priority, 0)
        .keep_version()
        .no_touch()
        .update_all()
        .await
        .unwrap();
    let l4 = json!([p.lock_version, lock_of(db, 4).await]);
    by_id()
        .change()
        .set(Project::priority, 4)
        .no_touch()
        .update_all()
        .await
        .unwrap();
    let l5 = lock_of(db, 4).await;
    Project::counters([4])
        .add(Project::priority, 1)
        .update()
        .await
        .unwrap();
    let l6 = lock_of(db, 4).await;
    Project::counters([4])
        .add(Project::priority, 1)
        .update()
        .await
        .unwrap();
    let after = Project::find(4).await.unwrap();
    let l7 = json!([after.lock_version, after.lock_version, after.priority]);
    Project::counters([4])
        .add(Project::priority, 1)
        .touch()
        .update()
        .await
        .unwrap();
    let after2 = Project::find(4).await.unwrap();
    let l8 = json!([
        after2.lock_version,
        after2.updated_at.format("%H:%M").to_string()
    ]);
    json!({"l1": l1, "l2": l2, "l3": l3, "l4": l4, "l5": l5, "l6": l6, "l7": l7, "l8": l8, "priority": after2.priority})
}

/// workflow.05 a project created with nested tasks: blank titles are rejected, the callbacks run in Rails' order.
async fn w05(db: &Db) -> Value {
    take_log();
    let p = Graph::create(
        Project::new()
            .set(Project::name, "Epsilon")
            .set(Project::status, Status::Draft)
            .set(Project::priority, 1),
    )
    .nested(
        Project::tasks,
        NestedMany::from(vec![
            task("a", State::Todo, 2),
            task("", State::Todo, 1),
            task("c", State::Doing, 3),
            task("  ", State::Done, 9),
        ]),
    )
    .save()
    .on(db)
    .await
    .unwrap();
    let log = take_log();
    let id = p.id.into_inner();
    let tasks: Vec<Value> = tasks_of(db, id)
        .await
        .into_iter()
        .map(|t| json!([t[1], t[2], t[3]]))
        .collect();
    let task_ids: Vec<i64> = Task::filter(Task::project_id.eq(p.id))
        .order(Task::id)
        .select(Task::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect();
    json!({"id": id, "tasks": tasks, "task_ids": task_ids, "log": log, "counts": counts(db).await,
           "lock": Project::find(id).await.unwrap().lock_version})
}

/// workflow.06 nested update: by id, `_destroy`, a rejected update, a new record, an unknown id, the lock.
async fn w06(db: &Db) -> Value {
    let p = Project::find(4).await.unwrap();
    let t: Vec<Id<Task>> = Task::filter(Task::project_id.eq(p.id))
        .order(Task::id)
        .select(Task::id)
        .all()
        .await
        .unwrap();
    let lock0 = p.lock_version;
    take_log();
    Graph::of(&p)
        .nested(
            Project::tasks,
            NestedMany::from(vec![
                TaskParams::new().id(t[0]).hours(40),
                TaskParams::new().id(t[1]).destroy(),
                TaskParams::new().id(t[2]).title(""),
                task("extra", State::Todo, 1),
            ]),
        )
        .save()
        .on(db)
        .await
        .unwrap();
    let log = take_log();
    let after_children = json!([lock_of(db, 4).await, tasks_of(db, 4).await]);
    let p = Project::find(4).await.unwrap();
    let _ = &p;
    take_log();
    let p = Project::find(4).await.unwrap();
    Graph::update(
        Project::find(4)
            .await
            .unwrap()
            .change()
            .set(Project::name, "Delta 2"),
    )
    .nested(
        Project::tasks,
        NestedMany::from(vec![TaskParams::new().id(t[0]).hours(41)]),
    )
    .save()
    .on(db)
    .await
    .unwrap();
    let _ = p;
    let log2 = take_log();
    let missing = match Graph::of(&Project::find(4).await.unwrap())
        .nested(
            Project::tasks,
            NestedMany::from(vec![TaskParams::new().id(Id::new(99_999)).hours(1)]),
        )
        .save()
        .on(db)
        .await
    {
        Ok(_) => "ok",
        Err(Error::NestedNotFound { .. }) => "not_found",
        Err(e) => panic!("{e}"),
    };
    json!({"lock0": lock0, "log": log, "after_children": after_children, "log2": log2,
           "final": [lock_of(db, 4).await, tasks_of(db, 4).await], "missing": missing})
}

/// workflow.07 `limit = 4`.
async fn w07(db: &Db) -> Value {
    let batch = |prefix: &str, n: usize| -> NestedMany<TaskParams> {
        NestedMany::from(
            (0..n)
                .map(|i| task(&format!("{prefix}{i}"), State::Todo, 1))
                .collect::<Vec<_>>(),
        )
    };
    let p = Project::find(1).await.unwrap();
    let five = match Graph::of(&p)
        .nested(Project::tasks, batch("n", 5))
        .save()
        .on(db)
        .await
    {
        Ok(_) => "ok",
        Err(Error::TooManyRecords { .. }) => "too_many",
        Err(e) => panic!("{e}"),
    };
    let four = match Graph::of(&p)
        .nested(Project::tasks, batch("m", 4))
        .save()
        .on(db)
        .await
    {
        Ok(_) => "ok",
        Err(Error::TooManyRecords { .. }) => "too_many",
        Err(e) => panic!("{e}"),
    };
    let titles: Vec<String> = Task::filter(Task::project_id.eq(p.id))
        .order(Task::id)
        .select(Task::title)
        .all()
        .await
        .unwrap();
    json!({"five": five, "four": four, "tasks": titles.len(), "titles": titles})
}

/// workflow.08 a nested record that fails validation saves nothing.
async fn w08(db: &Db) -> Value {
    let before = counts(db).await;
    let graph = Graph::create(
        Project::new()
            .set(Project::name, "Bad")
            .set(Project::status, Status::Draft),
    )
    .nested(
        Project::tasks,
        NestedMany::from(vec![task("x", State::Todo, -1), task("y", State::Todo, 2)]),
    );
    let errs = graph.validate();
    let keys: Vec<String> = match &errs {
        Ok(()) => Vec::new(),
        Err(e) => {
            let mut k: Vec<String> = e.iter().map(|(k, _)| k.to_string()).collect();
            k.sort();
            k.dedup();
            k
        }
    };
    let saved = graph.save().on(db).await.is_ok();
    let empty = Project::new()
        .set(Project::name, "")
        .set(Project::status, Status::Draft)
        .create()
        .await;
    let empty_keys: Vec<String> = match &empty {
        Err(Error::Validation(e)) => {
            let mut k: Vec<String> = e.iter().map(|(k, _)| k.to_string()).collect();
            k.dedup();
            k
        }
        _ => Vec::new(),
    };
    json!({"saved": saved, "keys": keys, "empty_saved": empty.is_ok(), "empty_keys": empty_keys, "before": before,
           "after": counts(db).await, "persisted": false})
}

/// workflow.09 callback order on a plain create and a create with nested tasks.
async fn w09(db: &Db) -> Value {
    take_log();
    let p = Project::new()
        .set(Project::name, "Zeta")
        .set(Project::status, Status::Active)
        .create()
        .await
        .unwrap();
    let log = take_log();
    let with = Graph::create(
        Project::new()
            .set(Project::name, "Eta")
            .set(Project::status, Status::Draft),
    )
    .nested(
        Project::tasks,
        NestedMany::from(vec![task("t1", State::Todo, 1), task("t2", State::Todo, 2)]),
    )
    .save()
    .on(db)
    .await
    .unwrap();
    let nested = take_log();
    json!({"create": log, "nested": nested, "ids": [p.id.into_inner(), with.id.into_inner()]})
}

/// workflow.10 callback order on update, a no-change update, touch, save with no change.
async fn w10(db: &Db) -> Value {
    let p = Project::find(3).await.unwrap();
    take_log();
    let p = p.change().set(Project::priority, 8).update().await.unwrap();
    let upd = take_log();
    let p = p.change().set(Project::priority, 8).update().await.unwrap();
    let same = take_log();
    let p = p.touch().await.unwrap();
    let touched = take_log();
    let p = p.change().update().await.unwrap();
    let save = take_log();
    p.change()
        .set(Project::name, "Gamma 2")
        .set(Project::status, Status::Active)
        .update()
        .await
        .unwrap();
    let bumped = take_log();
    json!({"update": upd, "same": same, "touch": touched, "save": save, "bumped": bumped, "state": pstate(db, 3).await})
}

/// workflow.11 callback order on destroy, with and without dependent tasks.
async fn w11(db: &Db) -> Value {
    let p = Project::find(2).await.unwrap();
    let tasks = Task::filter(Task::project_id.eq(p.id))
        .count()
        .await
        .unwrap();
    take_log();
    p.destroy().await.unwrap();
    let log = take_log();
    let p2 = Project::find(1).await.unwrap();
    let n = Task::filter(Task::project_id.eq(p2.id))
        .count()
        .await
        .unwrap();
    p2.destroy().await.unwrap();
    let log2 = take_log();
    json!({"log": log, "tasks": tasks, "log2": log2, "n": n, "counts": counts(db).await, "destroyed": [true, true]})
}

/// workflow.12 two creates in one transaction: the commit callbacks run after the block.
async fn w12(db: &Db) -> Value {
    take_log();
    let ids: (Id<Project>, Id<Project>) = db
        .transaction::<_, _, Error>(async |tx| {
            let a = Project::new()
                .set(Project::name, "Theta")
                .set(Project::status, Status::Draft)
                .create()
                .on(tx)
                .await?;
            let b = Project::new()
                .set(Project::name, "Iota")
                .set(Project::status, Status::Draft)
                .create()
                .on(tx)
                .await?;
            Task::new()
                .set(Task::project_id, a.id)
                .set(Task::title, "inner")
                .set(Task::state, State::Todo)
                .set(Task::hours, 1)
                .create()
                .on(tx)
                .await?;
            ev("block_end");
            Ok((a.id, b.id))
        })
        .await
        .unwrap();
    json!({"log": take_log(), "ids": [ids.0.into_inner(), ids.1.into_inner()], "counts": counts(db).await})
}

/// workflow.13 a rolled-back transaction: no rows, `after_rollback` for each write.
async fn w13(db: &Db) -> Value {
    let before = counts(db).await;
    take_log();
    db.transaction::<_, _, Error>(async |tx| {
        let c = Project::new()
            .set(Project::name, "Kappa")
            .set(Project::status, Status::Draft)
            .create()
            .on(tx)
            .await?;
        Task::new()
            .set(Task::project_id, c.id)
            .set(Task::title, "gone")
            .set(Task::state, State::Todo)
            .set(Task::hours, 1)
            .create()
            .on(tx)
            .await?;
        tx.set_rollback_only();
        Ok(())
    })
    .await
    .unwrap();
    let log = take_log();
    let found = Project::filter(Project::name.eq("Kappa"))
        .exists()
        .await
        .unwrap();
    json!({"log": log, "before": before, "after": counts(db).await, "found": found})
}

/// workflow.14 a savepoint that rolls back inside a transaction that commits.
async fn w14(db: &Db) -> Value {
    let before = counts(db).await;
    take_log();
    db.transaction::<_, _, Error>(async |tx| {
        Project::new()
            .set(Project::name, "Lambda")
            .set(Project::status, Status::Draft)
            .create()
            .on(tx)
            .await?;
        tx.transaction::<_, _, Error>(async |sp| {
            let mu = Project::new()
                .set(Project::name, "Mu")
                .set(Project::status, Status::Draft)
                .create()
                .on(sp)
                .await?;
            Task::new()
                .set(Task::project_id, mu.id)
                .set(Task::title, "inner")
                .set(Task::state, State::Todo)
                .set(Task::hours, 1)
                .create()
                .on(sp)
                .await?;
            sp.set_rollback_only();
            Ok(())
        })
        .await?;
        Project::new()
            .set(Project::name, "Nu")
            .set(Project::status, Status::Draft)
            .create()
            .on(tx)
            .await?;
        ev("block_end");
        Ok(())
    })
    .await
    .unwrap();
    let log = take_log();
    let names: Vec<String> = Project::filter(Project::name.in_list(["Lambda", "Mu", "Nu"]))
        .order(Project::name)
        .select(Project::name)
        .all()
        .await
        .unwrap();
    json!({"log": log, "names": names, "counts": [before, counts(db).await]})
}

/// workflow.15 an invalid record and a raised error roll the transaction back.
async fn w15(db: &Db) -> Value {
    let before = counts(db).await;
    take_log();
    let r: Result<()> = db
        .transaction(async |_tx| {
            Project::new()
                .set(Project::name, "Xi")
                .set(Project::status, Status::Draft)
                .create()
                .await?;
            Project::new()
                .set(Project::name, "")
                .set(Project::status, Status::Draft)
                .create()
                .await?;
            Ok(())
        })
        .await;
    let first = match r {
        Err(Error::Validation(_)) => "ActiveRecord::RecordInvalid",
        other => panic!("{other:?}"),
    };
    let log = take_log();
    let r: Result<()> = db
        .transaction(async |_tx| {
            Project::new()
                .set(Project::name, "Omicron")
                .set(Project::status, Status::Draft)
                .create()
                .await?;
            Err(Error::aborted::<Project>(Op::Create))
        })
        .await;
    assert!(r.is_err());
    let log2 = take_log();
    json!({"err": [first, "boom"], "log": log, "log2": log2, "before": before, "after": counts(db).await})
}

/// workflow.16 a named savepoint rolled back to, then released.
async fn w16(db: &Db) -> Value {
    take_log();
    db.transaction::<_, _, Error>(async |tx| {
        Project::new()
            .set(Project::name, "Pi")
            .set(Project::status, Status::Draft)
            .create()
            .on(tx)
            .await?;
        let a = tx.savepoint("a").await?;
        Project::new()
            .set(Project::name, "Rho")
            .set(Project::status, Status::Draft)
            .create()
            .on(&a)
            .await?;
        a.rollback_to().await?;
        Project::new()
            .set(Project::name, "Sigma")
            .set(Project::status, Status::Draft)
            .create()
            .on(&a)
            .await?;
        a.release().await?;
        Ok(())
    })
    .await
    .unwrap();
    let log = take_log();
    let names: Vec<String> = Project::filter(Project::name.in_list(["Pi", "Rho", "Sigma"]))
        .order(Project::name)
        .select(Project::name)
        .all()
        .await
        .unwrap();
    json!({"log": log, "names": names})
}

/// workflow.17 a nested change with a parent change bumps the lock once; the stale copy is refused.
async fn w17(db: &Db) -> Value {
    let p = Project::find(4).await.unwrap();
    let stale = Project::find(4).await.unwrap();
    let first = Task::filter(Task::project_id.eq(p.id))
        .order(Task::id)
        .select(Task::id)
        .first()
        .await
        .unwrap()
        .unwrap();
    take_log();
    Graph::update(p.change().set(Project::priority, 6))
        .nested(
            Project::tasks,
            NestedMany::from(vec![TaskParams::new().id(first).hours(1)]),
        )
        .save()
        .on(db)
        .await
        .unwrap();
    let log = take_log();
    let r = match stale.change().set(Project::priority, 66).update().await {
        Ok(_) => "ok",
        Err(Error::Stale { .. }) => "stale",
        Err(e) => panic!("{e}"),
    };
    json!({"log": log, "stale": r, "lock": lock_of(db, 4).await})
}

/// workflow.18 the end state.
async fn w18(db: &Db) -> Value {
    let projects: Vec<Value> = Project::query()
        .order(Project::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|p| json!([p.name, status_s(p.status), p.lock_version]))
        .collect();
    let tasks: Vec<Value> = Task::query()
        .order(Task::state)
        .group(Task::state)
        .select((Task::state, count()))
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|(s, n): (State, i64)| json!([state_s(s), n]))
        .collect();
    let hours = Task::filter(Task::state.eq(State::Done))
        .sum(Task::hours)
        .await
        .unwrap()
        .unwrap_or(0);
    json!({"projects": projects, "tasks": tasks, "hours": hours, "counts": counts(db).await})
}
