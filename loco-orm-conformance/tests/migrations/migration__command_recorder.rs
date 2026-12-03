//! `migration/command_recorder_test.rb`.
//!
//! Rails' `CommandRecorder` is loco-orm's `Schema`: a migration body records
//! operations and nothing touches the database (§10.1, D72.3). `record :verb,
//! [args]` is the matching `Schema` call; `revert { … }` is `Schema::revert`;
//! `inverse_of` raising `IrreversibleMigration` is `Migrations::check_reversible`
//! failing with `Error::Irreversible`. Recorded commands are projected with
//! `mig::command` (`"drop_table x"` -> `[:drop_table, [:x], nil]`).
use loco_orm::migrate::Schema;
use loco_orm_conformance::mig;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__command_recorder__test_irreversible_commands_raise_exception() {
    let _cx = Cx::new(&[]).await;
    // `@recorder.revert { @recorder.execute "some sql" }`
    let r = mig::check_reversible(|s| s.execute("some sql"));
    check_err("L52", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_record() {
    let _cx = Cx::new(&[]).await;
    // `@recorder.record :create_table, [:system_settings]`
    let mut s = Schema::new();
    s.create_table("system_settings", |t| {
        t.id();
    });
    check("L59", &s.operations().len());
}

#[tokio::test]
async fn migration__command_recorder__test_invert_create_table() {
    let _cx = Cx::new(&[]).await;
    let ops = mig::reverted(|s| {
        s.create_table("system_settings", |t| {
            t.id();
        });
    });
    check("L145", &ops.first().map(|d| mig::command(d)));
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_table_without_a_block_nor_option() {
    let _cx = Cx::new(&[]).await;
    // `inverse_of :drop_table, [:people_reminders]`: `drop_table` without a
    // definition (`drop_table_with`) has no inverse.
    let r = mig::check_reversible(|s| s.drop_table("people_reminders"));
    check_err("L175", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_column() {
    let _cx = Cx::new(&[]).await;
    // `inverse_of :change_column, [:table, :column, :type, {}]`: no `.from(..)`.
    let r = mig::check_reversible(|s| {
        s.change_column("table", "column", |c| {
            c.string();
        });
    });
    check_err("L232", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_enum_value() {
    let _cx = Cx::new(&[]).await;
    let r = mig::check_reversible(|s| s.add_enum_value("dog_breed", "beagle"));
    check_err("L603", &r);
}
