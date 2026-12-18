//! Workload steps. Each returns the JSON `value` of CONVENTIONS section 3.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("T01", |db| Box::pin(t01(db))),
    ("T02", |db| Box::pin(t02(db))),
    ("T03", |db| Box::pin(t03(db))),
    ("T04", |db| Box::pin(t04(db))),
    ("T05", |db| Box::pin(t05(db))),
    ("T06", |db| Box::pin(t06(db))),
    ("T07", |db| Box::pin(t07(db))),
    ("T08", |db| Box::pin(t08(db))),
    ("T09", |db| Box::pin(t09(db))),
    ("T10", |db| Box::pin(t10(db))),
    ("T11", |db| Box::pin(t11(db))),
    ("T12", |db| Box::pin(t12(db))),
    ("T13", |db| Box::pin(t13(db))),
];

fn label(e: &Error) -> String {
    match e {
        Error::NotFound { .. } => "not_found".into(),
        Error::Validation(_) => "validation".into(),
        Error::UniqueViolation(_) => "unique_violation".into(),
        Error::ForeignKeyViolation(_) => "foreign_key_violation".into(),
        other => format!("{other}"),
    }
}

fn ids<T>(v: &[Id<T>]) -> Vec<i64> {
    v.iter().map(|i| *i.get()).collect()
}

/// T01 projects with their counter cache, open and live counts. Order: total by code.
async fn t01(db: &Db) -> Value {
    let projects = Project::query().order(Project::code).all(db).await.unwrap();
    let open: Vec<(Id<Project>, i64)> = Issue::filter(Issue::state.eq(IssueState::Open))
        .group(Issue::project_id)
        .select((Issue::project_id, count()))
        .all(db)
        .await
        .unwrap();
    let live: Vec<(Id<Project>, i64)> = Issue::query()
        .group(Issue::project_id)
        .select((Issue::project_id, count()))
        .all(db)
        .await
        .unwrap();
    let get = |v: &Vec<(Id<Project>, i64)>, id: Id<Project>| {
        v.iter().find(|x| x.0 == id).map(|x| x.1).unwrap_or(0)
    };
    Value::Array(
        projects
            .iter()
            .map(|p| {
                json!({"code": p.code, "issues_count": p.issues_count, "live": get(&live, p.id), "open": get(&open, p.id)})
            })
            .collect(),
    )
}

/// T02 issues with assignee and labels preloaded (no N+1). Order: total by id.
async fn t02(db: &Db) -> Value {
    let issues = Issue::query()
        .includes(Issue::assignee)
        .includes(Issue::labels)
        .order(Issue::id)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        issues
            .iter()
            .map(|i| {
                let mut labels: Vec<&str> = i.labels().iter().map(|l| l.name.as_str()).collect();
                labels.sort();
                json!({"id": i.id.get(), "title": i.title, "assignee": i.assignee().map(|u| u.name.clone()), "labels": labels})
            })
            .collect(),
    )
}

/// T03 search: case-insensitive match in title or description. Order: total by id.
async fn t03(db: &Db) -> Value {
    let a = Issue::filter(Issue::title.ilike("%login%") | Issue::description.ilike("%login%"))
        .order(Issue::id)
        .ids(db)
        .await
        .unwrap();
    let b = Issue::filter(Issue::title.ilike("%SEARCH%") | Issue::description.ilike("%SEARCH%"))
        .order(Issue::id)
        .ids(db)
        .await
        .unwrap();
    let none = Issue::filter(Issue::title.ilike("%zzz%"))
        .count(db)
        .await
        .unwrap();
    json!({"login": ids(&a), "search": ids(&b), "none": none})
}

/// T04 pagination of the open issues. Order: total by id.
async fn t04(db: &Db) -> Value {
    let q = || Issue::filter(Issue::state.eq(IssueState::Open)).order(Issue::id);
    let p2 = q().paginate(2, 2, db).await.unwrap();
    let past = q().paginate(9, 2, db).await.unwrap();
    let zero = q().paginate(0, 0, db).await.unwrap();
    let one = |p: &Page<Issue>| {
        json!({"page": p.page, "total_pages": p.total_pages, "total_items": p.total_items,
                                       "ids": ids(&p.items.iter().map(|i| i.id).collect::<Vec<_>>())})
    };
    json!({"p2": one(&p2), "past": one(&past), "zero": one(&zero)})
}

// ---- the fat model: state transitions live on `impl Issue` -----------------------------

impl Issue {
    fn may_become(&self, to: IssueState) -> bool {
        use IssueState::*;
        matches!(
            (self.state, to),
            (Open, InProgress)
                | (InProgress, Resolved)
                | (InProgress, Open)
                | (Resolved, Closed)
                | (Resolved, Open)
                | (Closed, Open)
        )
    }

    /// `closed_at` is stamped when the issue closes and cleared when it is reopened.
    async fn advance(&self, to: IssueState, db: &impl Writes<Issue>) -> Result<Issue> {
        if !self.may_become(to) {
            let mut e = loco_orm::error::ValidationErrors::new();
            e.add_base("issue", "cannot change state like that");
            return Err(Error::Validation(e));
        }
        let closed_at = if to == IssueState::Closed {
            Some(db.now())
        } else {
            None
        };
        self.change()
            .set(Issue::state, to)
            .set(Issue::closed_at, closed_at)
            .update(db)
            .await
    }
}

fn state_name(s: IssueState) -> &'static str {
    s.as_db()
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

/// T05 state machine on issue 3. Order: the call sequence.
async fn t05(db: &Db) -> Value {
    let mut out = vec![];
    let mut issue = Issue::find(Id::new(3), db).await.unwrap();
    for to in [
        IssueState::Resolved, // open -> resolved: illegal
        IssueState::InProgress,
        IssueState::Resolved,
        IssueState::Closed,
        IssueState::Closed, // closed -> closed: illegal
        IssueState::Open,
    ] {
        match issue.advance(to, db).await {
            Ok(next) => {
                issue = next;
                out.push(json!({"to": state_name(to), "state": state_name(issue.state), "closed_at": issue.closed_at.map(ts)}));
            }
            Err(e) => out.push(json!({"to": state_name(to), "error": label(&e)})),
        }
    }
    Value::Array(out)
}

/// T06 soft delete: scope, restore, counter cache, bulk. Order: the call sequence.
async fn t06(db: &Db) -> Value {
    async fn count(db: &Db) -> i64 {
        Project::find(Id::new(1), db).await.unwrap().issues_count
    }
    let before = count(db).await;
    let five = Issue::find(Id::new(5), db).await.unwrap();
    five.destroy(db).await.unwrap();
    let after_delete = count(db).await;
    let gone = Issue::find(Id::new(5), db).await.map_err(|e| label(&e));
    let live = Issue::query().count(db).await.unwrap();
    let with_deleted = Issue::query().with_deleted().count(db).await.unwrap();
    let only_deleted = Issue::query()
        .only_deleted()
        .order(Issue::id)
        .ids(db)
        .await
        .unwrap();
    let back = Issue::query()
        .only_deleted()
        .filter(Issue::id.eq(Id::new(5)))
        .sole(db)
        .await
        .unwrap();
    let back = back.restore(db).await.unwrap();
    let after_restore = count(db).await;
    // bulk: soft-delete the closed issues of project 2
    let n = Issue::filter(Issue::project_id.eq(Id::new(2)) & Issue::state.eq(IssueState::Closed))
        .delete_all(db)
        .await
        .unwrap();
    let p2 = Project::find(Id::new(2), db).await.unwrap().issues_count;
    json!({"before": before, "after_delete": after_delete, "find_deleted": gone.err(), "live": live,
           "with_deleted": with_deleted, "only_deleted": ids(&only_deleted), "restored": back.deleted_at.is_none(),
           "after_restore": after_restore, "bulk": n, "p2_count": p2})
}

/// T07 comments and the counter cache. Order: total by issue id.
async fn t07(db: &Db) -> Value {
    let c1 = Comment::new()
        .set(Comment::issue_id, Id::new(3))
        .set(Comment::author_id, Id::new(2))
        .set(Comment::body, "first")
        .create(db)
        .await
        .unwrap();
    let _c2 = Comment::new()
        .set(Comment::issue_id, Id::new(3))
        .set(Comment::author_id, Id::new(4))
        .set(Comment::body, "second")
        .create(db)
        .await
        .unwrap();
    c1.destroy(db).await.unwrap();
    let issues = Issue::query().order(Issue::id).all(db).await.unwrap();
    let live_rows: Vec<(Id<Issue>, i64)> = Comment::query()
        .group(Comment::issue_id)
        .order(Comment::issue_id)
        .select((Comment::issue_id, count()))
        .all(db)
        .await
        .unwrap();
    json!({"cached": issues.iter().map(|i| json!([i.id.get(), i.comments_count])).collect::<Vec<_>>(),
           "rows": live_rows.iter().map(|(i, n)| json!([i.get(), n])).collect::<Vec<_>>()})
}

/// T08 labels (habtm): push, delete, replace, set_ids, clear, and counts through the join.
async fn t08(db: &Db) -> Value {
    let names = |i: Id<Issue>| async move {
        let mut v: Vec<String> = Issue::find(i, db)
            .await
            .unwrap()
            .related(Issue::labels)
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(|l| l.name)
            .collect();
        v.sort();
        v
    };
    let i3 = Issue::find(Id::new(3), db).await.unwrap();
    let l1 = Label::find(Id::new(1), db).await.unwrap();
    let l2 = Label::find(Id::new(2), db).await.unwrap();
    let l3 = Label::find(Id::new(3), db).await.unwrap();
    let w = i3.assoc(Issue::labels);
    let start = names(Id::new(3)).await;
    w.push(&l1, db).await.unwrap();
    let pushed = names(Id::new(3)).await;
    w.delete(&l2, db).await.unwrap();
    let deleted = names(Id::new(3)).await;
    w.replace(&[l2.clone(), l3.clone()], db).await.unwrap();
    let replaced = names(Id::new(3)).await;
    w.set_ids([l1.id], db).await.unwrap();
    let by_ids = names(Id::new(3)).await;
    w.clear(db).await.unwrap();
    let cleared = names(Id::new(3)).await;
    let per_label: Vec<(String, i64)> = Label::query()
        .joins(Label::issues)
        .group(Label::name)
        .order(Label::name)
        .select((Label::name, count()))
        .all(db)
        .await
        .unwrap();
    let without: Vec<Id<Issue>> = Issue::filter(Issue::labels.missing())
        .order(Issue::id)
        .ids(db)
        .await
        .unwrap();
    json!({"start": start, "pushed": pushed, "deleted": deleted, "replaced": replaced, "by_ids": by_ids, "cleared": cleared,
           "per_label": per_label, "unlabelled": ids(&without)})
}

/// T09 assignees. Order: total by id / user id.
async fn t09(db: &Db) -> Value {
    let i3 = Issue::find(Id::new(3), db).await.unwrap();
    let i3 = i3
        .change()
        .set(Issue::assignee_id, Some(Id::new(2)))
        .update(db)
        .await
        .unwrap();
    let i1 = Issue::find(Id::new(1), db).await.unwrap();
    let i1 = i1
        .change()
        .set(Issue::assignee_id, None)
        .update(db)
        .await
        .unwrap();
    let per: Vec<(Option<Id<User>>, i64)> = Issue::query()
        .group(Issue::assignee_id)
        .select((Issue::assignee_id, count()))
        .all(db)
        .await
        .unwrap();
    let mut per: Vec<(i64, i64)> = per
        .into_iter()
        .map(|(u, n)| (u.map(|u| *u.get()).unwrap_or(0), n))
        .collect();
    per.sort();
    let busy: Vec<Id<User>> =
        User::filter(User::assigned.any(Issue::state.eq(IssueState::InProgress)))
            .order(User::id)
            .ids(db)
            .await
            .unwrap();
    let idle = User::filter(User::assigned.missing())
        .order(User::id)
        .ids(db)
        .await
        .unwrap();
    let ada = User::find(Id::new(1), db).await.unwrap();
    let open_of_ada = ada
        .related(User::assigned)
        .filter(Issue::state.eq(IssueState::Open))
        .order(Issue::id)
        .ids(db)
        .await
        .unwrap();
    json!({"i3": i3.assignee_id.map(|u| *u.get()), "i1": i1.assignee_id.map(|u| *u.get()), "per": per,
           "busy": ids(&busy), "idle": ids(&idle), "ada_open": ids(&open_of_ada)})
}

/// T10 constraint and validation errors, as labels.
async fn t10(db: &Db) -> Value {
    let dup_code = Project::new()
        .set(Project::code, "WEB")
        .set(Project::name, "Again")
        .create(db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let dup_email = User::new()
        .set(User::name, "X")
        .set(User::email, "ada@example.org")
        .create(db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let dup_label = Label::new()
        .set(Label::name, "bug")
        .set(Label::color, "000000")
        .create(db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let bad_fk = Issue::new()
        .set(Issue::project_id, Id::new(999))
        .set(Issue::title, "orphan")
        .set(Issue::state, IssueState::Open)
        .create(db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let blank = Issue::new()
        .set(Issue::project_id, Id::new(1))
        .set(Issue::title, "")
        .set(Issue::state, IssueState::Open)
        .create(db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let long = Issue::new()
        .set(Issue::project_id, Id::new(1))
        .set(Issue::title, "x".repeat(201))
        .set(Issue::state, IssueState::Open)
        .create(db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let missing = Issue::find(Id::new(999), db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    json!({"dup_code": dup_code.err(), "dup_email": dup_email.err(), "dup_label": dup_label.err(), "bad_fk": bad_fk.err(),
           "blank": blank.err(), "long": long.err(), "missing": missing.err()})
}

/// T11 counter maintenance: move an issue between projects, reset, and a rolled-back transaction.
async fn t11(db: &Db) -> Value {
    async fn counts(db: &Db) -> Vec<i64> {
        Project::query()
            .order(Project::id)
            .all(db)
            .await
            .unwrap()
            .iter()
            .map(|p| p.issues_count)
            .collect()
    }
    let start = counts(db).await;
    let nine = Issue::find(Id::new(9), db).await.unwrap();
    nine.change()
        .set(Issue::project_id, Id::new(3))
        .update(db)
        .await
        .unwrap();
    let moved = counts(db).await;
    Project::counters([Id::new(1)])
        .add(Project::issues_count, 10)
        .update(db)
        .await
        .unwrap();
    let skewed = counts(db).await;
    Project::counters([Id::new(1)])
        .reset(Project::issues)
        .update(db)
        .await
        .unwrap();
    let reset = counts(db).await;
    let rolled: Result<()> = db
        .transaction(async |tx| {
            Issue::new()
                .set(Issue::project_id, Id::new(3))
                .set(Issue::title, "temp")
                .set(Issue::state, IssueState::Open)
                .create(tx)
                .await?;
            tx.set_rollback_only();
            Ok(())
        })
        .await;
    let after_rollback = counts(db).await;
    json!({"start": start, "moved": moved, "skewed": skewed, "reset": reset, "rolled_ok": rolled.is_ok(), "after_rollback": after_rollback})
}

/// T12 columns changed by the second migration: rename, wider title, new default, new column.
async fn t12(db: &Db) -> Value {
    let one = Issue::find(Id::new(1), db).await.unwrap();
    let wide = Issue::new()
        .set(Issue::project_id, Id::new(2))
        .set(Issue::title, "w".repeat(150))
        .set(Issue::state, IssueState::Open)
        .create(db)
        .await
        .unwrap();
    json!({"description": one.description, "closed_at": one.closed_at.map(ts), "wide_len": wide.title.len(),
           "default_priority": wide.priority, "seeded_priority": one.priority})
}

/// T13 bulk updates: with and without the updated_at stamp. Order: total by id.
async fn t13(db: &Db) -> Value {
    let a = Issue::filter(Issue::project_id.eq(Id::new(2)) & Issue::state.eq(IssueState::Open))
        .change()
        .set(Issue::priority, Issue::priority + 1)
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let b = Issue::filter(Issue::state.eq(IssueState::InProgress))
        .change()
        .set(Issue::priority, Issue::priority + 10)
        .set(Issue::updated_at, db.now())
        .update_all(db)
        .await
        .unwrap();
    let unfiltered = Issue::query()
        .change()
        .set(Issue::priority, 0)
        .update_all(db)
        .await
        .map_err(|e| format!("{e}"));
    let per_state: Vec<(IssueState, i64, Option<i64>)> = Issue::query()
        .group(Issue::state)
        .order(Issue::state)
        .select((Issue::state, count(), sum(Issue::priority)))
        .all(db)
        .await
        .unwrap();
    json!({"no_touch": a, "touch": b, "unfiltered_is_err": unfiltered.is_err(),
           "per_state": per_state.iter().map(|(s, n, p)| json!([state_name(*s), n, p])).collect::<Vec<_>>()})
}
