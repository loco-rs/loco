// connection_handler_test.rb:303 `test_connection_specification_name_should_fallback_to_parent`: Rails reads a class's
// connection specification name from its parent and re-points a whole subtree at runtime
// (`klassA.connection_specification_name = "readonly"`). A model's database is an associated const; there is no setter, and
// no class inheritance for it to fall back through.

use loco_orm::model::Model;
use loco_orm::prelude::*;

#[model(table = "entrants")]
pub struct KlassA {
    pub id: Id<KlassA>,
}

fn main() {
    <KlassA as Model>::DATABASE = loco_orm::Base("readonly");
}
