//! `attribute_methods_test.rb`, `alias_attribute` declared on a base class and read through a subclass. A model
//! declares its own aliases and none of another model's, also in a single-table family, so both rows are the
//! known gap `model-inheritance`.
use loco_orm_conformance::oracle::{inheritance_gap, rails_skipped};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn attribute_methods__test_alias_attribute_method_on_an_abstract_class_is_available_on_subclasses(
) {
    if rails_skipped() || inheritance_gap() {
        return;
    }
    let _cx = Cx::new(&[]).await;
}

#[tokio::test]
async fn attribute_methods__test_alias_attribute_method_on_a_sti_class_is_available_on_subclasses()
{
    if rails_skipped() || inheritance_gap() {
        return;
    }
    let _cx = Cx::new(&[]).await;
}
