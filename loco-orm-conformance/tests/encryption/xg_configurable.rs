//! `configurable_test.rb`: the parameters an application filters for its encrypted attributes (D2631).
use loco_orm::encryption::auto_filtered_parameters;
use loco_orm::Encrypted;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

use super::models::Plain;

/// `NamedPirate = Class.new(Pirate) { self.table_name = "pirates" }` with `encrypts :catchphrase`.
#[model(table = "pirates")]
pub struct NamedPirate {
    pub id: Id<NamedPirate>,
    pub catchphrase: Option<Encrypted<Plain>>,
}

#[tokio::test]
async fn encryption__configurable__test_installing_autofiltered_parameters_will_add_the_encrypted_attribute_as_a_filter_parameter_using_the_dot_notation(
) {
    let _cx = Cx::new(&[]).await;
    check_held(
        "L54",
        &["assert_includes"],
        auto_filtered_parameters::<NamedPirate>(&[]) == ["named_pirate.catchphrase"],
    );
}

#[tokio::test]
async fn encryption__configurable__test_exclude_the_installation_of_autofiltered_params() {
    let _cx = Cx::new(&[]).await;
    check(
        "L82",
        &auto_filtered_parameters::<NamedPirate>(&["catchphrase"]),
    );
}
