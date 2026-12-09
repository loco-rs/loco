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
        & Issue::status.in_list([IssueStatus::Open, IssueStatus::InProgress, IssueStatus::Blocked]);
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
            Issue::account_id.eq(Id::new(1)) & Issue::title.ilike(LikePattern::new(format!("%{}%", escape_like(q))).escape('\\')),
        )
        .with(Issue::project)
        .order_by(Issue::id)
        .all(db)
        .await
        .unwrap();
        out.push(Value::Array(
            issues.iter().map(|i| json!([i.project().pkey, i.number])).collect(),
        ));
    }
    Value::Array(out)
}

fn escape_like(q: &str) -> String {
    q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

async fn s07(db: &Db) -> Value {
    let p = Project::filter(Project::account_id.eq(Id::new(1)) & Project::pkey.eq("OPS"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let i = Issue::filter(Issue::account_id.eq(Id::new(1)) & Issue::project_id.eq(p.id) & Issue::number.eq(1))
        .with(Issue::reporter)
        .with(Issue::assignee)
        .with(Issue::labels.order_by(Label::id))
        .with(Issue::comments.order_by(Comment::created_at).order_by(Comment::id).with(Comment::author))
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
        let n = rows.iter().find(|(st, _)| st.as_db() == s).map(|(_, n)| *n).unwrap_or(0);
        m.insert(s.to_string(), json!(n));
    }
    Value::Object(m)
}

async fn s10(db: &Db) -> Value {
    let labels = Label::filter(Label::account_id.eq(Id::new(1))).order_by(Label::id).all(db).await.unwrap();
    let mut out = Vec::new();
    for l in &labels {
        let n = Issue::filter(Issue::account_id.eq(Id::new(1)) & Issue::labels.any(Label::id.eq(l.id)))
            .count(db)
            .await
            .unwrap();
        out.push((l.id, l.name.clone(), n));
    }
    out.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.get().cmp(b.0.get())));
    Value::Array(out.iter().map(|(id, name, n)| json!({"label_id": id.get(), "name": name, "issues": n})).collect())
}

async fn s11(db: &Db) -> Value {
    let today: Date = "2025-03-10".parse().unwrap();
    let rows: Vec<(Option<Id<User>>, i64, Option<Date>)> = Issue::filter(
        Issue::account_id.eq(Id::new(1))
            & Issue::due_on.lt(today)
            & Issue::status.in_list([IssueStatus::Open, IssueStatus::InProgress, IssueStatus::Blocked]),
    )
    .group_by(Issue::assignee_id)
    .having(count().ge(1))
    .select((Issue::assignee_id, count(), min(Issue::due_on)))
    .all(db)
    .await
    .unwrap();
    let mut rows = rows;
    rows.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then(a.0.as_ref().map(|i| *i.get()).cmp(&b.0.as_ref().map(|i| *i.get())))
    });
    Value::Array(
        rows.iter()
            .map(|(a, n, d)| json!({"assignee_id": a.as_ref().map(|a| *a.get()), "count": n, "oldest_due_on": d.map(|d| d.to_string())}))
            .collect(),
    )
}

async fn s22(db: &Db) -> Value {
    let a = Id::new(1);
    let live = Project::filter(Project::account_id.eq(a)).count(db).await.unwrap();
    let all = Project::filter(Project::account_id.eq(a)).with_deleted().count(db).await.unwrap();
    let only = Project::filter(Project::account_id.eq(a)).only_deleted().count(db).await.unwrap();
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
    let events = AuditEvent::filter(AuditEvent::auditable_type.eq("Issue") & AuditEvent::auditable_id.eq(1i64))
        .order_by(AuditEvent::created_at)
        .order_by(AuditEvent::id)
        .all(db)
        .await
        .unwrap();
    let uids: Vec<Id<User>> = events.iter().filter(|e| e.actor_type == "User").filter_map(|e| e.actor_id).map(Id::new).collect();
    let kids: Vec<Id<ApiKey>> = events.iter().filter(|e| e.actor_type == "ApiKey").filter_map(|e| e.actor_id).map(Id::new).collect();
    let users = if uids.is_empty() { vec![] } else { User::filter(User::id.in_list(uids)).all(db).await.unwrap() };
    let keys = if kids.is_empty() { vec![] } else { ApiKey::filter(ApiKey::id.in_list(kids)).all(db).await.unwrap() };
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
            .map(|m| json!({"user_id": m.user_id.get(), "email": m.user().email, "role": m.role.as_db(),
                            "accepted": m.accepted_at.is_some()}))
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
            Membership::account_id.eq(a.id) & Membership::accepted_at.is_not_null() & Membership::role.ne(Role::Guest),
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
    let empty = Issue::filter(Issue::account_id.eq(a) & Issue::id.in_list(Vec::<Id<Issue>>::new())).count(db).await.unwrap();
    let one = Issue::filter(Issue::account_id.eq(a) & Issue::id.in_list([Id::new(1)])).count(db).await.unwrap();
    let huge = Issue::filter(Issue::account_id.eq(a) & Issue::id.in_list((1000..=70999).map(Id::new)))
        .count(db)
        .await
        .unwrap();
    json!({"empty": empty, "one": one, "huge": huge})
}

async fn s17(db: &Db) -> Value {
    let mut out = Vec::new();
    for d in ['1', '2', '3', '4', '8', '0'] {
        let digest: String = std::iter::repeat(d).take(64).collect();
        let k = ApiKey::filter(ApiKey::token_digest.eq(digest)).first(db).await.unwrap();
        let ok = match k {
            Some(k) if k.revoked_at.is_none() && k.expires_at.map(|e| e > now()).unwrap_or(true) => {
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
                let mut sc: Vec<String> = k.scopes.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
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
                & Issue::status.in_list([IssueStatus::Open, IssueStatus::InProgress, IssueStatus::Blocked]),
        )
        .exists(db)
        .await
        .unwrap();
        let urgent = Issue::filter(Issue::account_id.eq(a) & Issue::assignee_id.is_null() & Issue::priority.eq(0i16))
            .exists(db)
            .await
            .unwrap();
        out.push(json!({"account_id": aid, "has_overdue": overdue, "has_unassigned_urgent": urgent}));
    }
    Value::Array(out)
}

async fn s19(db: &Db) -> Value {
    let (r, a): (i64, i64) = Issue::filter(Issue::account_id.eq(Id::new(1)))
        .select((count_distinct(Issue::reporter_id), count_distinct(Issue::assignee_id)))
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
    let ids = Issue::filter(Issue::account_id.eq(Id::new(1)) & Issue::created_at.ge(from) & Issue::created_at.lt(to))
        .order_by(Issue::id)
        .all(db)
        .await
        .unwrap();
    json!({"from": ts(&from), "to": ts(&to), "issue_ids": ids.iter().map(|i| i.id.get()).collect::<Vec<_>>()})
}
