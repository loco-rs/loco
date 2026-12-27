// primary_keys_test.rb:251 `dashboard.id = "1"` on a model with no primary key raises
// `MissingAttributeError`. A `key = none` model has no `id`: the field does not exist.

use loco_orm::prelude::*;

#[model(table_name = "dashboards", primary_key = none)]
pub struct Dashboard {
    pub dashboard_id: String,
}

fn main() {
    let mut dashboard: Dashboard = todo!();
    dashboard.id = "1".to_owned();
}
