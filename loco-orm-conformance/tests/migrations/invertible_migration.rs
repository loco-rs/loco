//! `invertible_migration_test.rb`.
//!
//! A Rails migration's `change` is one `Mig::apply` step; `migrate(:up)` is the
//! step applied and `migrate(:down)` is `revert_last` (the runner inverts what the
//! step recorded). Each test runs on a scratch database, so `teardown`'s table
//! drops are not needed.
use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::mig_rec::Rec;
use loco_orm_conformance::prelude::*;

/// `InvertibleMigration#change`.
fn horses(s: &mut Schema) {
    s.create_table("horses", |t| {
        t.id();
        t.text("content").null();
        t.datetime("remind_at").null();
        t.integer("place_id").null();
        t.big_integer("parent_id").null();
    });
}

/// The check constraints a migration wrote, without loco-orm's `loco_range_*` integer
/// range checks that SQLite columns carry.
async fn user_checks(m: &mut Mig, table: &str) -> Vec<crate::catx::Check> {
    crate::catx::check_constraints(m, table)
        .await
        .into_iter()
        .filter(|c| !c.name.starts_with("loco_range_"))
        .collect()
}

/// `InvertibleMigration.new.migrate(:up)`.
async fn with_horses() -> Mig {
    let mut m = Mig::new().await;
    m.apply(horses)
        .await
        .unwrap_or_else(|e| panic!("horses: {e}"));
    m
}

/// `LegacyMigration`: `self.up` / `self.down`, no `change`.
struct Legacy;

impl Change for Legacy {
    fn up(&self, s: &mut Schema) {
        s.create_table("horses", |t| {
            t.id();
            t.text("content").null();
            t.datetime("remind_at").null();
        });
    }

    fn down(&self, s: &mut Schema) {
        s.drop_table("horses");
    }
}

/// `LegacyMigration.migrate(..)`: a runner holding only that migration.
fn legacy(m: &Mig) -> Migrator<'_> {
    Migrator::new(m.db(), Migrations::new().add(1, "legacy", Legacy))
}

#[tokio::test]
async fn invertible_migration__test_no_reverse() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("horses", |t| {
            t.id();
            t.text("content").null();
            t.datetime("remind_at").null();
        });
        s.remove_column("horses", "content");
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check_err("L268", &m.revert_last().await);
}

#[tokio::test]
async fn invertible_migration__test_exception_on_removing_index_without_column_option() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("horses", |t| {
            t.id();
            t.string("name").null();
            t.string("color").null();
            t.index(["name", "color"]);
            t.index("color");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check(
        "L277",
        &m.catalog().index_exists("horses", &["name", "color"]).await,
    );
    m.apply(|s| {
        s.remove_index("horses", ["name", "color"]);
        s.remove_index("horses", "color");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    check(
        "L281",
        &m.catalog().index_exists("horses", &["name", "color"]).await,
    );
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L284",
        &m.catalog().index_exists("horses", &["name", "color"]).await,
    );
}

#[tokio::test]
async fn invertible_migration__test_migrate_up() {
    let mut m = with_horses().await;
    check("L290", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_down() {
    let mut m = with_horses().await;
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L297", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert() {
    let mut m = with_horses().await;
    // `InvertibleRevertMigration`: `revert { create_table "horses" … }`.
    m.apply(|s| {
        s.revert(|s| {
            s.create_table("horses", |t| {
                t.id();
                t.text("content").null();
                t.datetime("remind_at").null();
            });
        });
    })
    .await
    .unwrap_or_else(|e| panic!("revert up: {e}"));
    check("L305", &m.catalog().table_exists("horses").await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("revert down: {e}"));
    check("L307", &m.catalog().table_exists("horses").await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L309", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_transaction() {
    let mut m = Mig::new().await;
    // `transaction do super end`: the runner already runs a step in a transaction.
    m.apply(horses).await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L365", &m.catalog().table_exists("horses").await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L367", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_change_column_default() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("horses", |t| {
            t.id();
            t.string("name").null().default("Sekitoba");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    let default = m
        .catalog()
        .column("horses", "name")
        .await
        .map(|c| c.default);
    check("L374", &default);
    m.apply(|s| s.change_default("horses", "name", "Sekitoba", "Diomed"))
        .await
        .unwrap_or_else(|e| panic!("change_default: {e}"));
    let default = m
        .catalog()
        .column("horses", "name")
        .await
        .map(|c| c.default);
    check("L379", &default);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    let default = m
        .catalog()
        .column("horses", "name")
        .await
        .map(|c| c.default);
    check("L383", &default);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_drop_table() {
    let mut m = with_horses().await;
    check("L448", &m.catalog().table_exists("horses").await);
    m.apply(|s| {
        s.drop_table_with("horses", |t| {
            t.id();
            t.string("name").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("drop: {e}"));
    check("L452", &m.catalog().table_exists("horses").await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L455", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_legacy_up() {
    let mut m = Mig::new().await;
    legacy(&m).up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L484", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_legacy_down() {
    let mut m = Mig::new().await;
    legacy(&m).up().await.unwrap_or_else(|e| panic!("up: {e}"));
    legacy(&m)
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L490", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_up() {
    let mut m = Mig::new().await;
    legacy(&m).up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L495", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_down() {
    let mut m = Mig::new().await;
    legacy(&m).up().await.unwrap_or_else(|e| panic!("up: {e}"));
    legacy(&m)
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L501", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_add_index_with_name() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("horses", |t| {
            t.id();
            t.string("content").null();
            t.datetime("remind_at").null();
        });
        s.add_index("horses", "content");
    })
    .await
    .unwrap_or_else(|e| panic!("up1: {e}"));
    m.apply(|s| {
        s.add_index("horses", "content").name("horses_index_named");
    })
    .await
    .unwrap_or_else(|e| panic!("up2: {e}"));
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L532",
        &m.catalog().index_exists("horses", &["content"]).await,
    );
    let named = m
        .catalog()
        .indexes("horses")
        .await
        .iter()
        .any(|i| i.name == "horses_index_named");
    check("L534", &named);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_add_index_without_name_on_expression() {
    let mut m = with_horses().await;
    m.apply(|s| {
        s.add_index("horses", ["remind_at", "place_id"]);
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check(
        "L544",
        &m.catalog()
            .index_exists("horses", &["remind_at", "place_id"])
            .await,
    );
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L549",
        &m.catalog()
            .index_exists("horses", &["remind_at", "place_id"])
            .await,
    );
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_add_foreign_key_with_invalid_option() {
    let mut m = with_horses().await;
    m.apply(|s| {
        s.add_foreign_key("horses", "parent_id", "horses", "id");
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check("L589", &m.catalog().foreign_keys("horses").await.len());
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    // `assert_empty`: the list itself, compared with `[]`.
    let remaining: Vec<String> = m
        .catalog()
        .foreign_keys("horses")
        .await
        .into_iter()
        .map(|f| f.to_table)
        .collect();
    check("L592", &remaining);
}

#[tokio::test]
async fn invertible_migration__test_revert_order() {
    let _cx = Cx::new(&[]).await;
    let mut s = Schema::new();
    s.create_table("apples", |t| {
        t.string("name");
    });
    s.revert(|s| {
        s.create_table("bananas", |t| {
            t.string("name");
        });
        s.revert(|s| {
            s.create_table("clementines", |_| {});
            s.create_table("dates", |_| {});
        });
        s.create_table("elderberries", |_| {});
    });
    s.revert(|s| {
        s.create_table("figs", |_| {});
        s.create_table("grapes", |_| {});
    });
    let rec = Rec {
        strings: true,
        keyed: true,
        block: Some(459),
        empty_blocks: false,
        empty_opts: false,
        column_sym: false,
        ty: None,
    };
    let commands: Vec<_> = s.recorded().iter().map(|op| rec.cmd(op)).collect();
    check("L476", &commands);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_change_table() {
    let mut m = with_horses().await;
    // `t.column :name, :string; t.remove :remind_at, type: :datetime` in
    // `change_table`: `TableBuilder::remove` is irreversible (GAPS-PP), so the typed
    // `remove_column_with` gives the same reversible step.
    m.apply(|s| {
        s.add_column("horses", "name", |c| {
            c.string().null();
        });
        s.remove_column_with("horses", "remind_at", |c| {
            c.datetime().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check(
        "L316",
        &m.catalog().column("horses", "remind_at").await.is_some(),
    );
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L318",
        &m.catalog().column("horses", "remind_at").await.is_some(),
    );
}

#[tokio::test]
async fn invertible_migration__test_migrations_can_handle_foreign_keys_to_specific_tables() {
    let mut m = with_horses().await;
    m.apply(|s| {
        s.create_table("developers", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("developers: {e}"));
    // `t.references :owner, foreign_key: { to_table: :developers }`.
    m.apply(|s| {
        s.change_table("horses", |t| {
            t.references("owner_id", "developers").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check(
        "L519",
        &m.catalog().column("horses", "owner_id").await.is_some(),
    );
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L521",
        &m.catalog().column("horses", "owner_id").await.is_some(),
    );
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_add_check_constraint_with_invalid_option() {
    let mut m = with_horses().await;
    // `add_check_constraint :horses, "place_id > 0", invalid: :option`: loco-orm has no
    // free-form options to be invalid, so the constraint is added as named.
    m.apply(|s| {
        s.add_check("horses", "place_id_positive", "place_id > 0");
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    // SQLite also holds loco-orm's own `loco_range_*` integer-range checks.
    check("L601", &user_checks(&mut m, "horses").await.len());
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    let left: Vec<String> = user_checks(&mut m, "horses")
        .await
        .into_iter()
        .map(|c| c.name)
        .collect();
    check("L604", &left);
}
