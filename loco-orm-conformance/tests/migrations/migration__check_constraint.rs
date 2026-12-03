//! `migration/check_constraint_test.rb`.
//!
//! Setup (`check_constraint_test.rb:16`): `trades` and `purchases`, each with an
//! integer `price` and `quantity`. loco-orm names a check `ck_<table>_<name>`
//! (SPEC §10.3), where Rails keeps the name it was given, so each port strips
//! that prefix before it compares a name. `check_constraints` is a raw catalog
//! read (`catx`). `remove_check` takes the expression as well as the name, so the
//! removal can be reversed and SQLite can rebuild the table without it.
use crate::catx;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        for table in ["trades", "purchases"] {
            s.create_table(table, |t| {
                t.id();
                t.integer("price").null();
                t.integer("quantity").null();
            });
        }
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `connection.check_constraints(table)`: only the checks a migration named
/// (`ck_` prefix), not the range checks loco-orm adds for integer columns.
async fn checks(m: &mut Mig, table: &str) -> Vec<catx::Check> {
    catx::check_constraints(m, table)
        .await
        .into_iter()
        .filter(|c| c.name.starts_with("ck_"))
        .collect()
}

/// The constraint's Rails name: loco-orm's `ck_<table>_` prefix removed.
fn rails_name(table: &str, name: &str) -> String {
    name.strip_prefix(&format!("ck_{table}_"))
        .unwrap_or(name)
        .to_owned()
}

#[tokio::test]
async fn migration__check_constraint__test_add_check_constraint_with_non_existent_table_raises() {
    let mut m = setup().await;
    let r = m
        .apply(|s| s.add_check("refunds", "quantity_check", "quantity > 0"))
        .await;
    // L150 matches Rails' message text, which is not loco-orm's.
    check_err("L147", &r);
}

#[tokio::test]
async fn migration__check_constraint__test_added_check_constraint_ensures_valid_values() {
    let mut m = setup().await;
    m.apply(|s| s.add_check("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check: {e}"));
    let r = m.execute("INSERT INTO trades (quantity) VALUES (-1)").await;
    check_err("L156", &r);
}

#[tokio::test]
async fn migration__check_constraint__test_remove_constraint() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| s.add_check("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check: {e}"));
    check("L242", &checks(&mut m, "trades").await.len());
    m.apply(|s| s.remove_check("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("remove_check: {e}"));
    check("L244", &checks(&mut m, "trades").await.len());
}

#[tokio::test]
async fn migration__check_constraint__test_remove_check_constraint() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_check("trades", "price_check", "price > 0");
        s.add_check("trades", "quantity_check", "quantity > 0");
    })
    .await
    .unwrap_or_else(|e| panic!("add_check: {e}"));
    check("L252", &checks(&mut m, "trades").await.len());
    m.apply(|s| s.remove_check("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("remove_check: {e}"));
    let left = checks(&mut m, "trades").await;
    check("L254", &left.len());
    let first = left.first();
    check("L257", &first.map(|c| c.table.clone()));
    check("L258", &first.map(|c| rails_name("trades", &c.name)));
    check("L263", &first.map(|c| c.expression.clone()));
    // `name: :price_check`: the symbol form of the same removal.
    m.apply(|s| s.remove_check("trades", "price_check", "price > 0"))
        .await
        .unwrap_or_else(|e| panic!("remove_check: {e}"));
    let rest: Vec<String> = checks(&mut m, "trades")
        .await
        .into_iter()
        .map(|c| c.name)
        .collect();
    check("L267", &rest);
}

#[tokio::test]
async fn migration__check_constraint__test_add_constraint_from_change_table_with_options() {
    let mut m = setup().await;
    m.apply(|s| {
        s.change_table("trades", |t| t.check("price_check", "price > 0"));
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let first = checks(&mut m, "trades").await;
    let first = first.first();
    check("L304", &first.map(|c| c.table.clone()));
    check("L305", &first.map(|c| rails_name("trades", &c.name)));
}

/// `CheckConstraintViolationTest`'s setup: `trades` with `price_check`.
async fn violation_setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("trades", |t| {
            t.id();
            t.integer("price").null();
            t.integer("quantity").null();
            t.check("price_check", "price > 0");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn migration__check_constraint__test_check_constraint_violation_on_insert() {
    let m = violation_setup().await;
    let r = m
        .execute("INSERT INTO trades (price, quantity) VALUES (-10, 5)")
        .await;
    check_err("L341", &r);
}

#[tokio::test]
async fn migration__check_constraint__test_check_constraint_violation_on_update() {
    let m = violation_setup().await;
    m.execute("INSERT INTO trades (price, quantity) VALUES (100, 5)")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let r = m.execute("UPDATE trades SET price = -10").await;
    check_err("L349", &r);
}

#[tokio::test]
async fn migration__check_constraint__test_remove_non_existing_check_constraint() {
    let mut m = setup().await;
    let r = m
        .apply(|s| s.remove_check("trades", "nonexistent", "price > 0"))
        .await;
    check_err("L293", &r);
}

#[tokio::test]
async fn migration__check_constraint__test_remove_constraint_from_change_table_with_options() {
    let mut m = setup().await;
    m.apply(|s| s.add_check("trades", "price_check", "price > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check: {e}"));
    m.apply(|s| {
        s.change_table("trades", |t| t.remove_check("price_check", "price > 0"));
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    check("L315", &checks(&mut m, "trades").await.len());
}
