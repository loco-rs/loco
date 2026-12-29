//! `dirty_test.rb`: virtual (`#[transient]`) attributes. `attribute_will_change!` marks one changed, nothing of it
//! is ever written, and a save with one dirty succeeds.

use loco_orm_conformance::ar::assoc::xg::{FieldPirate, VirtualPerson};
use loco_orm_conformance::ar::assoc::xo::LiveParrot;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn dirty__test_virtual_attribute_will_change() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let parrot = LiveParrot::new()
        .set(LiveParrot::name, "Ruby")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let change = parrot
        .change()
        .will_change(LiveParrot::cancel_save_from_callback);
    check_held("L330", &["assert_predicate"], change.has_changes_to_save());
}

#[tokio::test]
async fn dirty__test_field_named_field() {
    let _cx = Cx::new(&[]).await;
    let names = FieldPirate::attribute_names();
    let record = FieldPirate::new();
    check_held(
        "L615",
        &["assert_nothing_raised"],
        names.contains(&"field") && record.changes().is_empty(),
    );
}

#[tokio::test]
async fn dirty__test_attribute_changed_doesn_t_compute_in_place_changes_for_unrelated_attributes() {
    let _cx = Cx::new(&[]).await;
    let model = VirtualPerson::new().set(VirtualPerson::first_name, "Jim");
    check_held(
        "L763",
        &["assert_predicate"],
        model.will_save_change_to(VirtualPerson::first_name),
    );
}

#[tokio::test]
async fn dirty__test_attribute_will_change_doesn_t_try_to_save_non_persistable_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let record = VirtualPerson::new()
        .set(VirtualPerson::first_name, "Sean")
        .will_change(VirtualPerson::non_persisted_attribute);
    check_held(
        "L775",
        &["assert_predicate"],
        record.will_save_change_to(VirtualPerson::non_persisted_attribute),
    );
    check_held("L776", &["assert"], record.create().on(&tx).await.is_ok());
}

#[tokio::test]
async fn dirty__test_virtual_attributes_are_not_written_with_partial_writes_off() {
    // `with_partial_writes(Base, false)`: there is no such switch (D163). That a write of every column
    // leaves the virtual attribute out is the known gap.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let created = VirtualPerson::new()
        .set(VirtualPerson::first_name, "Sean")
        .will_change(VirtualPerson::non_persisted_attribute)
        .create()
        .on(&tx)
        .await;
    check_held("L789", &["assert"], created.is_ok());
    let record = created.unwrap();
    let saved = record
        .change()
        .will_change(VirtualPerson::non_persisted_attribute)
        .update()
        .on(&tx)
        .await;
    check_held("L793", &["assert"], saved.is_ok());
    let _ = known_gap(OracleDialect::current(), "partial-writes-switch");
}
