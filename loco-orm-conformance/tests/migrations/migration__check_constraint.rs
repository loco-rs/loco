//! `migration/check_constraint_test.rb`.
//!
//! Setup (`check_constraint_test.rb:16`): `trades` and `purchases`, each with an
//! integer `price` and `quantity`. loco-orm names a check as given (D2201)
//! (SPEC §10.3), where Rails keeps the name it was given, so each port strips
//! that prefix before it compares a name. `check_constraints` is a raw catalog
//! read (`catx`). `remove_check_constraint` takes the expression as well as the name, so the
//! removal can be reversed and SQLite can rebuild the table without it.
use crate::catx;
use loco_orm_conformance::mig::{self, Mig};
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
        .filter(|c| !c.name.starts_with("loco_"))
        .collect()
}

/// The constraint's name: Rails uses the name given (`name: :price_check`), and so does loco-orm (D2201).
fn rails_name(_table: &str, name: &str) -> String {
    name.to_owned()
}

#[tokio::test]
async fn migration__check_constraint__test_add_check_constraint_with_non_existent_table_raises() {
    let mut m = setup().await;
    let r = m
        .apply(|s| s.add_check_constraint("refunds", "quantity_check", "quantity > 0"))
        .await;
    // L150 matches Rails' message text, which is not loco-orm's.
    check_err("L147", &r);
}

#[tokio::test]
async fn migration__check_constraint__test_added_check_constraint_ensures_valid_values() {
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    let r = m.execute("INSERT INTO trades (quantity) VALUES (-1)").await;
    check_err("L156", &r);
}

#[tokio::test]
async fn migration__check_constraint__test_remove_constraint() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    check("L242", &checks(&mut m, "trades").await.len());
    m.apply(|s| s.remove_check_constraint("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("remove_check_constraint: {e}"));
    check("L244", &checks(&mut m, "trades").await.len());
}

#[tokio::test]
async fn migration__check_constraint__test_remove_check_constraint() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_check_constraint("trades", "price_check", "price > 0");
        s.add_check_constraint("trades", "quantity_check", "quantity > 0");
    })
    .await
    .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    check("L252", &checks(&mut m, "trades").await.len());
    m.apply(|s| s.remove_check_constraint("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("remove_check_constraint: {e}"));
    let left = checks(&mut m, "trades").await;
    check("L254", &left.len());
    let first = left.first();
    check("L257", &first.map(|c| c.table.clone()));
    check("L258", &first.map(|c| rails_name("trades", &c.name)));
    check("L263", &first.map(|c| c.expression.clone()));
    // `name: :price_check`: the symbol form of the same removal.
    m.apply(|s| s.remove_check_constraint("trades", "price_check", "price > 0"))
        .await
        .unwrap_or_else(|e| panic!("remove_check_constraint: {e}"));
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
        s.change_table("trades", |t| t.check_constraint("price_check", "price > 0"));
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
            t.check_constraint("price_check", "price > 0");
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
        .apply(|s| s.remove_check_constraint("trades", "nonexistent", "price > 0"))
        .await;
    check_err("L293", &r);
}

#[tokio::test]
async fn migration__check_constraint__test_remove_constraint_from_change_table_with_options() {
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint("trades", "price_check", "price > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    m.apply(|s| {
        s.change_table("trades", |t| {
            t.remove_check_constraint("price_check", "price > 0");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    check("L315", &checks(&mut m, "trades").await.len());
}

// ---- reflection rows (D120): `db.schema().check_constraints(..)` -----------------------

use loco_orm::reflect::Reflect;

/// `connection.check_constraints(table)`, read through `db.schema()`; as above only the
/// checks a migration named.
async fn reflected(m: &Mig, table: &str) -> Vec<loco_orm::reflect::DbCheck> {
    m.db()
        .schema()
        .check_constraints(table)
        .await
        .unwrap_or_else(|e| panic!("check_constraints: {e}"))
        .into_iter()
        .filter(|c| c.name.as_deref().is_some_and(|n| !n.starts_with("loco_")))
        .collect()
}

#[tokio::test]
async fn migration__check_constraint__test_add_check_constraint() {
    let m = {
        let mut m = setup().await;
        // Rails derives `chk_rails_<hash>`; loco-orm's `add_check_constraint` takes the name (§10.3), so
        // L110 (the derived name) is not asserted.
        m.apply(|s| s.add_check_constraint("trades", "quantity_check", "quantity > 0"))
            .await
            .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
        m
    };
    let found = reflected(&m, "trades").await;
    check("L106", &found.len());
    check("L109", &found.first().map(|c| c.table.clone()));
    check("L115", &found.first().map(|c| c.expression.clone()));
}

#[tokio::test]
async fn migration__check_constraint__test_add_invalid_check_constraint() {
    if rails_skipped() {
        return;
    }
    // SQLite's branch of the test: `validate: false` is ignored, so the constraint is valid.
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint_not_valid("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint_not_valid: {e}"));
    let found = reflected(&m, "trades").await;
    check("L215", &found.len());
    check("L218", &found.first().map(|c| c.validated));
}

#[tokio::test]
async fn migration__check_constraint__test_check_constraint_exists() {
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    let db = m.db();
    let exists = |table: &'static str, name: &'static str| async move {
        db.schema()
            .check_constraint_name_exists(table, name)
            .await
            .unwrap_or_else(|e| panic!("check_constraint_name_exists: {e}"))
    };
    check("L225", &exists("trades", "quantity_check").await);
    check("L226", &exists("non_trades", "quantity_check").await);
    check("L227", &exists("trades", "other_check").await);
}

#[tokio::test]
async fn migration__check_constraint__test_check_constraints() {
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "check-constraint-pretty",
    ) {
        return;
    }
    // The fixture `products` table declares `products_price_check` itself.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let found = tx
        .schema()
        .check_constraints("products")
        .await
        .unwrap_or_else(|e| panic!("check_constraints: {e}"));
    check("L45", &found.len());
    let first = found.first();
    check("L48", &first.map(|c| c.table.clone()));
    check("L49", &first.and_then(|c| c.name.clone()));
    check("L54", &first.map(|c| c.expression.clone()));
    let postgres = cx.db().dialect() == loco_orm::Dialect::Postgres;
    drop(tx);
    // `Mig` opens its own database, one at a time.
    drop(cx);
    if postgres {
        // A complex expression is read back whole from the catalog.
        let mut m = setup().await;
        m.apply(|s| {
            s.add_check_constraint(
                "trades",
                "price_is_required",
                "CASE WHEN price IS NOT NULL THEN true ELSE false END",
            )
        })
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
        let found = reflected(&m, "trades").await;
        let required = found
            .iter()
            .find(|c| c.name.as_deref() == Some("price_is_required"));
        check_held(
            "L79",
            &["assert_includes"],
            required.is_some_and(|c| c.expression.contains("WHEN price IS NOT NULL")),
        );
    }
}

#[tokio::test]
async fn migration__check_constraint__test_check_constraints_scoped_to_schemas() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    // `assert_no_changes { check_constraints("trades").size }`: the same-named table in
    // another schema, with its own check, is not in `trades`' list.
    let before = checks(&mut m, "trades").await.len();
    let made = m
        .apply(|s| {
            s.create_schema("test_schema");
            s.create_table("test_schema.trades", |t| {
                t.id();
                t.integer("quantity").null();
            });
            s.add_check_constraint("test_schema.trades", "quantity_check", "quantity > 0");
        })
        .await;
    check("L90/0:assert", &made.is_ok());
    check("L90/1:assert_equal", &before);
    let after = checks(&mut m, "trades").await.len();
    check("L90/2:assert", &(before == after));
    // `ensure drop_schema`.
    m.apply(|s| s.drop_schema("test_schema"))
        .await
        .unwrap_or_else(|e| panic!("drop_schema: {e}"));
}

#[tokio::test]
async fn migration__check_constraint__test_not_valid_check_constraint() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    // `Trade.create(quantity: -1)` before the constraint: the row is there already.
    m.execute("INSERT INTO trades (quantity) VALUES (-1)")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    m.apply(|s| s.add_check_constraint_not_valid("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint_not_valid: {e}"));
    // New rows are checked though the existing one is not.
    let r = m.execute("INSERT INTO trades (quantity) VALUES (-1)").await;
    check_err("L167", &r);
}

#[tokio::test]
async fn migration__check_constraint__test_validate_non_existing_check_constraint_raises() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    let r = m
        .apply(|s| s.validate_check_constraint("trades", "quantity_check"))
        .await;
    check_err("L189", &r);
}

#[tokio::test]
async fn migration__check_constraint__test_validate_check_constraint_by_name() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint_not_valid("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint_not_valid: {e}"));
    // `refute_predicate` records the negation of `validated?`.
    check(
        "L174",
        &reflected(&m, "trades").await.first().map(|c| !c.validated),
    );
    m.apply(|s| s.validate_check_constraint("trades", "quantity_check"))
        .await
        .unwrap_or_else(|e| panic!("validate_check_constraint: {e}"));
    check(
        "L177",
        &reflected(&m, "trades").await.first().map(|c| c.validated),
    );
}

#[tokio::test]
async fn migration__check_constraint__test_validated_check_constraint_exists() {
    if rails_skipped() {
        return;
    }
    // `check_constraint_exists?(.., name:, validate: true)`.
    async fn validated_exists(m: &Mig) -> bool {
        reflected(m, "trades").await.iter().any(|c| {
            c.name
                .as_deref()
                .map(|n| rails_name("trades", n))
                .as_deref()
                == Some("quantity_check")
                && c.validated
        })
    }
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint_not_valid("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint_not_valid: {e}"));
    check("L182", &validated_exists(&m).await);
    m.apply(|s| s.validate_check_constraint("trades", "quantity_check"))
        .await
        .unwrap_or_else(|e| panic!("validate_check_constraint: {e}"));
    check("L185", &validated_exists(&m).await);
}

// ---- `if_not_exists` / `if_exists` (D229) ------------------------------------------------

#[tokio::test]
async fn migration__check_constraint__test_add_check_constraint_with_if_not_exists_options() {
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    m.apply(|s| s.add_check_constraint_if_not_exists("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint if_not_exists: {e}"));
    // `assert_nothing_raised` records what `add_check_constraint` returned: nothing when
    // the constraint was there already (PostgreSQL), the rebuilt copy's name (SQLite).
    let one = checks(&mut m, "trades").await.len() == 1;
    check(
        "L122",
        &mig::returned(one, mig::altered(m.dialect(), "trades")),
    );
}

#[tokio::test]
async fn migration__check_constraint__test_removing_check_constraint_with_if_exists_option() {
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    m.apply(|s| s.remove_check_constraint_if_exists("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("remove_check_constraint if_exists: {e}"));
    let none = checks(&mut m, "trades").await.is_empty();
    check(
        "L273",
        &mig::returned(none, mig::altered(m.dialect(), "trades")),
    );
    // The expression form of the same removal: nothing is left to remove, and Rails
    // returns `nil`.
    m.apply(|s| s.remove_check_constraint_if_exists("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("remove_check_constraint if_exists again: {e}"));
    let none = checks(&mut m, "trades").await.is_empty();
    check("L277", &mig::returned(none, serde_json::Value::Null));
    // L285 matches Rails' message text, which is not loco-orm's.
    let r = m
        .apply(|s| s.remove_check_constraint("trades", "quantity_check", "quantity > 0"))
        .await;
    check_err("L281", &r);
    m.apply(|s| s.remove_check_constraint_if_exists("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("remove_check_constraint if_exists last: {e}"));
    let none = checks(&mut m, "trades").await.is_empty();
    check("L287", &mig::returned(none, serde_json::Value::Null));
}

// ---- the schema dump of a check added `NOT VALID` (D229) --------------------------------

/// `dump_table_schema "trades"`.
async fn dump_trades(m: &Mig) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["trades"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn migration__check_constraint__test_schema_dumping_with_validate_false() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint_not_valid("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    let out = dump_trades(&m).await;
    check_match(
        "L199",
        &out,
        r#"s\.add_check_constraint_not_valid\("trades", "quantity_check", "quantity > 0"\);"#,
    );
}

#[tokio::test]
async fn migration__check_constraint__test_schema_dumping_with_validate_true() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| s.add_check_constraint("trades", "quantity_check", "quantity > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    let out = dump_trades(&m).await;
    check_match(
        "L207",
        &out,
        r#"t\.check_constraint\("quantity_check", "quantity > 0"\);"#,
    );
}
