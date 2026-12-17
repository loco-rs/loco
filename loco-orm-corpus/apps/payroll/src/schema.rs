//! Migrations (Loco owns the schema) and the models of the payroll app.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreatePayroll;

impl Change for CreatePayroll {
    fn change(&self, s: &mut Schema) {
        s.create_table("employees", |t| {
            t.id();
            t.string("code").limit(8);
            t.string("name").limit(64);
            t.string("dept").limit(16);
            t.bigint("manager_id").null();
            t.decimal("hourly_rate", 10, 2);
            t.boolean("active").default(true);
            t.date("hired_on");
            t.unique("code");
            t.foreign_key("employees").column("manager_id");
            t.check_constraint("chk_emp_rate", "hourly_rate > 0");
        });
        s.create_table("pay_periods", |t| {
            t.id();
            t.string("label").limit(8);
            t.date("starts_on");
            t.date("ends_on");
            t.string("status").limit(8).default("open");
            t.timestamp("closed_at").null();
            t.unique("label");
            t.check_constraint("chk_period_status", "status IN ('open','closed')");
            t.check_constraint("chk_period_span", "ends_on > starts_on");
        });
        s.create_table("timesheets", |t| {
            t.id();
            t.bigint("employee_id");
            t.bigint("period_id");
            t.date("worked_on");
            t.decimal("hours", 5, 2);
            t.boolean("approved").default(true);
            t.unique(&["employee_id", "worked_on"][..]);
            t.foreign_key("employees").column("employee_id");
            t.foreign_key("pay_periods").column("period_id");
            t.check_constraint("chk_ts_hours", "hours >= 0 AND hours <= 24");
        });
        s.create_table("deductions", |t| {
            t.id();
            t.bigint("employee_id");
            t.string("code").limit(12);
            t.string("kind").limit(4);
            t.decimal("amount", 10, 4);
            t.unique(&["employee_id", "code"][..]);
            t.foreign_key("employees").column("employee_id");
            t.check_constraint("chk_ded_kind", "kind IN ('flat','pct')");
        });
        s.create_table("adjustments", |t| {
            t.id();
            t.bigint("employee_id");
            t.bigint("source_period_id");
            t.bigint("apply_period_id");
            t.decimal("hours_delta", 6, 2);
            t.string("note").limit(64);
            t.foreign_key("employees").column("employee_id");
            t.foreign_key("pay_periods").column("source_period_id");
            t.foreign_key("pay_periods").column("apply_period_id");
        });
        s.create_table("payslips", |t| {
            t.id();
            t.bigint("employee_id");
            t.bigint("period_id");
            t.decimal("gross", 12, 2);
            t.decimal("deducted", 12, 2);
            t.decimal("net", 12, 2);
            t.timestamp("created_at");
            t.unique(&["employee_id", "period_id"][..]);
            t.foreign_key("employees").column("employee_id");
            t.foreign_key("pay_periods").column("period_id");
            t.check_constraint("chk_slip_net", "net >= 0");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_payroll", CreatePayroll),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Employee {
    pub id: Id<Employee>,
    pub code: String,
    pub name: String,
    pub dept: String,
    pub manager_id: Option<i64>,
    pub hourly_rate: Decimal,
    pub active: bool,
    pub hired_on: Date,
}

#[model]
pub struct PayPeriod {
    pub id: Id<PayPeriod>,
    pub label: String,
    pub starts_on: Date,
    pub ends_on: Date,
    pub status: String,
    pub closed_at: Option<Timestamp>,
}

#[model]
pub struct Timesheet {
    pub id: Id<Timesheet>,
    pub employee_id: i64,
    pub period_id: i64,
    pub worked_on: Date,
    pub hours: Decimal,
    pub approved: bool,
}

#[model]
pub struct Deduction {
    pub id: Id<Deduction>,
    pub employee_id: i64,
    pub code: String,
    pub kind: String,
    pub amount: Decimal,
}

#[model]
pub struct Adjustment {
    pub id: Id<Adjustment>,
    pub employee_id: i64,
    pub source_period_id: i64,
    pub apply_period_id: i64,
    pub hours_delta: Decimal,
    pub note: String,
}

#[model]
pub struct Payslip {
    pub id: Id<Payslip>,
    pub employee_id: i64,
    pub period_id: i64,
    pub gross: Decimal,
    pub deducted: Decimal,
    pub net: Decimal,
    pub created_at: Timestamp,
}

/// The org-chart walk: an employee and every report below, with the depth (a recursive CTE).
#[model(table_name = "org_node")]
pub struct OrgNode {
    #[primary_key]
    pub id: Id<Employee>,
    pub depth: i32,
}

/// The generated day series (a recursive CTE shape).
#[model(table_name = "day_series", primary_key = none)]
pub struct DaySeries {
    pub day: Date,
}
