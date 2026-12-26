//! `migration/references_foreign_key_test.rb`.
//!
//! The setup creates `testing_parents`. Rails' `t.references :x, foreign_key:
//! true` is loco-orm's `t.references("x_id", table).foreign_key(true)`; without it neither
//! adds a key. `connection.foreign_keys` is a raw catalog read.
//!
//! `assert_queries_count` is the operation's statement count from
//! `Event::OperationFinished` (`Mig::apply_counted`).
//!
//! The two polymorphic `foreign_key: true` rows are compile-fail cases
//! (`tests/ui/mig_migration__references_foreign_key__*`).
use crate::catx;
use loco_orm_conformance::mig::{self, Mig, Sym};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testing_parents", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `t.references :other, index: { unique: true }` on `testing_parents`: the
/// column and its unique index, without a foreign key.
async fn add_other(m: &mut Mig) {
    m.apply(|s| {
        s.add_column("testing_parents", "other_id", |c| {
            c.bigint().null();
        });
        s.add_index("testing_parents", "other_id").unique();
    })
    .await
    .unwrap_or_else(|e| panic!("other_id: {e}"));
}

/// `[from_table, to_table, column]` for every foreign key, sorted by column.
async fn triples(m: &mut Mig, table: &str) -> Vec<(String, String, String)> {
    let mut fks = catx::foreign_keys(m, table).await;
    fks.sort_by(|a, b| a.column.cmp(&b.column));
    fks.into_iter()
        .map(|f| (f.from_table, f.to_table, f.column))
        .collect()
}

#[tokio::test]
async fn migration__references_foreign_key__test_foreign_keys_can_be_created_with_the_table() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("testing_parent_id", "testing_parents")
                .foreign_key(true)
                .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let fks = catx::foreign_keys(&mut m, "testings").await;
    let fk = fks.first();
    check("L25", &fk.map(|f| f.from_table.clone()));
    check("L26", &fk.map(|f| f.to_table.clone()));
}

#[tokio::test]
async fn migration__references_foreign_key__test_foreign_keys_can_be_created_in_one_query_when_index_is_not_added(
) {
    let mut m = setup().await;
    let counts = m
        .apply_counted(|s| {
            s.create_table("testings", |t| {
                t.id();
                t.references("testing_parent_id", "testing_parents")
                    .foreign_key(true)
                    .null()
                    .index(false);
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
    // One operation: `assert_queries_count(1)` is its statement count.
    check("L38", &counts.iter().sum::<u32>());
}

#[tokio::test]
async fn migration__references_foreign_key__test_no_foreign_key_is_created_by_default() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("testing_parent_id", "testing_parents").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L34", &triples(&mut m, "testings").await);
}

#[tokio::test]
async fn migration__references_foreign_key__test_options_hash_can_be_passed() {
    if known_gap(Dialect::Sqlite, "references-primary-key")
        || known_gap(Dialect::Postgres, "references-primary-key")
    {
        return;
    }
    let mut m = setup().await;
    add_other(&mut m).await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            // `foreign_key: { primary_key: :other_id }`: the key can only be asked for.
            t.references("testing_parent_id", "testing_parents")
                .foreign_key(true)
                .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let fks = m.catalog().foreign_keys("testings").await;
    let fk = fks.iter().find(|k| k.to_table == "testing_parents");
    check("L54", &fk.map(|f| f.primary_key.clone()));
}

#[tokio::test]
async fn migration__references_foreign_key__test_to_table_option_can_be_passed() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("parent_id", "testing_parents")
                .foreign_key(true)
                .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L62", &triples(&mut m, "testings").await);
}

#[tokio::test]
async fn migration__references_foreign_key__test_deferrable_false_option_can_be_passed() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("testing_parent_id", "testing_parents")
                .foreign_key(true)
                .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let fks: Vec<(String, String, String, bool)> = catx::foreign_keys(&mut m, "testings")
        .await
        .into_iter()
        .map(|f| (f.from_table, f.to_table, f.column, f.deferrable.is_some()))
        .collect();
    check("L73", &fks);
}

#[tokio::test]
async fn migration__references_foreign_key__test_deferrable_deferred_option_can_be_passed() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("testing_parent_id", "testing_parents")
                .foreign_key(true)
                .null()
                .deferrable();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let fks: Vec<(String, String, String, Option<Sym>)> = catx::foreign_keys(&mut m, "testings")
        .await
        .into_iter()
        .map(|f| {
            (
                f.from_table,
                f.to_table,
                f.column,
                f.deferrable.as_deref().map(Sym::new),
            )
        })
        .collect();
    check("L93", &fks);
}

#[tokio::test]
async fn migration__references_foreign_key__test_foreign_keys_can_be_created_while_changing_the_table(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.change_table("testings", |t| {
            t.references("testing_parent_id", "testing_parents")
                .foreign_key(true)
                .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let fks = catx::foreign_keys(&mut m, "testings").await;
    let fk = fks.first();
    check("L139", &fk.map(|f| f.from_table.clone()));
    check("L140", &fk.map(|f| f.to_table.clone()));
}

#[tokio::test]
async fn migration__references_foreign_key__test_foreign_keys_are_not_added_by_default_when_changing_the_table(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.change_table("testings", |t| {
            t.references("testing_parent_id", "testing_parents").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    check("L149", &triples(&mut m, "testings").await);
}

#[tokio::test]
async fn migration__references_foreign_key__test_foreign_keys_accept_options_when_changing_the_table(
) {
    if known_gap(Dialect::Sqlite, "references-primary-key")
        || known_gap(Dialect::Postgres, "references-primary-key")
    {
        return;
    }
    let mut m = setup().await;
    add_other(&mut m).await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.change_table("testings", |t| {
            // `foreign_key: { primary_key: :other_id }`: the key can only be asked for.
            t.references("testing_parent_id", "testing_parents")
                .foreign_key(true)
                .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let fks = m.catalog().foreign_keys("testings").await;
    let fk = fks.iter().find(|k| k.to_table == "testing_parents");
    check("L162", &fk.map(|f| f.primary_key.clone()));
}

/// `assert_difference "@connection.foreign_keys('testings').size", -1` around
/// `step`, with the table `testings(testing_parent_id references testing_parents)`.
async fn foreign_key_count_difference(
    step: impl Fn(&mut loco_orm::migrate::Schema) + Send + Sync + 'static,
) -> (Mig, i64) {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("testing_parent_id", "testing_parents")
                .foreign_key(true)
                .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let before = i64::try_from(m.catalog().foreign_keys("testings").await.len())
        .unwrap_or_else(|e| panic!("{e}"));
    m.apply(step).await.unwrap_or_else(|e| panic!("step: {e}"));
    let after = i64::try_from(m.catalog().foreign_keys("testings").await.len())
        .unwrap_or_else(|e| panic!("{e}"));
    (m, after - before)
}

#[tokio::test]
async fn migration__references_foreign_key__test_foreign_key_column_can_be_removed() {
    let (_m, difference) = foreign_key_count_difference(|s| {
        s.remove_reference("testings", "testing_parent_id", "testing_parents")
            .foreign_key(true)
            .null();
    })
    .await;
    check("L179", &difference);
}

#[tokio::test]
async fn migration__references_foreign_key__test_removing_column_removes_foreign_key() {
    let (_m, difference) = foreign_key_count_difference(|s| {
        s.remove_column("testings", "testing_parent_id");
    })
    .await;
    check("L189", &difference);
}

#[tokio::test]
async fn migration__references_foreign_key__test_multiple_foreign_keys_can_be_added_to_the_same_table(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("parent1_id", "testing_parents")
                .foreign_key(true)
                .null();
            t.references("parent2_id", "testing_parents")
                .foreign_key(true)
                .null();
            t.references("self_join_id", "testings")
                .foreign_key(true)
                .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L272", &triples(&mut m, "testings").await);
}

#[tokio::test]
async fn migration__references_foreign_key__test_multiple_foreign_keys_can_be_removed_to_the_selected_one(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("parent1_id", "testing_parents")
                .foreign_key(true)
                .null();
            t.references("parent2_id", "testing_parents")
                .foreign_key(true)
                .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let before = m.catalog().foreign_keys("testings").await.len();
    m.apply(|s| {
        s.remove_reference("testings", "parent1_id", "testing_parents")
            .foreign_key(true)
            .null();
    })
    .await
    .unwrap_or_else(|e| panic!("remove_reference: {e}"));
    let after = m.catalog().foreign_keys("testings").await.len();
    check(
        "L283",
        &(i64::try_from(after).unwrap_or(0) - i64::try_from(before).unwrap_or(0)),
    );
    check("L290", &triples(&mut m, "testings").await);
}

use loco_orm::migrate::OnDelete;

#[tokio::test]
async fn migration__references_foreign_key__test_deferrable_immediate_option_can_be_passed() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("testing_parent_id", "testing_parents")
                .foreign_key(true)
                .null()
                .deferrable_immediate();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let fks: Vec<(String, String, String, Option<Sym>)> = catx::foreign_keys(&mut m, "testings")
        .await
        .into_iter()
        .map(|f| {
            (
                f.from_table,
                f.to_table,
                f.column,
                f.deferrable.as_deref().map(Sym::new),
            )
        })
        .collect();
    check("L83", &fks);
}

#[tokio::test]
async fn migration__references_foreign_key__test_deferrable_and_on_delete_update_option_can_be_passed(
) {
    type Row = (
        String,
        String,
        String,
        Option<Sym>,
        Option<Sym>,
        Option<Sym>,
    );
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("testing_parent_id", "testing_parents")
                .foreign_key(true)
                .null()
                .on_update(OnDelete::Cascade)
                .on_delete(OnDelete::Cascade)
                .deferrable_immediate();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let fks: Vec<Row> = catx::foreign_keys(&mut m, "testings")
        .await
        .into_iter()
        .map(|f| {
            (
                f.from_table,
                f.to_table,
                f.column,
                f.on_delete.as_deref().map(Sym::new),
                f.on_update.as_deref().map(Sym::new),
                f.deferrable.as_deref().map(Sym::new),
            )
        })
        .collect();
    check("L103", &fks);
}

// ---- `if_exists` / `if_not_exists` (D229) ------------------------------------------------

#[tokio::test]
async fn migration__references_foreign_key__test_remove_reference_responds_to_if_exists_option() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.remove_reference("testings", "nonexistent_id", "nonexistents")
            .foreign_key(true)
            .if_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("remove_reference if_exists: {e}"));
    // `assert_nothing_raised` records `nil`: the table is as it was.
    let unchanged = m.catalog().column_names("testings").await == ["id"];
    check("L217", &mig::returned(unchanged, serde_json::Value::Null));
}

#[tokio::test]
async fn migration__references_foreign_key__test_add_reference_responds_to_if_not_exists_option() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("testing_id", "testings").foreign_key(true);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.add_reference("testings", "testing_id", "testings")
            .foreign_key(true)
            .if_not_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("add_reference if_not_exists: {e}"));
    let once = m.catalog().column_names("testings").await == ["id", "testing_id"]
        && m.catalog().foreign_keys("testings").await.len() == 1;
    check(
        "L227",
        &mig::returned(once, mig::altered(m.dialect(), "testings")),
    );
}

// ---- references under a table name prefix or suffix, and `pluralize_table_names` (D229) ---

use loco_orm::migrate::{Migrations, Migrator, TableNames};
use loco_orm_conformance::mig::Step;

/// `CreateDogsMigration`: `dog_owners`, and `dogs` referencing it.
fn dogs() -> Step {
    Step::new(|s| {
        s.create_table("dog_owners", |t| {
            t.id();
        });
        s.create_table("dogs", |t| {
            t.id();
            t.references("dog_owner_id", "dog_owners").foreign_key(true);
        });
    })
}

async fn dog_keys(names: &TableNames, table: &str) -> (Mig, usize) {
    let mut m = Mig::new().await;
    Migrator::new(
        m.db(),
        Migrations::new()
            .table_names(names)
            .add(1, "create_dogs", dogs()),
    )
    .up()
    .await
    .unwrap_or_else(|e| panic!("migrate up: {e}"));
    let keys = m.catalog().foreign_keys(table).await.len();
    (m, keys)
}

#[tokio::test]
async fn migration__references_foreign_key__test_references_foreign_key_with_prefix() {
    if rails_skipped() {
        return;
    }
    let (_m, keys) = dog_keys(&TableNames::new("p_", ""), "p_dogs").await;
    check("L246", &keys);
}

#[tokio::test]
async fn migration__references_foreign_key__test_references_foreign_key_with_suffix() {
    if rails_skipped() {
        return;
    }
    let (_m, keys) = dog_keys(&TableNames::new("", "_s"), "dogs_s").await;
    check("L256", &keys);
}

#[tokio::test]
async fn migration__references_foreign_key__test_foreign_key_methods_respect_pluralize_table_names()
{
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    // `pluralize_table_names = false`: `t.references :testing` points at `testing`, not
    // `testings`. A table is always named in full here.
    m.apply(|s| {
        s.create_table("testing", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.change_table("testing_parents", |t| {
            t.references("testing_id", "testing").foreign_key(true);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let fks = triples(&mut m, "testing_parents").await;
    let fk = fks.first();
    check("L203", &fk.map(|f| f.0.clone()));
    check("L204", &fk.map(|f| f.1.clone()));
    let before = triples(&mut m, "testing_parents").await.len();
    m.apply(|s| {
        s.remove_reference("testing_parents", "testing_id", "testing")
            .foreign_key(true);
    })
    .await
    .unwrap_or_else(|e| panic!("remove_reference: {e}"));
    let after = triples(&mut m, "testing_parents").await.len();
    check(
        "L206",
        &(i64::try_from(after).unwrap() - i64::try_from(before).unwrap()),
    );
}
