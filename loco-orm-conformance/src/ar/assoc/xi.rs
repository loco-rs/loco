//! Unit XI (D2807): models of the strict-loading audit rows (`strict_loading_test.rb`, formerly `na(R01)`).
//!
//! `developers` and `audit_logs` again, each declared the way a row needs it: a model that is strict by
//! default, a `has_many` that is `strict_loading`, and the two together.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Developer` with `self.strict_loading_by_default = true`.
#[model(table = "developers", strict_loading_by_default)]
#[has_many(required_audit_logs: RequiredLog, foreign_key = developer_id)]
pub struct SbdDeveloper {
    pub id: Id<SbdDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i64>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(SbdDeveloper);

/// `AuditLog` of an [`AuditedDeveloper`].
#[model(table = "audit_logs")]
pub struct PlainLog {
    pub id: Id<PlainLog>,
    pub message: String,
    pub developer_id: Id<AuditedDeveloper>,
    pub unvalidated_developer_id: Option<i32>,
}
crate::ser_model!(PlainLog);

/// `AuditLog` with `self.strict_loading_by_default = true`.
#[model(table = "audit_logs", strict_loading_by_default)]
pub struct SbdLog {
    pub id: Id<SbdLog>,
    pub message: String,
    pub developer_id: Id<AuditedDeveloper>,
    pub unvalidated_developer_id: Option<i32>,
}
crate::ser_model!(SbdLog);

/// `Developer` with `audit_logs`, `strict_loading_audit_logs` (`has_many .., strict_loading: true`) and the
/// audit logs of a model that is strict by default.
#[model(table = "developers")]
#[has_many(audit_logs: PlainLog, foreign_key = developer_id)]
#[has_many(strict_loading_audit_logs: PlainLog, foreign_key = developer_id, strict_loading)]
#[has_many(sbd_audit_logs: SbdLog, foreign_key = developer_id)]
pub struct AuditedDeveloper {
    pub id: Id<AuditedDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i64>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(AuditedDeveloper);

/// `Developer` with `self.strict_loading_mode = :n_plus_one_only`.
#[model(
    table = "developers",
    strict_loading_by_default,
    strict_loading_mode = "n_plus_one_only"
)]
pub struct NpDeveloper {
    pub id: Id<NpDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i64>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(NpDeveloper);

/// `AuditLogRequired` (`belongs_to :developer, required: true`).
#[model(table = "audit_logs")]
#[belongs_to(developer: SbdDeveloper, required)]
pub struct RequiredLog {
    pub id: Id<RequiredLog>,
    pub message: String,
    pub developer_id: Id<SbdDeveloper>,
    pub unvalidated_developer_id: Option<i32>,
}
crate::ser_model!(RequiredLog);

/// `Developer` with `self.strict_loading_by_default = true` and
/// `belongs_to :strict_loading_off_mentor, strict_loading: false`.
#[model(table = "developers", strict_loading_by_default)]
#[belongs_to(strict_loading_off_mentor: crate::ar::assoc::l1::Mentor, foreign_key = mentor_id, strict_loading = false)]
pub struct MentoredDeveloper {
    pub id: Id<MentoredDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<Id<crate::ar::assoc::l1::Mentor>>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(MentoredDeveloper);
