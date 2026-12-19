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
    ("saas.28", |db| Box::pin(s28(db))),
    ("saas.29", |db| Box::pin(s29(db))),
    ("saas.30", |db| Box::pin(s30(db))),
    ("saas.31", |db| Box::pin(s31(db))),
    ("saas.32", |db| Box::pin(s32(db))),
    ("saas.33", |db| Box::pin(s33(db))),
    ("saas.34", |db| Box::pin(s34(db))),
    ("saas.35", |db| Box::pin(s35(db))),
    ("saas.36", |db| Box::pin(s36(db))),
    ("saas.37", |db| Box::pin(s37(db))),
    ("saas.38", |db| Box::pin(s38(db))),
    ("saas.39", |db| Box::pin(s39(db))),
    ("saas.40", |db| Box::pin(s40(db))),
    ("saas.41", |db| Box::pin(s41(db))),
    ("saas.42", |db| Box::pin(s42(db))),
    ("saas.43", |db| Box::pin(s43(db))),
    ("saas.44", |db| Box::pin(s44(db))),
    ("saas.45", |db| Box::pin(s45(db))),
    ("saas.46", |db| Box::pin(s46(db))),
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

async fn s01(_db: &Db) -> Value {
    let mut out = Vec::new();
    for s in ["acme", "ACME", "defunct", "nope", "globex"] {
        let a = Account::filter(Account::subdomain.eq(s.to_lowercase()))
            .first()
            .await
            .unwrap();
        out.push(match a {
            Some(a) => json!({"id": a.id.get(), "name": a.name, "plan": a.plan.as_db(), "status": status_label(a.status)}),
            None => json!({"error": "not_found"}),
        });
    }
    Value::Array(out)
}

async fn s02(_db: &Db) -> Value {
    let rows: Vec<(Id<Account>, String, Role)> = Membership::query()
        .joins(Membership::account)
        .filter(
            Membership::user_id.eq(Id::new(1))
                & Membership::accepted_at.is_not_null()
                & Account::deleted_at.is_null(),
        )
        .order(Account::subdomain)
        .select((Membership::account_id, Account::subdomain, Membership::role))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(id, sub, role)| json!({"account_id": id.get(), "subdomain": sub, "role": role.as_db()}))
            .collect(),
    )
}

async fn s03(_db: &Db) -> Value {
    let ps = Project::filter(Project::account_id.eq(Id::new(1)) & Project::archived_at.is_null())
        .includes(Project::lead)
        .order(Project::position)
        .order(Project::id)
        .all()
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

async fn s04(_db: &Db) -> Value {
    let mut out = Vec::new();
    for id in [5i64, 1, 3] {
        let p = Project::filter(Project::id.eq(Id::new(id)) & Project::account_id.eq(Id::new(1)))
            .first()
            .await
            .unwrap();
        out.push(match p {
            Some(p) => json!({"id": p.id.get(), "key": p.pkey}),
            None => json!({"error": "not_found"}),
        });
    }
    Value::Array(out)
}

async fn s05(_db: &Db) -> Value {
    let cond = Issue::account_id.eq(Id::new(1))
        & Issue::project_id.eq(Id::new(1))
        & Issue::status.in_list([
            IssueStatus::Open,
            IssueStatus::InProgress,
            IssueStatus::Blocked,
        ]);
    let total = Issue::filter(cond.clone()).count().await.unwrap();
    let items = Issue::filter(cond)
        .order(Issue::priority)
        .order(Issue::created_at.desc())
        .order(Issue::id.desc())
        .limit(25)
        .offset(25)
        .all()
        .await
        .unwrap();
    json!({"total": total, "page": 2, "per_page": 25, "items": items.iter().map(|i| json!({
        "number": i.number, "title": i.title, "status": i.status.as_db(), "priority": i.priority,
        "assignee_id": i.assignee_id.as_ref().map(|a| *a.get()), "created_at": ts(&i.created_at)})).collect::<Vec<_>>()})
}

async fn s06(_db: &Db) -> Value {
    let mut out = Vec::new();
    for q in ["50%_off", "50% ", "OFF"] {
        let issues = Issue::filter(
            Issue::account_id.eq(Id::new(1))
                & Issue::title
                    .ilike(LikePattern::new(format!("%{}%", escape_like(q))).escape('\\')),
        )
        .includes(Issue::project)
        .order(Issue::id)
        .all()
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

async fn s07(_db: &Db) -> Value {
    let p = Project::filter(Project::account_id.eq(Id::new(1)) & Project::pkey.eq("OPS"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let i = Issue::filter(
        Issue::account_id.eq(Id::new(1)) & Issue::project_id.eq(p.id) & Issue::number.eq(1),
    )
    .includes(Issue::reporter)
    .includes(Issue::assignee)
    .includes(Issue::labels.order(Label::id))
    .includes(
        Issue::comments
            .order(Comment::created_at)
            .order(Comment::id)
            .includes(Comment::author),
    )
    .first()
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

async fn s08(_db: &Db) -> Value {
    let rows: Vec<(String, i32, Option<Date>)> = Issue::query()
        .joins(Issue::project)
        .filter(
            Issue::account_id.eq(Id::new(1))
                & Issue::assignee_id.eq(Id::new(2))
                & !Issue::status.in_list([IssueStatus::Done, IssueStatus::Wontfix])
                & Project::deleted_at.is_null()
                & Project::archived_at.is_null(),
        )
        .order(Issue::due_on.asc().nulls_last())
        .order(Issue::id)
        .select((Project::pkey, Issue::number, Issue::due_on))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(k, n, d)| json!({"project_key": k, "number": n, "due_on": d.map(|d| d.to_string())}))
            .collect(),
    )
}

async fn s09(_db: &Db) -> Value {
    let rows: Vec<(IssueStatus, i64)> = Issue::filter(Issue::account_id.eq(Id::new(1)))
        .group(Issue::status)
        .select((Issue::status, count()))
        .all()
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

async fn s10(_db: &Db) -> Value {
    let labels = Label::filter(Label::account_id.eq(Id::new(1)))
        .order(Label::id)
        .all()
        .await
        .unwrap();
    let mut out = Vec::new();
    for l in &labels {
        let n =
            Issue::filter(Issue::account_id.eq(Id::new(1)) & Issue::labels.any(Label::id.eq(l.id)))
                .count()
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

async fn s11(_db: &Db) -> Value {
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
    .group(Issue::assignee_id)
    .having(count().ge(1))
    .select((Issue::assignee_id, count(), min(Issue::due_on)))
    .all()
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

async fn s22(_db: &Db) -> Value {
    let a = Id::new(1);
    let live = Project::filter(Project::account_id.eq(a))
        .count()
        .await
        .unwrap();
    let all = Project::filter(Project::account_id.eq(a))
        .with_deleted()
        .count()
        .await
        .unwrap();
    let only = Project::filter(Project::account_id.eq(a))
        .only_deleted()
        .count()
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

async fn s12(_db: &Db) -> Value {
    let acct = Some(1i64);
    let _ = acct;
    let page1 = AuditEvent::filter(AuditEvent::account_id.eq(1i64))
        .order(AuditEvent::created_at.desc())
        .order(AuditEvent::id.desc())
        .limit(50)
        .all()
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
    .order(AuditEvent::created_at.desc())
    .order(AuditEvent::id.desc())
    .limit(50)
    .all()
    .await
    .unwrap();
    json!({"page1": page1.iter().map(|e| e.id.get()).collect::<Vec<_>>(), "cursor": cursor,
           "page2": page2.iter().map(|e| e.id.get()).collect::<Vec<_>>()})
}

async fn s13(_db: &Db) -> Value {
    let events = AuditEvent::filter(
        AuditEvent::auditable_type.eq("Issue") & AuditEvent::auditable_id.eq(1i64),
    )
    .order(AuditEvent::created_at)
    .order(AuditEvent::id)
    .all()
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
        User::filter(User::id.in_list(uids)).all().await.unwrap()
    };
    let keys = if kids.is_empty() {
        vec![]
    } else {
        ApiKey::filter(ApiKey::id.in_list(kids))
            .all()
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

async fn s14(_db: &Db) -> Value {
    let rank = case()
        .when(Membership::role.eq(Role::Owner), 0)
        .when(Membership::role.eq(Role::Admin), 1)
        .when(Membership::role.eq(Role::Member), 2)
        .otherwise(3);
    let ms = Membership::filter(Membership::account_id.eq(Id::new(1)))
        .includes(Membership::user)
        .order(rank)
        .order(Membership::user_id)
        .all()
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

async fn s15(_db: &Db) -> Value {
    let accts = Account::filter(Account::id.in_list((1..=6).map(Id::new)))
        .with_deleted()
        .order(Account::id)
        .all()
        .await
        .unwrap();
    let mut out = Vec::new();
    for a in &accts {
        let used = Membership::filter(
            Membership::account_id.eq(a.id)
                & Membership::accepted_at.is_not_null()
                & Membership::role.ne(Role::Guest),
        )
        .count()
        .await
        .unwrap();
        let over = a.seats_limit.map(|l| used > i64::from(l)).unwrap_or(false);
        out.push(json!({"account_id": a.id.get(), "seats_used": used, "seats_limit": a.seats_limit, "over_limit": over}));
    }
    Value::Array(out)
}

async fn s16(_db: &Db) -> Value {
    let a = Id::new(1);
    let empty = Issue::filter(Issue::account_id.eq(a) & Issue::id.in_list(Vec::<Id<Issue>>::new()))
        .count()
        .await
        .unwrap();
    let one = Issue::filter(Issue::account_id.eq(a) & Issue::id.in_list([Id::new(1)]))
        .count()
        .await
        .unwrap();
    let huge =
        Issue::filter(Issue::account_id.eq(a) & Issue::id.in_list((1000..=70999).map(Id::new)))
            .count()
            .await
            .unwrap();
    json!({"empty": empty, "one": one, "huge": huge})
}

async fn s17(_db: &Db) -> Value {
    let mut out = Vec::new();
    for d in ['1', '2', '3', '4', '8', '0'] {
        let digest: String = std::iter::repeat_n(d, 64).collect();
        let k = ApiKey::filter(ApiKey::token_digest.eq(digest))
            .first()
            .await
            .unwrap();
        let ok = match k {
            Some(k)
                if k.revoked_at.is_none() && k.expires_at.map(|e| e > now()).unwrap_or(true) =>
            {
                let acct = Account::find(k.account_id).await.ok();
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

async fn s18(_db: &Db) -> Value {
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
        .exists()
        .await
        .unwrap();
        let urgent = Issue::filter(
            Issue::account_id.eq(a) & Issue::assignee_id.is_null() & Issue::priority.eq(0i16),
        )
        .exists()
        .await
        .unwrap();
        out.push(
            json!({"account_id": aid, "has_overdue": overdue, "has_unassigned_urgent": urgent}),
        );
    }
    Value::Array(out)
}

async fn s19(_db: &Db) -> Value {
    let (r, a): (i64, i64) = Issue::filter(Issue::account_id.eq(Id::new(1)))
        .select((
            count_distinct(Issue::reporter_id),
            count_distinct(Issue::assignee_id),
        ))
        .one()
        .await
        .unwrap();
    json!({"reporters": r, "assignees": a})
}

async fn s20(_db: &Db) -> Value {
    let from = parse_ts("2025-02-24T00:00:00Z");
    let to = parse_ts("2025-03-10T00:00:00Z");
    let rows = Issue::filter(
        Issue::account_id.eq(Id::new(1))
            & Issue::deleted_at.is_null()
            & Issue::closed_at.ge(from)
            & Issue::closed_at.lt(to),
    )
    .group(date(Issue::closed_at))
    .select((
        date(Issue::closed_at),
        count(),
        coalesce(sum(Issue::estimate_points), Decimal::from(0)),
    ))
    .order(date(Issue::closed_at))
    .all()
    .await
    .unwrap();
    Value::Array(
        rows.iter()
            .map(|(d, n, p)| json!({"day": d.map(|d| d.to_string()), "issues": n, "points": format!("{:.1}", p)}))
            .collect(),
    )
}

async fn s21(_db: &Db) -> Value {
    let from = parse_ts("2025-03-09T05:00:00Z");
    let to = parse_ts("2025-03-10T04:00:00Z");
    let ids = Issue::filter(
        Issue::account_id.eq(Id::new(1)) & Issue::created_at.ge(from) & Issue::created_at.lt(to),
    )
    .order(Issue::id)
    .all()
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
        .set(AuditEvent::account_id, account_id)
        .set(AuditEvent::actor_type, actor.0.to_string())
        .set(AuditEvent::actor_id, actor.1)
        .set(AuditEvent::action, action.to_string())
        .set(AuditEvent::auditable_type, Some(subject.0.to_string()))
        .set(AuditEvent::auditable_id, Some(subject.1))
        .set(AuditEvent::audited_changes, changes.map(Json))
        .create()
        .on(tx)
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
        .lock()
        .one()
        .await?;
    let number = project.next_issue_number;
    let next = i64::from(number) + 1;
    let next = i32::try_from(next).map_err(|_| E::Abort("out_of_range"))?;
    let issue = Issue::new()
        .set(Issue::account_id, project.account_id)
        .set(Issue::project_id, project.id)
        .set(Issue::number, number)
        .set(Issue::title, title.to_string())
        .set(Issue::priority, priority)
        .set(Issue::status, IssueStatus::Open)
        .set(Issue::reporter_id, Id::new(reporter_id))
        .create()
        .on(tx)
        .await?;
    let issues_count = project.issues_count + 1;
    let project = project
        .change()
        .set(Project::next_issue_number, next)
        .set(Project::issues_count, issues_count)
        .update()
        .on(tx)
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
            let issue = Issue::find(Id::new(1)).on(tx).await?;
            let closed = issue
                .change()
                .set(Issue::status, IssueStatus::Done)
                .set(Issue::closed_at, Some(now()))
                .update()
                .on(tx)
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

async fn s26(_db: &Db) -> Value {
    let r: Result<Value, E> = async {
        let issue = Issue::find(Id::new(1)).await?;
        let changed = issue.title != "Login fails with SSO" || issue.status != IssueStatus::Open;
        issue
            .change()
            .set(Issue::title, "Login fails with SSO".to_string())
            .set(Issue::status, IssueStatus::Open)
            .update()
            .await?;
        let back = Issue::find(Id::new(1)).await?;
        Ok(json!({"changed": changed, "lock_version": back.lock_version, "updated_at": ts(&back.updated_at)}))
    }
    .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s27(_db: &Db) -> Value {
    let a = Issue::find(Id::new(3)).await.unwrap();
    let b = Issue::find(Id::new(3)).await.unwrap();
    let one = |r: Result<Issue, Error>| match r {
        Ok(i) => json!({"lock_version": i.lock_version}),
        Err(e) => json!({"error": e.label()}),
    };
    let first = one(a
        .change()
        .set(Issue::title, "Write runbook v2".to_string())
        .update()
        .await);
    let second = one(b.change().set(Issue::priority, 0).update().await);
    json!({"first": first, "second": second})
}

async fn s29(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let project = Project::find(Id::new(2)).on(tx).await?;
            let account = *project.account_id.get();
            let n = Issue::filter(Issue::project_id.eq(Id::new(2)))
                .change()
                .set(Issue::deleted_at, Some(now()))
                .set(Issue::updated_at, now())
                .update_all()
                .on(tx)
                .await?;
            project
                .change()
                .set(Project::deleted_at, Some(now()))
                .set(Project::issues_count, 0)
                .update()
                .on(tx)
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
                .sole()
                .on(tx)
                .await?;
            p.change()
                .set(Project::deleted_at, None)
                .update()
                .on(tx)
                .await?;
            Ok::<_, E>(json!({"restored": true}))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s31(_db: &Db) -> Value {
    let r: Result<Value, E> = async {
        let open: Vec<Id<Issue>> =
            Issue::filter(Issue::project_id.eq(Id::new(1)) & Issue::status.eq(IssueStatus::Open))
                .order(Issue::id)
                .select(Issue::id)
                .all()
                .await?;
        let have: Vec<Id<Issue>> = IssueLabel::filter(
            IssueLabel::label_id.eq(Id::new(2)) & IssueLabel::issue_id.in_list(open.clone()),
        )
        .select(IssueLabel::issue_id)
        .all()
        .await?;
        let rows: Vec<_> = open
            .into_iter()
            .filter(|i| !have.contains(i))
            .map(|i| {
                IssueLabel::new()
                    .set(IssueLabel::issue_id, i)
                    .set(IssueLabel::label_id, Id::new(2))
            })
            .collect();
        let n = rows.len();
        if n > 0 {
            IssueLabel::insert_all(rows).run().await?;
        }
        Ok(json!({"inserted": n}))
    }
    .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s32(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let m = Membership::find(Id::new(2)).on(tx).await?;
            m.change()
                .set(Membership::deleted_at, Some(now()))
                .update()
                .on(tx)
                .await?;
            let unassigned =
                Issue::filter(Issue::account_id.eq(Id::new(1)) & Issue::assignee_id.eq(Id::new(2)))
                    .change()
                    .set(Issue::assignee_id, None)
                    .set(Issue::updated_at, now())
                    .bump_lock_version()
                    .set(Issue::updated_at, now())
                    .update_all()
                    .on(tx)
                    .await?;
            let unled = Project::filter(
                Project::account_id.eq(Id::new(1)) & Project::lead_id.eq(Id::new(2)),
            )
            .change()
            .set(Project::lead_id, None)
            .set(Project::updated_at, now())
            .update_all()
            .on(tx)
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
            .count()
            .on(tx)
            .await?;
            if others == 0 {
                return Err(E::Abort("forbidden"));
            }
            Ok::<_, E>(json!({"removed": true}))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}

// ------------------------------------------------------------------ batch 2

async fn retry<T, F, Fut>(mut f: F) -> Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let mut tries = 0;
    loop {
        match f().await {
            Err(e)
                if tries < 3
                    && matches!(
                        e.label(),
                        "deadlock" | "serialization_failure" | "lock_timeout" | "statement_timeout"
                    ) =>
            {
                tries += 1;
            }
            r => return r,
        }
    }
}

/// Run `f(0..n)` as `n` tasks released together by a barrier, each retried on contention.
/// Tasks share one thread (`LocalSet`); the database work still overlaps on the pool.
async fn concurrently<T, F, Fut>(n: usize, f: F) -> Vec<Result<T, E>>
where
    T: 'static,
    F: Fn(usize) -> Fut + Clone + 'static,
    Fut: Future<Output = Result<T, E>> + 'static,
{
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async move {
            let barrier = std::rc::Rc::new(tokio::sync::Barrier::new(n));
            let handles: Vec<_> = (0..n)
                .map(|k| {
                    let b = barrier.clone();
                    let f = f.clone();
                    tokio::task::spawn_local(async move {
                        b.wait().await;
                        retry(|| f(k)).await
                    })
                })
                .collect();
            let mut out = Vec::new();
            for h in handles {
                out.push(h.await.expect("task"));
            }
            out
        })
        .await
}

async fn s28(db: &Db) -> Value {
    let db = db.clone();
    let results = concurrently(8, move |k| {
        let db = db.clone();
        async move { create_issue_audited(&db, 2, 1, &format!("Concurrent {k}"), 2).await }
    })
    .await;
    let mut numbers = Vec::new();
    for r in results {
        match r {
            Ok(v) => numbers.push(v["number"].as_i64().unwrap()),
            Err(e) => return err_value(&e),
        }
    }
    numbers.sort_unstable();
    json!({"created": numbers.len(), "numbers": numbers})
}

fn role_of(s: &str) -> Role {
    match s {
        "owner" => Role::Owner,
        "admin" => Role::Admin,
        "guest" => Role::Guest,
        _ => Role::Member,
    }
}

/// The saas.34 procedure for one invitation token, in its own transaction.
async fn accept(db: &Db, token: &str) -> Result<Value, E> {
    db.transaction_with(imm(), async |tx| {
        let inv = Invitation::filter(Invitation::token.eq(token.to_string()))
            .first()
            .on(tx)
            .await?
            .ok_or(E::Abort("not_found"))?;
        if inv.accepted_at.is_some() || inv.expires_at <= now() {
            return Err(E::Abort("validation"));
        }
        let n = Invitation::filter(Invitation::id.eq(inv.id) & Invitation::accepted_at.is_null())
            .change()
            .set(Invitation::accepted_at, Some(now()))
            .set(Invitation::updated_at, now())
            .update_all()
            .on(tx)
            .await?;
        if n == 0 {
            return Err(E::Abort("validation"));
        }
        let found = User::filter(lower(User::email).eq(inv.email.to_lowercase()))
            .order(User::id)
            .first()
            .on(tx)
            .await?;
        let created = found.is_none();
        let user = match found {
            Some(u) => u,
            None => {
                User::new()
                    .set(User::email, inv.email.clone())
                    .set(
                        User::name,
                        inv.email.split('@').next().unwrap_or("").to_string(),
                    )
                    .set(User::time_zone, "Etc/UTC".to_string())
                    .set(User::sign_in_count, 0)
                    .create()
                    .on(tx)
                    .await?
            }
        };
        let m = Membership::new()
            .set(Membership::account_id, inv.account_id)
            .set(Membership::user_id, user.id)
            .set(Membership::role, role_of(&inv.role))
            .set(Membership::invited_by_id, Some(inv.invited_by_id))
            .set(Membership::accepted_at, Some(now()))
            .create()
            .on(tx)
            .await?;
        audit(
            tx,
            Some(*inv.account_id.get()),
            ("User", Some(*inv.invited_by_id.get())),
            "membership.created",
            ("Membership", *m.id.get()),
            None,
        )
        .await?;
        Ok::<_, E>(
            json!({"user_id": user.id.get(), "membership_id": m.id.get(), "created_user": created}),
        )
    })
    .await
}

async fn s34(db: &Db) -> Value {
    let mut out = Vec::new();
    for t in ["a", "d"] {
        out.push(match accept(db, &t.repeat(32)).await {
            Ok(v) => v,
            Err(e) => err_value(&e),
        });
    }
    Value::Array(out)
}

async fn s35(db: &Db) -> Value {
    match accept(db, &"b".repeat(32)).await {
        Ok(v) => v,
        Err(e) => err_value(&e),
    }
}

async fn s36(db: &Db) -> Value {
    let db = db.clone();
    let results = concurrently(2, move |_| {
        let db = db.clone();
        async move { accept(&db, &"c".repeat(32)).await }
    })
    .await;
    let mut ok = 0;
    let mut failed: Vec<&'static str> = Vec::new();
    for r in results {
        match r {
            Ok(_) => ok += 1,
            Err(e) => failed.push(e.label()),
        }
    }
    failed.sort_unstable();
    json!({"succeeded": ok, "failed": failed.len(), "failed_errors": failed})
}

async fn s37(db: &Db) -> Value {
    let cutoff = parse_ts("2024-12-10T15:30:00Z");
    let r = db
        .transaction_with(imm(), async |tx| {
            let ids: Vec<Id<ApiKey>> = ApiKey::filter(
                ApiKey::account_id.eq(Id::new(2))
                    & ApiKey::revoked_at.is_null()
                    & (ApiKey::last_used_at.lt(cutoff)
                        | (ApiKey::last_used_at.is_null() & ApiKey::created_at.lt(cutoff))),
            )
            .order(ApiKey::id)
            .select(ApiKey::id)
            .all()
            .on(tx)
            .await?;
            if !ids.is_empty() {
                ApiKey::filter(ApiKey::id.in_list(ids.clone()))
                    .change()
                    .set(ApiKey::revoked_at, Some(now()))
                    .set(ApiKey::updated_at, now())
                    .update_all()
                    .on(tx)
                    .await?;
                let rows: Vec<_> = ids
                    .iter()
                    .map(|id| {
                        AuditEvent::new()
                            .set(AuditEvent::account_id, Some(2))
                            .set(AuditEvent::actor_type, "System".to_string())
                            .set(AuditEvent::actor_id, None)
                            .set(AuditEvent::action, "api_key.revoked".to_string())
                            .set(AuditEvent::auditable_type, Some("ApiKey".to_string()))
                            .set(AuditEvent::auditable_id, Some(*id.get()))
                            .set(AuditEvent::audited_changes, None)
                    })
                    .collect();
                AuditEvent::insert_all(rows).run().on(tx).await?;
            }
            let raw: Vec<i64> = ids.iter().map(|i| *i.get()).collect();
            Ok::<_, E>(json!({"revoked": raw, "audit_rows": raw.len()}))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s38(_db: &Db) -> Value {
    let r: Result<Value, E> = async {
        let n = Account::query()
            .with_deleted()
            .filter(Account::id.eq(Id::new(4)))
            .force_delete_all()
            .await?;
        let left = AuditEvent::filter(AuditEvent::account_id.eq(4i64))
            .count()
            .await?;
        Ok(json!({"deleted": n, "audit_rows_remaining": left}))
    }
    .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn s39(db: &Db) -> Value {
    let rows: [(&str, Option<i64>); 5] = [
        ("Imp 1", Some(1)),
        ("Imp 2", Some(2)),
        ("Imp 3", None),
        ("Imp 4", Some(1)),
        ("Imp 5", Some(999_999)),
    ];
    let r = db
        .transaction_with(imm(), async |tx| {
            let mut numbers: Vec<i32> = Vec::new();
            let mut failed = Vec::new();
            for (i, (title, reporter)) in rows.iter().enumerate() {
                let res = tx
                    .transaction(async |sp| {
                        match reporter {
                            Some(rep) => {
                                let (issue, _) = create_issue(sp, 1, *rep, title, 2).await?;
                                Ok::<_, E>(issue.number)
                            }
                            None => {
                                // A NULL reporter cannot be built through the typed create (the
                                // column is NOT NULL, so the typestate refuses it): the database
                                // must be the one to reject it.
                                let project = Project::filter(Project::id.eq(Id::new(1)))
                                    .lock()
                                    .one().on(sp)
                                    .await?;
                                // One `?` spelling on both dialects (`portable`).
                                let sql = "INSERT INTO issues (account_id, project_id, number, title, status, priority, \
                                     reporter_id, lock_version, created_at, updated_at) \
                                     VALUES (?, ?, ?, ?, 'open', 2, NULL, 0, ?, ?)";
                                loco_orm::raw::execute(sql)
                                .portable()
                                .bind(*project.account_id.get())
                                .bind(*project.id.get())
                                .bind(project.next_issue_number)
                                .bind(title.to_string())
                                .bind(now())
                                .bind(now())
                                .run()
                                .await?;
                                Ok(project.next_issue_number)
                            }
                        }
                    })
                    .await;
                match res {
                    Ok(n) => numbers.push(n),
                    Err(e) => failed.push(json!({"index": i, "error": e.label()})),
                }
            }
            Ok::<_, E>(json!({"imported": numbers.len(), "numbers": numbers, "failed": failed}))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}

async fn new_label(tx: &impl Tx, name: &str) -> Result<Label, Error> {
    Label::new()
        .set(Label::account_id, Id::new(2))
        .set(Label::name, name.to_string())
        .set(Label::color, "#cccccc".to_string())
        .create()
        .on(tx)
        .await
}

async fn s40(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            new_label(tx, "triage").await?;
            let _ = tx
                .transaction(async |sp1| {
                    new_label(sp1, "urgent").await?;
                    let inner = sp1
                        .transaction(async |sp2| {
                            new_label(sp2, "TRIAGE").await?;
                            Ok::<_, E>(())
                        })
                        .await;
                    // the duplicate is rolled back to its own savepoint and swallowed
                    debug_assert!(inner.is_err());
                    Err::<(), E>(E::Abort("rollback"))
                })
                .await;
            Ok::<_, E>(())
        })
        .await;
    if let Err(e) = r {
        return err_value(&e);
    }
    let mut names: Vec<String> = Label::filter(Label::account_id.eq(Id::new(2)))
        .select(Label::name)
        .all()
        .await
        .unwrap();
    names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    json!({"labels": names})
}

async fn s41(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let acct = Account::find(Id::new(1)).on(tx).await?;
            let mut s = acct.settings.0.clone();
            let obj = s.as_object_mut().expect("settings is an object");
            let features = obj
                .entry("features".to_string())
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .expect("features is an object");
            features.insert("beta_board".to_string(), json!(true));
            features.insert("audit_export".to_string(), json!("csv"));
            obj.shift_remove("legacy_theme"); // Hash#delete keeps order
            acct.change()
                .set(Account::settings, Json(s))
                .update()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    if let Err(e) = r {
        return err_value(&e);
    }
    let a = Account::find(Id::new(1)).await.unwrap();
    json!({"settings": a.settings.0})
}

/// One `UPDATE` that moves `sign_in_count` as an SQL expression and leaves `updated_at` alone
/// (`no_touch`).
async fn touch_sign_in(_db: &Db) -> Result<(), E> {
    User::filter(User::id.eq(Id::new(1)))
        .change()
        .set(User::last_sign_in_at, Some(now()))
        .set(User::sign_in_count, User::sign_in_count + 1)
        .update_all()
        .await?;
    Ok(())
}

async fn s42(db: &Db) -> Value {
    if let Err(e) = touch_sign_in(db).await {
        return err_value(&e);
    }
    let u = User::find(Id::new(1)).await.unwrap();
    json!({
        "sign_in_count": u.sign_in_count,
        "last_sign_in_at": u.last_sign_in_at.as_ref().map(ts),
        "updated_at": ts(&u.updated_at),
    })
}

async fn s43(db: &Db) -> Value {
    let d = db.clone();
    let results = concurrently(32, move |_| {
        let db = d.clone();
        async move { touch_sign_in(&db).await }
    })
    .await;
    if let Some(Err(e)) = results.into_iter().find(Result::is_err) {
        return err_value(&e);
    }
    let u = User::find(Id::new(1)).await.unwrap();
    json!({"sign_in_count": u.sign_in_count})
}

async fn s44(_db: &Db) -> Value {
    let mut out = Vec::new();
    for (id, text) in [(1i64, "2.25"), (3, "2.35"), (13, "9999.95")] {
        let d: Decimal = text.parse().unwrap();
        // round half away from zero to the column scale (inputs are positive)
        let ten = Decimal::from(10);
        let rounded = ((d * ten) + Decimal::new(5, 1)).floor() / ten;
        let r: Result<Value, E> = async {
            let issue = Issue::find(Id::new(id)).await?;
            issue
                .change()
                .set(Issue::estimate_points, Some(rounded))
                .update()
                .await?;
            let back = Issue::find(Id::new(id)).await?;
            Ok(json!({
                "issue_id": id,
                "estimate_points": back.estimate_points.map(|p| format!("{p:.1}")),
            }))
        }
        .await;
        out.push(match r {
            Ok(v) => v,
            // AR names the PG numeric overflow `out_of_range` (SPEC section 8); loco's label is the
            // longer `value_out_of_range`.
            Err(e) => json!({"issue_id": id, "error": e.label().replace("value_out_of_range", "out_of_range")}),
        });
    }
    Value::Array(out)
}

async fn s45(db: &Db) -> Value {
    let cutoff = parse_ts("2024-03-10T15:30:00Z");
    let (mut batches, mut deleted) = (0u64, 0u64);
    loop {
        let r: Result<u64, E> = db
            .transaction(async |_tx| {
                let ids: Vec<Id<AuditEvent>> =
                    AuditEvent::filter(AuditEvent::created_at.lt(cutoff))
                        .order(AuditEvent::id)
                        .limit(1000)
                        .select(AuditEvent::id)
                        .all()
                        .await?;
                if ids.is_empty() {
                    return Ok::<_, E>(0);
                }
                Ok(AuditEvent::filter(AuditEvent::id.in_list(ids))
                    .delete_all()
                    .await?)
            })
            .await;
        match r {
            Ok(0) => break,
            Ok(n) => {
                batches += 1;
                deleted += n;
            }
            Err(e) => return err_value(&e),
        }
    }
    json!({"batches": batches, "deleted": deleted})
}

async fn s46(_db: &Db) -> Value {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    let (mut rows, mut batches, mut sum, mut last) = (0u64, 0u64, 0i64, 0i64);
    loop {
        let b = Issue::query()
            .with_deleted()
            .filter(Issue::account_id.eq(Id::new(1)) & Issue::id.gt(Id::new(last)))
            .order(Issue::id)
            .limit(500)
            .all()
            .await
            .unwrap();
        if b.is_empty() {
            break;
        }
        batches += 1;
        for i in &b {
            // saas.28 titles depend on task scheduling; their numbers do not
            let title = if i.title.starts_with("Concurrent ") {
                "Concurrent #"
            } else {
                i.title.as_str()
            };
            hasher.update(format!("{}\t{}\t{}\n", i.id.get(), i.number, title).as_bytes());
            rows += 1;
            sum += i64::from(i.number);
            last = *i.id.get();
        }
    }
    json!({"rows": rows, "batches": batches, "sum_number": sum, "sha256": format!("{:x}", hasher.finalize())})
}
