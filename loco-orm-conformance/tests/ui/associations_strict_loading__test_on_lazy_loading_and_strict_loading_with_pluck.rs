// strict_loading_test.rb:344 `dev.audit_logs.pluck(:id)` with `strict_loading_by_default` raises `StrictLoadingViolationError`. A relation is read only from a record loaded with it: `audit_logs` on a record whose query did
// not ask for it with `.includes(..)` does not compile ("relation ... is not loaded"), so there is no lazy load to forbid.

use loco_orm::prelude::*;

#[model(table_name = "developers")]
#[has_many(audit_logs: AuditLog)]
#[has_one(ship: Ship)]
#[belongs_to(mentor: Mentor)]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: Option<String>,
    pub mentor_id: Option<Id<Mentor>>,
}

#[model(table_name = "audit_logs")]
#[belongs_to(developer: Developer)]
pub struct AuditLog {
    pub id: Id<AuditLog>,
    pub developer_id: Id<Developer>,
}

#[model(table_name = "ships")]
#[belongs_to(developer: Developer)]
pub struct Ship {
    pub id: Id<Ship>,
    pub developer_id: Option<Id<Developer>>,
}

#[model(table_name = "mentors")]
pub struct Mentor {
    pub id: Id<Mentor>,
}

async fn lazy(db: &Db) -> Result<()> {
    let dev = Developer::query().includes(Developer::ship).first().on(db).await?.unwrap();
    let _ = dev.audit_logs().iter().map(|log| log.id);
    Ok(())
}

fn main() {}
