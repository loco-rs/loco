//! `configurable_test.rb`: the parameters an application filters for its encrypted attributes (D2631).
use loco_orm::encryption::auto_filtered_parameters;
use loco_orm::Encrypted;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

use super::models::Plain;

/// `NamedPirate = Class.new(Pirate) { self.table_name = "pirates" }` with `encrypts :catchphrase`.
#[model(table_name = "pirates")]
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

/// `Class.new(Book) { encrypts :isbn }`.
#[model(table_name = "books")]
pub struct IsbnBook {
    pub id: Id<IsbnBook>,
    pub isbn: Option<Encrypted<Plain>>,
}

static DECLARED: std::sync::Mutex<Vec<(&'static str, &'static str)>> =
    std::sync::Mutex::new(Vec::new());

fn remember(table: &'static str, attribute: &'static str) {
    DECLARED.lock().unwrap().push((table, attribute));
}

#[tokio::test]
async fn encryption__configurable__test_can_add_listeners_that_will_get_invoked_when_declaring_encrypted_attributes(
) {
    let _cx = Cx::new(&[]).await;
    loco_orm::encryption::on_encrypted_attribute_declared(remember);
    loco_orm::encryption::declare_encrypted_attributes::<IsbnBook>();
    let declared = DECLARED.lock().unwrap().clone();
    // The listener hears of the model's table (Rails: the anonymous class, `nil`) and the attribute (`:isbn`).
    check_held(
        "L40",
        &["assert_equal"],
        declared.iter().any(|(table, _)| *table == "books"),
    );
    check(
        "L41",
        &loco_orm_conformance::mig::Sym::new(
            declared
                .iter()
                .find(|(t, _)| *t == "books")
                .map_or("", |(_, a)| *a),
        ),
    );
}
