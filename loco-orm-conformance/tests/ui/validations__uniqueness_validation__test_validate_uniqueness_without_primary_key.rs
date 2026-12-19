// validations/uniqueness_validation_test.rb:582 `abc.dashboard_id = "def"; abc.save!` on a
// model with no primary key raises `UnknownPrimaryKey` ("Cannot validate uniqueness for
// persisted record without primary key"). A `key = none` model is not `Keyed`, so it has no
// `change()` to update one record with.

use loco_orm::prelude::*;

#[model(table_name = "dashboards", primary_key = none)]
pub struct Dashboard {
    #[validate(uniqueness)]
    pub dashboard_id: String,
}

async fn rename(abc: Dashboard, db: &Db) -> Result<Dashboard> {
    abc.change().dashboard_id("def").update(db).await
}

fn main() {}
