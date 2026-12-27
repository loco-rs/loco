//! `structured_event_subscriber_test.rb`: the structured event of a strict-loading violation (D3631). The model
//! names are the payload's (`owner: "Developer"`, `class: "AuditLog"`, `name: :audit_logs`).
use loco_orm::prelude::*;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

#[model(table_name = "developers")]
#[has_many(audit_logs: AuditLog, foreign_key = developer_id)]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: Option<String>,
}

#[model(table_name = "audit_logs")]
#[belongs_to(developer: Developer)]
pub struct AuditLog {
    pub id: Id<AuditLog>,
    pub developer_id: Id<Developer>,
    pub message: String,
}

#[tokio::test]
async fn structured_event_subscriber__test_strict_loding_violation() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, String, String)>::new()));
    let sink = seen.clone();
    cx.db().on_strict_loading_violation(move |e| {
        sink.lock().unwrap().push((
            e.owner().to_owned(),
            e.target().to_owned(),
            e.association().to_owned(),
        ));
    });
    cx.db()
        .set_action_on_strict_loading_violation(loco_orm::StrictLoadingAction::Log);
    let developer = Developer::query()
        .order(Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap()
        .strict_loading();
    developer
        .related(Developer::audit_logs)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let expected = vec![(
        "Developer".to_owned(),
        "AuditLog".to_owned(),
        "audit_logs".to_owned(),
    )];
    check_held("L28", &["assert"], *seen.lock().unwrap() == expected);
}
