//! Unit AG (D416): models whose `before_save` / `before_create` hooks build children.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `NewlyContractedCompany < Company` (`company.rb`): `has_many :new_contracts,
/// foreign_key: "company_id"` and `before_save { self.new_contracts << NewContract.new }`.
#[model(table_name = "companies", callbacks)]
#[has_many(new_contracts: BkNewContract, foreign_key = company_id)]
pub struct BkCompany {
    pub id: Id<BkCompany>,
    pub name: Option<String>,
}
crate::ser_model!(BkCompany);

/// `NewContract < Contract`: `validates :company_id, presence: true`.
#[model(table_name = "contracts")]
pub struct BkNewContract {
    pub id: Id<BkNewContract>,
    pub developer_id: Option<i64>,
    #[validate(presence)]
    pub company_id: Option<Id<BkCompany>>,
    pub metadata: Option<String>,
    #[column(name = "count")]
    pub tally: Option<i32>,
}
crate::ser_model!(BkNewContract);

impl Callbacks for BkCompany {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save_with_children(|_, pending| {
            pending.build(BkCompany::new_contracts, BkNewContract::new());
            Ok(())
        });
    }
}

/// `Developer` (`developer.rb`): `before_create { |d| d.audit_logs.build message: "Computer created" }`.
#[model(table_name = "developers", callbacks)]
#[has_many(audit_logs: BkAuditLog, foreign_key = developer_id)]
pub struct BkDeveloper {
    pub id: Id<BkDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
}
crate::ser_model!(BkDeveloper);

#[model(table_name = "audit_logs")]
#[belongs_to(developer: BkDeveloper)]
pub struct BkAuditLog {
    pub id: Id<BkAuditLog>,
    pub message: String,
    pub developer_id: Id<BkDeveloper>,
}
crate::ser_model!(BkAuditLog);

impl Callbacks for BkDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_create_with_children(|_, pending| {
            pending.build(
                BkDeveloper::audit_logs,
                BkAuditLog::new().set(BkAuditLog::message, "Computer created"),
            );
            Ok(())
        });
    }
}

/// A company whose hook builds a child that fails validation (`company_id` is never set to
/// anything but the owner's key, so the child's own rule fails on `message`).
#[model(table_name = "developers", callbacks)]
#[has_many(audit_logs: BkStrictLog, foreign_key = developer_id)]
pub struct BkFailing {
    pub id: Id<BkFailing>,
    pub name: Option<String>,
}
crate::ser_model!(BkFailing);

#[model(table_name = "audit_logs")]
pub struct BkStrictLog {
    pub id: Id<BkStrictLog>,
    #[validate(length(minimum = 100))]
    pub message: String,
    pub developer_id: Id<BkFailing>,
}
crate::ser_model!(BkStrictLog);

impl Callbacks for BkFailing {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save_with_children(|_, pending| {
            pending.build(
                BkFailing::audit_logs,
                BkStrictLog::new().set(BkStrictLog::message, "short"),
            );
            Ok(())
        });
    }
}
