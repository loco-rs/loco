//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{types::DbEnum, AsDbError, LikePattern, Lockable, Primary, TxOptions};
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
    ("saas.12", |db| Box::pin(s12(db))),
    ("saas.13", |db| Box::pin(s13(db))),
    ("saas.14", |db| Box::pin(s14(db))),
    ("saas.15", |db| Box::pin(s15(db))),
    ("saas.16", |db| Box::pin(s16(db))),
    ("saas.17", |db| Box::pin(s17(db))),
    ("saas.18", |db| Box::pin(s18(db))),
    ("saas.19", |db| Box::pin(s19(db))),
    ("saas.20", |db| Box::pin(s20(db))),
    ("saas.21", |db| Box::pin(s21(db))),
    ("saas.22", |db| Box::pin(s22(db))),
    ("saas.23", |db| Box::pin(s23(db))),
    ("saas.24", |db| Box::pin(s24(db))),
    ("saas.25", |db| Box::pin(s25(db))),
    ("saas.26", |db| Box::pin(s26(db))),
    ("saas.27", |db| Box::pin(s27(db))),
    ("saas.29", |db| Box::pin(s29(db))),
    ("saas.30", |db| Box::pin(s30(db))),
    ("saas.31", |db| Box::pin(s31(db))),
    ("saas.32", |db| Box::pin(s32(db))),
    ("saas.33", |db| Box::pin(s33(db))),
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

fn parse_ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn now() -> Timestamp {
    parse_ts("2025-03-10T15:30:00Z")
}

async fn s12(db: &Db) -> Value {
    let acct = Some(1i64);
    let _ = acct;
    let page1 = AuditEvent::filter(AuditEvent::account_id.eq(1i64))
        .order_by(AuditEvent::created_at.desc())
        .order_by(AuditEvent::id.desc())
        .limit(50)
        .all(db)
        .await
        .unwrap();
    if page1.len() < 50 {
        return json!({"page1": page1.iter().map(|e| e.id.get()).collect::<Vec<_>>(), "cursor": null, "page2": []});
    }
    let last = page1.last().unwrap();
    let cursor = format!("{}|{}", ts(&last.created_at), last.id.get());
    let page2 = AuditEvent::filter(
        AuditEvent::account_id.eq(1i64)
            & (AuditEvent::created_at.lt(last.created_at)
                | (AuditEvent::created_at.eq(last.created_at) & AuditEvent::id.lt(last.id))),
    )
    .order_by(AuditEvent::created_at.desc())
    .order_by(AuditEvent::id.desc())
    .limit(50)
    .all(db)
    .await
    .unwrap();
    json!({"page1": page1.iter().map(|e| e.id.get()).collect::<Vec<_>>(), "cursor": cursor,
           "page2": page2.iter().map(|e| e.id.get()).collect::<Vec<_>>()})
}

async fn s13(db: &Db) -> Value {
    let events = AuditEvent::filter(
        AuditEvent::auditable_type.eq("Issue") & AuditEvent::auditable_id.eq(1i64),
    )
    .order_by(AuditEvent::created_at)
    .order_by(AuditEvent::id)
    .all(db)
    .await
    .unwrap();
    let uids: Vec<Id<User>> = events
        .iter()
        .filter(|e| e.actor_type == "User")
        .filter_map(|e| e.actor_id)
        .map(Id::new)
        .collect();
    let kids: Vec<Id<ApiKey>> = events
        .iter()
        .filter(|e| e.actor_type == "ApiKey")
        .filter_map(|e| e.actor_id)
        .map(Id::new)
        .collect();
    let users = if uids.is_empty() {
        vec![]
    } else {
        User::filter(User::id.in_list(uids)).all(db).await.unwrap()
    };
    let keys = if kids.is_empty() {
        vec![]
    } else {
        ApiKey::filter(ApiKey::id.in_list(kids))
            .all(db)
            .await
            .unwrap()
    };
    Value::Array(
        events
            .iter()
            .map(|e| {
                let actor = match e.actor_type.as_str() {
                    "User" => users.iter().find(|u| Some(*u.id.get()) == e.actor_id).map(|u| u.name.clone()).unwrap_or_default(),
                    "ApiKey" => keys.iter().find(|k| Some(*k.id.get()) == e.actor_id).map(|k| k.name.clone()).unwrap_or_default(),
                    _ => "system".to_string(),
                };
                json!({"id": e.id.get(), "action": e.action, "actor": actor,
                       "audited_changes": e.audited_changes.as_ref().map(|j| j.0.clone()), "created_at": ts(&e.created_at)})
            })
            .collect(),
    )
}

async fn s14(db: &Db) -> Value {
    let rank = case()
        .when(Membership::role.eq(Role::Owner), 0)
        .when(Membership::role.eq(Role::Admin), 1)
        .when(Membership::role.eq(Role::Member), 2)
        .otherwise(3);
    let ms = Membership::filter(Membership::account_id.eq(Id::new(1)))
        .with(Membership::user)
        .order_by(rank)
        .order_by(Membership::user_id)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        ms.iter()
            .map(|m| {
                json!({"user_id": m.user_id.get(), "email": m.user().email, "role": m.role.as_db(),
                            "accepted": m.accepted_at.is_some()})
            })
            .collect(),
    )
}

async fn s15(db: &Db) -> Value {
    let accts = Account::filter(Account::id.in_list((1..=6).map(Id::new)))
        .with_deleted()
        .order_by(Account::id)
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    for a in &accts {
        let used = Membership::filter(
            Membership::account_id.eq(a.id)
                & Membership::accepted_at.is_not_null()
                & Membership::role.ne(Role::Guest),
        )
        .count(db)
        .await
        .unwrap();
        let over = a.seats_limit.map(|l| used > i64::from(l)).unwrap_or(false);
        out.push(json!({"account_id": a.id.get(), "seats_used": used, "seats_limit": a.seats_limit, "over_limit": over}));
    }
    Value::Array(out)
}

async fn s16(db: &Db) -> Value {
    let a = Id::new(1);
    let empty = Issue::filter(Issue::account_id.eq(a) & Issue::id.in_list(Vec::<Id<Issue>>::new()))
        .count(db)
        .await
        .unwrap();
    let one = Issue::filter(Issue::account_id.eq(a) & Issue::id.in_list([Id::new(1)]))
        .count(db)
        .await
        .unwrap();
    let huge =
        Issue::filter(Issue::account_id.eq(a) & Issue::id.in_list((1000..=70999).map(Id::new)))
            .count(db)
            .await
            .unwrap();
    json!({"empty": empty, "one": one, "huge": huge})
}

async fn s17(db: &Db) -> Value {
    let mut out = Vec::new();
    for d in ['1', '2', '3', '4', '8', '0'] {
        let digest: String = std::iter::repeat(d).take(64).collect();
        let k = ApiKey::filter(ApiKey::token_digest.eq(digest))
            .first(db)
            .await
            .unwrap();
        let ok = match k {
            Some(k)
                if k.revoked_at.is_none() && k.expires_at.map(|e| e > now()).unwrap_or(true) =>
            {
                let acct = Account::find(k.account_id, db).await.ok();
                match acct {
                    Some(a) if a.status == AccountStatus::Active => Some((k, a)),
                    _ => None,
                }
            }
            _ => None,
        };
        out.push(match ok {
            Some((k, a)) => {
                let mut sc: Vec<String> = k
                    .scopes
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                sc.sort();
                json!({"account_id": a.id.get(), "key_id": k.id.get(), "scopes": sc})
            }
            None => json!({"error": "forbidden"}),
        });
    }
    Value::Array(out)
}

async fn s18(db: &Db) -> Value {
    let today: Date = "2025-03-10".parse().unwrap();
    let mut out = Vec::new();
    for aid in [1i64, 3] {
        let a = Id::<Account>::new(aid);
        let overdue = Issue::filter(
            Issue::account_id.eq(a)
                & Issue::due_on.lt(today)
                & Issue::status.in_list([
                    IssueStatus::Open,
                    IssueStatus::InProgress,
                    IssueStatus::Blocked,
                ]),
        )
        .exists(db)
        .await
        .unwrap();
        let urgent = Issue::filter(
            Issue::account_id.eq(a) & Issue::assignee_id.is_null() & Issue::priority.eq(0i16),
        )
        .exists(db)
        .await
        .unwrap();
        out.push(
            json!({"account_id": aid, "has_overdue": overdue, "has_unassigned_urgent": urgent}),
        );
    }
    Value::Array(out)
}

async fn s19(db: &Db) -> Value {
    let (r, a): (i64, i64) = Issue::filter(Issue::account_id.eq(Id::new(1)))
        .select((
            count_distinct(Issue::reporter_id),
            count_distinct(Issue::assignee_id),
        ))
        .one(db)
        .await
        .unwrap();
    json!({"reporters": r, "assignees": a})
}

async fn s20(db: &Db) -> Value {
    let from = parse_ts("2025-02-24T00:00:00Z");
    let to = parse_ts("2025-03-10T00:00:00Z");
    // `date()` has no typed form yet (deferred: date-functions); this step is dialect-specific.
    let rows: Vec<(String, i64, f64)> = loco_orm::raw::query(
        "SELECT date(closed_at), COUNT(*), COALESCE(SUM(estimate_points), 0) FROM issues \
         WHERE account_id = 1 AND deleted_at IS NULL AND closed_at >= ? AND closed_at < ? \
         GROUP BY date(closed_at) ORDER BY date(closed_at)",
    )
    .bind(from)
    .bind(to)
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.iter()
            .map(|(d, n, p)| json!({"day": d, "issues": n, "points": format!("{:.1}", p)}))
            .collect(),
    )
}

async fn s21(db: &Db) -> Value {
    let from = parse_ts("2025-03-09T05:00:00Z");
    let to = parse_ts("2025-03-10T04:00:00Z");
    let ids = Issue::filter(
        Issue::account_id.eq(Id::new(1)) & Issue::created_at.ge(from) & Issue::created_at.lt(to),
    )
    .order_by(Issue::id)
    .all(db)
    .await
    .unwrap();
    json!({"from": ts(&from), "to": ts(&to), "issue_ids": ids.iter().map(|i| i.id.get()).collect::<Vec<_>>()})
}

// ---------------------------------------------------------------- writes

/// A step's error: a database error, or an application abort with its label.
#[derive(Debug)]
enum E {
    Db(Error),
    Abort(&'static str),
}

impl From<Error> for E {
    fn from(e: Error) -> Self {
        Self::Db(e)
    }
}

impl AsDbError for E {
    fn as_db_error(&self) -> Option<&Error> {
        match self {
            Self::Db(e) => Some(e),
            Self::Abort(_) => None,
        }
    }
}

/// An executor a write step can run on: a transaction or a savepoint.
trait Tx: Executor + Primary + Lockable {}
impl<T: Executor + Primary + Lockable> Tx for T {}

impl E {
    fn label(&self) -> &'static str {
        match self {
            Self::Db(e) => e.label(),
            Self::Abort(l) => l,
        }
    }
}

fn err_value(e: &E) -> Value {
    json!({"error": e.label()})
}

fn imm() -> TxOptions {
    TxOptions::new().immediate()
}

#[allow(clippy::too_many_arguments)]
async fn audit(
    tx: &impl Tx,
    account_id: Option<i64>,
    actor: (&str, Option<i64>),
    action: &str,
    subject: (&str, i64),
    changes: Option<Value>,
) -> Result<AuditEvent, Error> {
    AuditEvent::new()
        .account_id(account_id)
        .actor_type(actor.0.to_string())
        .actor_id(actor.1)
        .action(action.to_string())
        .auditable_type(Some(subject.0.to_string()))
        .auditable_id(Some(subject.1))
        .audited_changes(changes.map(Json))
        .create(tx)
        .await
}

/// The saas.23 procedure: lock the project, take its number, insert the issue, bump the
/// counters. Returns the issue and the project as updated.
async fn create_issue(
    tx: &impl Tx,
    project_id: i64,
    reporter_id: i64,
    title: &str,
    priority: i16,
) -> Result<(Issue, Project), E> {
    let project = Project::filter(Project::id.eq(Id::new(project_id)))
        .for_update()
        .one(tx)
        .await?;
    let number = project.next_issue_number;
    let next = i64::from(number) + 1;
    let next = i32::try_from(next).map_err(|_| E::Abort("out_of_range"))?;
    let issue = Issue::new()
        .account_id(project.account_id)
        .project_id(project.id)
        .number(number)
        .title(title.to_string())
        .priority(priority)
        .status(IssueStatus::Open)
        .reporter_id(Id::new(reporter_id))
        .create(tx)
        .await?;
    let issues_count = project.issues_count + 1;
    let project = project
        .change()
        .next_issue_number(next)
        .issues_count(issues_count)
        .update(tx)
        .await?;
    Ok((issue, project))
}

async fn create_issue_audited(
    db: &Db,
    project_id: i64,
    user: i64,
    title: &str,
    priority: i16,
) -> Result<Value, E> {
    db.transaction_with(imm(), async |tx| {
        let (issue, project) = create_issue(tx, project_id, user, title, priority).await?;
        audit(
            tx,
            Some(*issue.account_id.get()),
            ("User", Some(user)),
            "issue.created",
            ("Issue", *issue.id.get()),
            Some(json!({"priority": [null, priority], "status": [null, "open"], "title": [null, title]})),
        )
        .await?;
        Ok::<_, E>(json!({
            "id": issue.id.get(),
            "number": issue.number,
            "project_issues_count": project.issues_count,
            "project_next_issue_number": project.next_issue_number,
        }))
    })
    .await
}

async fn s23(db: &Db) -> Value {
    match create_issue_audited(db, 1, 1, "Fix login redirect", 1).await {
        Ok(v) => v,
        Err(e) => err_value(&e),
    }
}

async fn s24(db: &Db) -> Value {
    match create_issue_audited(db, 8, 9, "One too many", 2).await {
        Ok(v) => v,
        Err(e) => err_value(&e),
    }
}

async fn s25(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let issue = Issue::find(Id::new(1), tx).await?;
            let closed = issue
                .change()
                .status(IssueStatus::Done)
                .closed_at(Some(now()))
                .update(tx)
                .await?;
            audit(
                tx,
                Some(*closed.account_id.get()),
                ("User", Some(2)),
                "issue.updated",
                ("Issue", 1),
                Some(json!({"closed_at": [null, ts(&now())], "status": ["open", "done"]})),
            )
            .await?;
            Ok::<_, E>(json!({
                "status": closed.status.as_db(),
                "closed_at": closed.closed_at.as_ref().map(ts),
                "lock_version": closed.lock_version,
                "updated_at": ts(&closed.updated_at),
            }))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s26(db: &Db) -> Value {
    let r: Result<Value, E> = async {
        let issue = Issue::find(Id::new(1), db).await?;
        let changed = issue.title != "Login fails with SSO" || issue.status != IssueStatus::Open;
        issue
            .change()
            .title("Login fails with SSO".to_string())
            .status(IssueStatus::Open)
            .update(db)
            .await?;
        let back = Issue::find(Id::new(1), db).await?;
        Ok(json!({"changed": changed, "lock_version": back.lock_version, "updated_at": ts(&back.updated_at)}))
    }
    .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s27(db: &Db) -> Value {
    let a = Issue::find(Id::new(3), db).await.unwrap();
    let b = Issue::find(Id::new(3), db).await.unwrap();
    let one = |r: Result<Issue, Error>| match r {
        Ok(i) => json!({"lock_version": i.lock_version}),
        Err(e) => json!({"error": e.label()}),
    };
    let first = one(a
        .change()
        .title("Write runbook v2".to_string())
        .update(db)
        .await);
    let second = one(b.change().priority(0).update(db).await);
    json!({"first": first, "second": second})
}

async fn s29(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let project = Project::find(Id::new(2), tx).await?;
            let account = *project.account_id.get();
            let n = Issue::filter(Issue::project_id.eq(Id::new(2)))
                .change()
                .deleted_at(Some(now()))
                .update_all(tx)
                .await?;
            project
                .change()
                .deleted_at(Some(now()))
                .issues_count(0)
                .update(tx)
                .await?;
            audit(
                tx,
                Some(account),
                ("User", Some(1)),
                "project.deleted",
                ("Project", 2),
                Some(json!({"deleted_at": [null, ts(&now())]})),
            )
            .await?;
            Ok::<_, E>(json!({"issues_soft_deleted": n}))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s30(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let p = Project::query()
                .with_deleted()
                .filter(Project::id.eq(Id::new(3)))
                .one(tx)
                .await?;
            p.change().deleted_at(None).update(tx).await?;
            Ok::<_, E>(json!({"restored": true}))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s31(db: &Db) -> Value {
    let r: Result<Value, E> = async {
        let open: Vec<Id<Issue>> =
            Issue::filter(Issue::project_id.eq(Id::new(1)) & Issue::status.eq(IssueStatus::Open))
                .order_by(Issue::id)
                .select(Issue::id)
                .all(db)
                .await?;
        let have: Vec<Id<Issue>> = IssueLabel::filter(
            IssueLabel::label_id.eq(Id::new(2)) & IssueLabel::issue_id.in_list(open.clone()),
        )
        .select(IssueLabel::issue_id)
        .all(db)
        .await?;
        let rows: Vec<_> = open
            .into_iter()
            .filter(|i| !have.contains(i))
            .map(|i| IssueLabel::new().issue_id(i).label_id(Id::new(2)))
            .collect();
        let n = rows.len();
        if n > 0 {
            IssueLabel::insert_many(rows).run(db).await?;
        }
        Ok(json!({"inserted": n}))
    }
    .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s32(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let m = Membership::find(Id::new(2), tx).await?;
            m.change().deleted_at(Some(now())).update(tx).await?;
            let unassigned =
                Issue::filter(Issue::account_id.eq(Id::new(1)) & Issue::assignee_id.eq(Id::new(2)))
                    .change()
                    .assignee_id(None)
                    .bump_lock_version()
                    .update_all(tx)
                    .await?;
            let unled = Project::filter(
                Project::account_id.eq(Id::new(1)) & Project::lead_id.eq(Id::new(2)),
            )
            .change()
            .lead_id(None)
            .update_all(tx)
            .await?;
            audit(
                tx,
                Some(1),
                ("User", Some(1)),
                "membership.removed",
                ("Membership", 2),
                None,
            )
            .await?;
            Ok::<_, E>(json!({"unassigned": unassigned, "projects_unled": unled}))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s33(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let others = Membership::filter(
                Membership::account_id.eq(Id::new(3))
                    & Membership::role.eq(Role::Owner)
                    & Membership::accepted_at.is_not_null()
                    & Membership::id.ne(Id::new(8)),
            )
            .count(tx)
            .await?;
            if others == 0 {
                return Err(E::Abort("forbidden"));
            }
            Ok::<_, E>(json!({"removed": true}))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}
