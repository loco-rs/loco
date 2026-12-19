// strict_loading_test.rb:776 `StrictZine.first.interests.to_a` raises `StrictLoadingViolationError` (fixture-loaded rows are exempt in Rails).
// A record read without `.includes(..)` has no `audit_logs()` reader: the lazy read the Rails test provokes does not compile; the fixture exemption has nothing to exempt.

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
    let _ = dev.audit_logs();
    Ok(())
}

fn main() {}
