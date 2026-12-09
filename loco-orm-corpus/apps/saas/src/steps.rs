//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{types::DbEnum, LikePattern};
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("saas.01", |db| Box::pin(s01(db))),
    ("saas.02", |db| Box::pin(s02(db))),
    ("saas.03", |db| Box::pin(s03(db))),
    ("saas.04", |db| Box::pin(s04(db))),
    ("saas.05", |db| Box::pin(s05(db))),
    ("saas.06", |db| Box::pin(s06(db))),
    ("saas.07", |db| Box::pin(s07(db))),
    ("saas.08", |db| Box::pin(s08(db))),
    ("saas.09", |db| Box::pin(s09(db))),
    ("saas.10", |db| Box::pin(s10(db))),
    ("saas.11", |db| Box::pin(s11(db))),
    ("saas.22", |db| Box::pin(s22(db))),
];

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn status_label(s: AccountStatus) -> &'static str {
    match s {
        AccountStatus::Active => "active",
        AccountStatus::Suspended => "suspended",
        AccountStatus::Cancelled => "cancelled",
    }
}

fn person(u: &User) -> Value {
    json!({"id": u.id.get(), "name": u.name})
}

async fn s01(db: &Db) -> Value {
    let mut out = Vec::new();
    for s in ["acme", "ACME", "defunct", "nope", "globex"] {
        let a = Account::filter(Account::subdomain.eq(s.to_lowercase()))
            .first(db)
            .await
            .unwrap();
        out.push(match a {
            Some(a) => json!({"id": a.id.get(), "name": a.name, "plan": a.plan.as_db(), "status": status_label(a.status)}),
            None => json!({"error": "not_found"}),
        });
    }
    Value::Array(out)
}

async fn s02(db: &Db) -> Value {
    let rows: Vec<(Id<Account>, String, Role)> = Membership::query()
        .join(Membership::account)
        .filter(
            Membership::user_id.eq(Id::new(1))
                & Membership::accepted_at.is_not_null()
                & Account::deleted_at.is_null(),
        )
        .order_by(Account::subdomain)
        .select((Membership::account_id, Account::subdomain, Membership::role))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(id, sub, role)| json!({"account_id": id.get(), "subdomain": sub, "role": role.as_db()}))
            .collect(),
    )
}

async fn s03(db: &Db) -> Value {
    let ps = Project::filter(Project::account_id.eq(Id::new(1)) & Project::archived_at.is_null())
        .with(Project::lead)
        .order_by(Project::position)
        .order_by(Project::id)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        ps.iter()
            .map(|p| {
                json!({"id": p.id.get(), "key": p.pkey, "name": p.name, "issues_count": p.issues_count,
                       "lead": p.lead().map(person)})
            })
            .collect(),
    )
}

async fn s04(db: &Db) -> Value {
    let mut out = Vec::new();
    for id in [5i64, 1, 3] {
        let p = Project::filter(Project::id.eq(Id::new(id)) & Project::account_id.eq(Id::new(1)))
            .first(db)
            .await
            .unwrap();
        out.push(match p {
            Some(p) => json!({"id": p.id.get(), "key": p.pkey}),
            None => json!({"error": "not_found"}),
        });
    }
    Value::Array(out)
}

async fn s05(db: &Db) -> Value {
    let cond = Issue::account_id.eq(Id::new(1))
        & Issue::project_id.eq(Id::new(1))
        & Issue::status.in_list([
            IssueStatus::Open,
            IssueStatus::InProgress,
            IssueStatus::Blocked,
        ]);
    let total = Issue::filter(cond.clone()).count(db).await.unwrap();
    let items = Issue::filter(cond)
        .order_by(Issue::priority)
        .order_by(Issue::created_at.desc())
        .order_by(Issue::id.desc())
        .limit(25)
        .offset(25)
        .all(db)
        .await
        .unwrap();
    json!({"total": total, "page": 2, "per_page": 25, "items": items.iter().map(|i| json!({
        "number": i.number, "title": i.title, "status": i.status.as_db(), "priority": i.priority,
        "assignee_id": i.assignee_id.as_ref().map(|a| *a.get()), "created_at": ts(&i.created_at)})).collect::<Vec<_>>()})
}

async fn s06(db: &Db) -> Value {
    let mut out = Vec::new();
    for q in ["50%_off", "50% ", "OFF"] {
        let issues = Issue::filter(
            Issue::account_id.eq(Id::new(1))
                & Issue::title
                    .ilike(LikePattern::new(format!("%{}%", escape_like(q))).escape('\\')),
        )
        .with(Issue::project)
        .order_by(Issue::id)
        .all(db)
        .await
        .unwrap();
        out.push(Value::Array(
            issues
                .iter()
                .map(|i| json!([i.project().pkey, i.number]))
                .collect(),
        ));
    }
    Value::Array(out)
}

fn escape_like(q: &str) -> String {
    q.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

async fn s07(db: &Db) -> Value {
    let p = Project::filter(Project::account_id.eq(Id::new(1)) & Project::pkey.eq("OPS"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let i = Issue::filter(
        Issue::account_id.eq(Id::new(1)) & Issue::project_id.eq(p.id) & Issue::number.eq(1),
    )
    .with(Issue::reporter)
    .with(Issue::assignee)
    .with(Issue::labels.order_by(Label::id))
    .with(
        Issue::comments
            .order_by(Comment::created_at)
            .order_by(Comment::id)
            .with(Comment::author),
    )
    .first(db)
    .await
    .unwrap()
    .unwrap();
    json!({"id": i.id.get(), "key": p.pkey, "number": i.number, "title": i.title,
        "status": i.status.as_db(), "priority": i.priority, "lock_version": i.lock_version,
        "reporter": person(i.reporter()), "assignee": i.assignee().map(person),
        "labels": i.labels().iter().map(|l| json!({"id": l.id.get(), "name": l.name, "color": l.color})).collect::<Vec<_>>(),
        "comments": i.comments().iter().map(|c| json!({"id": c.id.get(), "body": c.body,
            "created_at": ts(&c.created_at), "author": c.author().map(person)})).collect::<Vec<_>>()})
}

async fn s08(db: &Db) -> Value {
    let rows: Vec<(String, i32, Option<Date>)> = Issue::query()
        .join(Issue::project)
        .filter(
            Issue::account_id.eq(Id::new(1))
                & Issue::assignee_id.eq(Id::new(2))
                & !Issue::status.in_list([IssueStatus::Done, IssueStatus::Wontfix])
                & Project::deleted_at.is_null()
                & Project::archived_at.is_null(),
        )
        .order_by(Issue::due_on.asc().nulls_last())
        .order_by(Issue::id)
        .select((Project::pkey, Issue::number, Issue::due_on))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(k, n, d)| json!({"project_key": k, "number": n, "due_on": d.map(|d| d.to_string())}))
            .collect(),
    )
}

async fn s09(db: &Db) -> Value {
    let rows: Vec<(IssueStatus, i64)> = Issue::filter(Issue::account_id.eq(Id::new(1)))
        .group_by(Issue::status)
        .select((Issue::status, count()))
        .all(db)
        .await
        .unwrap();
    let mut m = serde_json::Map::new();
    for s in ["open", "in_progress", "blocked", "done", "wontfix"] {
        let n = rows
            .iter()
            .find(|(st, _)| st.as_db() == s)
            .map(|(_, n)| *n)
            .unwrap_or(0);
        m.insert(s.to_string(), json!(n));
    }
    Value::Object(m)
}

async fn s10(db: &Db) -> Value {
    let labels = Label::filter(Label::account_id.eq(Id::new(1)))
        .order_by(Label::id)
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    for l in &labels {
        let n =
            Issue::filter(Issue::account_id.eq(Id::new(1)) & Issue::labels.any(Label::id.eq(l.id)))
                .count(db)
                .await
                .unwrap();
        out.push((l.id, l.name.clone(), n));
    }
    out.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.get().cmp(b.0.get())));
    Value::Array(
        out.iter()
            .map(|(id, name, n)| json!({"label_id": id.get(), "name": name, "issues": n}))
            .collect(),
    )
}

async fn s11(db: &Db) -> Value {
    let today: Date = "2025-03-10".parse().unwrap();
    let rows: Vec<(Option<Id<User>>, i64, Option<Date>)> = Issue::filter(
        Issue::account_id.eq(Id::new(1))
            & Issue::due_on.lt(today)
            & Issue::status.in_list([
                IssueStatus::Open,
                IssueStatus::InProgress,
                IssueStatus::Blocked,
            ]),
    )
    .group_by(Issue::assignee_id)
    .having(count().ge(1))
    .select((Issue::assignee_id, count(), min(Issue::due_on)))
    .all(db)
    .await
    .unwrap();
    let mut rows = rows;
    rows.sort_by(|a, b| {
        b.1.cmp(&a.1).then(
            a.0.as_ref()
                .map(|i| *i.get())
                .cmp(&b.0.as_ref().map(|i| *i.get())),
        )
    });
    Value::Array(
        rows.iter()
            .map(|(a, n, d)| json!({"assignee_id": a.as_ref().map(|a| *a.get()), "count": n, "oldest_due_on": d.map(|d| d.to_string())}))
            .collect(),
    )
}

async fn s22(db: &Db) -> Value {
    let a = Id::new(1);
    let live = Project::filter(Project::account_id.eq(a))
        .count(db)
        .await
        .unwrap();
    let all = Project::filter(Project::account_id.eq(a))
        .with_deleted()
        .count(db)
        .await
        .unwrap();
    let only = Project::filter(Project::account_id.eq(a))
        .only_deleted()
        .count(db)
        .await
        .unwrap();
    json!({"live": live, "with_deleted": all, "only_deleted": only})
}
