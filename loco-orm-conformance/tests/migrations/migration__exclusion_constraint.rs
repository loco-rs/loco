//! `migration/exclusion_constraint_test.rb` (PostgreSQL only).
//!
//! `add_exclusion_constraint(table, expression, using: .., where: .., deferrable: ..)` is
//! `Schema::add_exclusion_constraint(table, expression)` with `.using(..)`, `.where_(..)`,
//! `.name(..)`, `.deferrable()` / `.deferrable_immediate()`; `remove_exclusion_constraint` by
//! name is `remove_exclusion_constraint_named`. `deferrable: true` does not compile
//! (`tests/ui`). The schema-scoped row is a gap (`reflect-schema-qualified`).
use loco_orm::reflect::{DbExclusion, Reflect};
use loco_orm::Date;
use loco_orm_conformance::ar::mg::Invoice;
use loco_orm_conformance::mig::{self, Mig, Sym};
use loco_orm_conformance::prelude::*;

const OVERLAP: &str = "daterange(start_date, end_date) WITH &&";

/// `setup`: `invoices (start_date date, end_date date)`.
async fn invoices() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("invoices", |t| {
            t.id();
            t.date("start_date").null();
            t.date("end_date").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `connection.exclusion_constraints("invoices")`.
async fn constraints(m: &Mig) -> Vec<DbExclusion> {
    m.db()
        .schema()
        .exclusion_constraints("invoices")
        .await
        .unwrap_or_else(|e| panic!("exclusion_constraints: {e}"))
}

/// `constraint.deferrable`: `false`, `:immediate` or `:deferred`.
fn deferrable(c: &DbExclusion) -> serde_json::Value {
    match (c.deferrable, c.initially_deferred) {
        (false, _) => serde_json::json!(false),
        (true, false) => Sym::new("immediate").ser(),
        (true, true) => Sym::new("deferred").ser(),
    }
}

/// The five reads of the `add_exclusion_constraint*` tests, each on its own key.
async fn one_constraint(m: &Mig, keys: [&str; 5]) {
    let all = constraints(m).await;
    check(keys[0], &all.len());
    let c = all.first();
    check(keys[1], &c.map(|c| c.table.clone()));
    check(keys[2], &c.map(|c| c.name.clone()));
    check(keys[3], &c.map(deferrable));
    check(keys[4], &c.map(|c| c.expression.clone()));
}

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::from_ymd_opt(y, m, d).unwrap_or_else(|| panic!("date {y}-{m}-{d}"))
}

#[tokio::test]
async fn migration__exclusion_constraint__test_exclusion_constraints() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let all = tx
        .schema()
        .exclusion_constraints("test_exclusion_constraints")
        .await
        .unwrap_or_else(|e| panic!("exclusion_constraints: {e}"));
    check("L54", &all.len());
    // The expected constraints, in the order the test lists them.
    let names = [
        "test_exclusion_constraints_date_overlap",
        "test_exclusion_constraints_valid_overlap",
        "test_exclusion_constraints_transaction_overlap",
    ];
    let keys = [
        ["L58", "L59", "L60", "L61", "L62", "L63"],
        ["L58#1", "L59#1", "L60#1", "L61#1", "L62#1", "L63#1"],
        ["L58#2", "L59#2", "L60#2", "L61#2", "L62#2", "L63#2"],
    ];
    for (name, k) in names.iter().zip(keys) {
        let c = all.iter().find(|c| c.name == *name);
        check(k[0], &c.map(|c| c.table.clone()));
        check(k[1], &c.map(|c| c.name.clone()));
        check(k[2], &c.map(|c| c.expression.clone()));
        check(k[3], &c.map(|c| Sym::new(&c.using)));
        check(k[4], &c.map(|c| c.where_clause.clone()));
        check(k[5], &c.map(deferrable));
    }
}

#[tokio::test]
async fn migration__exclusion_constraint__test_exclusion_constraints_scoped_to_schemas() {
    if rails_skipped() {
        return;
    }
    let mut m = invoices().await;
    m.apply(|s| {
        s.add_exclusion_constraint("invoices", OVERLAP)
            .using("gist");
    })
    .await
    .unwrap_or_else(|e| panic!("add_exclusion_constraint: {e}"));
    // `assert_no_changes { exclusion_constraints("invoices").size }`: the same-named table
    // in another schema, with its own constraint, is not in `invoices`' list.
    let before = constraints(&m).await.len();
    let made = m
        .apply(|s| {
            s.create_schema("test_schema");
            s.create_table("test_schema.invoices", |t| {
                t.id();
                t.date("start_date").null();
                t.date("end_date").null();
            });
            s.add_exclusion_constraint("test_schema.invoices", OVERLAP)
                .using("gist");
        })
        .await;
    check("L70/0:assert", &made.is_ok());
    check("L70/1:assert_equal", &before);
    check("L70/2:assert", &(before == constraints(&m).await.len()));
    // `ensure drop_schema`.
    m.apply(|s| s.drop_schema("test_schema"))
        .await
        .unwrap_or_else(|e| panic!("drop_schema: {e}"));
}

#[tokio::test]
async fn migration__exclusion_constraint__test_add_exclusion_constraint() {
    if rails_skipped() {
        return;
    }
    let mut m = invoices().await;
    m.apply(|s| {
        s.add_exclusion_constraint("invoices", OVERLAP)
            .using("gist");
    })
    .await
    .unwrap_or_else(|e| panic!("add_exclusion_constraint: {e}"));
    one_constraint(&m, ["L86", "L89", "L90", "L91", "L92"]).await;
}

#[tokio::test]
async fn migration__exclusion_constraint__test_add_exclusion_constraint_with_multiline_expression()
{
    if rails_skipped() {
        return;
    }
    let mut m = invoices().await;
    m.apply(|s| {
        s.add_exclusion_constraint(
            "invoices",
            "daterange(start_date, CASE WHEN end_date IS NULL THEN 'infinity'::date ELSE end_date END, '[]') WITH &&",
        )
        .using("gist");
    })
    .await
    .unwrap_or_else(|e| panic!("add_exclusion_constraint: {e}"));
    // `assert_includes constraint.expression, ..` records the expression itself.
    let expression = constraints(&m).await.first().map(|c| c.expression.clone());
    check("L102", &expression);
    check("L103", &expression);
}

#[tokio::test]
async fn migration__exclusion_constraint__test_add_exclusion_constraint_deferrable_false() {
    if rails_skipped() {
        return;
    }
    // `deferrable: false` is the default: no call.
    let mut m = invoices().await;
    m.apply(|s| {
        s.add_exclusion_constraint("invoices", OVERLAP)
            .using("gist");
    })
    .await
    .unwrap_or_else(|e| panic!("add_exclusion_constraint: {e}"));
    one_constraint(&m, ["L110", "L113", "L114", "L115", "L116"]).await;
}

#[tokio::test]
async fn migration__exclusion_constraint__test_add_exclusion_constraint_deferrable_initially_immediate(
) {
    if rails_skipped() {
        return;
    }
    let mut m = invoices().await;
    m.apply(|s| {
        s.add_exclusion_constraint("invoices", OVERLAP)
            .using("gist")
            .deferrable_immediate();
    })
    .await
    .unwrap_or_else(|e| panic!("add_exclusion_constraint: {e}"));
    one_constraint(&m, ["L123", "L126", "L127", "L128", "L129"]).await;
}

#[tokio::test]
async fn migration__exclusion_constraint__test_add_exclusion_constraint_deferrable_initially_deferred(
) {
    if rails_skipped() {
        return;
    }
    let mut m = invoices().await;
    m.apply(|s| {
        s.add_exclusion_constraint("invoices", OVERLAP)
            .using("gist")
            .deferrable();
    })
    .await
    .unwrap_or_else(|e| panic!("add_exclusion_constraint: {e}"));
    one_constraint(&m, ["L136", "L139", "L140", "L141", "L142"]).await;
}

#[tokio::test]
async fn migration__exclusion_constraint__test_added_exclusion_constraint_ensures_valid_values() {
    if rails_skipped() {
        return;
    }
    let mut m = invoices().await;
    m.apply(|s| {
        s.add_exclusion_constraint("invoices", OVERLAP)
            .using("gist");
    })
    .await
    .unwrap_or_else(|e| panic!("add_exclusion_constraint: {e}"));
    Invoice::new()
        .set(Invoice::start_date, day(2020, 1, 1))
        .set(Invoice::end_date, day(2021, 1, 1))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Invoice.create: {e}"));
    let r = Invoice::new()
        .set(Invoice::start_date, day(2020, 12, 31))
        .set(Invoice::end_date, day(2021, 1, 1))
        .create()
        .on(m.db())
        .await;
    check_err("L158", &r);
}

#[tokio::test]
async fn migration__exclusion_constraint__test_added_deferrable_initially_immediate_exclusion_constraint(
) {
    if rails_skipped() {
        return;
    }
    let mut m = invoices().await;
    m.apply(|s| {
        s.add_exclusion_constraint("invoices", OVERLAP)
            .using("gist")
            .deferrable_immediate()
            .name("invoices_date_overlap");
    })
    .await
    .unwrap_or_else(|e| panic!("add_exclusion_constraint: {e}"));
    let invoice = Invoice::new()
        .set(Invoice::start_date, day(2020, 1, 1))
        .set(Invoice::end_date, day(2021, 1, 1))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Invoice.create: {e}"));
    // Initially immediate: the overlapping row is refused at once.
    let r: Result<(), loco_orm::Error> = m
        .db()
        .transaction(async |tx| {
            Invoice::new()
                .set(Invoice::start_date, day(2020, 12, 31))
                .set(Invoice::end_date, day(2021, 1, 1))
                .create()
                .on(tx)
                .await
                .map(|_| ())
        })
        .await;
    check_err("L168", &r);
    // Deferred to the end of the transaction, the rows may overlap on the way, and
    // `raise ActiveRecord::Rollback` ends it unkept.
    let rolled: Result<(), loco_orm::Error> = m
        .db()
        .transaction(async |tx| {
            loco_orm::raw::execute("SET CONSTRAINTS invoices_date_overlap DEFERRED")
                .run()
                .on(tx)
                .await?;
            Invoice::new()
                .set(Invoice::start_date, day(2020, 12, 31))
                .set(Invoice::end_date, day(2021, 1, 1))
                .create()
                .on(tx)
                .await?;
            invoice
                .clone()
                .change()
                .set(Invoice::end_date, day(2020, 12, 31))
                .update()
                .on(tx)
                .await?;
            Err(loco_orm::Error::Configuration("Rollback".to_owned()))
        })
        .await;
    // `assert_nothing_raised` records the block's value, `nil`, when it ended in the
    // rollback and not in a violation.
    let rolled_back = matches!(&rolled, Err(loco_orm::Error::Configuration(m)) if m == "Rollback");
    check("L174", &mig::returned(rolled_back, serde_json::Value::Null));
}

#[tokio::test]
async fn migration__exclusion_constraint__test_remove_exclusion_constraint() {
    if rails_skipped() {
        return;
    }
    let mut m = invoices().await;
    check("L187", &constraints(&m).await.len());
    m.apply(|s| {
        s.add_exclusion_constraint("invoices", OVERLAP)
            .using("gist")
            .name("invoices_date_overlap");
    })
    .await
    .unwrap_or_else(|e| panic!("add_exclusion_constraint: {e}"));
    check("L190", &constraints(&m).await.len());
    m.apply(|s| s.remove_exclusion_constraint_named("invoices", "invoices_date_overlap"))
        .await
        .unwrap_or_else(|e| panic!("remove_exclusion_constraint: {e}"));
    check("L192", &constraints(&m).await.len());
}

#[tokio::test]
async fn migration__exclusion_constraint__test_remove_non_existing_exclusion_constraint() {
    if rails_skipped() {
        return;
    }
    let mut m = invoices().await;
    // L196 also matches Rails' message text, which is not loco-orm's.
    let r = m
        .apply(|s| s.remove_exclusion_constraint_named("invoices", "nonexistent"))
        .await;
    check_err("L196", &r);
}

#[tokio::test]
async fn migration__exclusion_constraint__test_exclusion_constraint_violation_on_update() {
    if rails_skipped() {
        return;
    }
    let mut m = invoices().await;
    m.apply(|s| {
        s.add_exclusion_constraint("invoices", OVERLAP)
            .using("gist")
            .name("invoices_date_overlap");
    })
    .await
    .unwrap_or_else(|e| panic!("add_exclusion_constraint: {e}"));
    Invoice::new()
        .set(Invoice::start_date, day(2020, 1, 1))
        .set(Invoice::end_date, day(2021, 1, 1))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Invoice.create: {e}"));
    let invoice = Invoice::new()
        .set(Invoice::start_date, day(2022, 1, 1))
        .set(Invoice::end_date, day(2023, 1, 1))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Invoice.create: {e}"));
    let r = invoice
        .change()
        .set(Invoice::start_date, day(2020, 12, 31))
        .set(Invoice::end_date, day(2021, 1, 1))
        .update()
        .on(m.db())
        .await;
    check_err("L207", &r);
}
