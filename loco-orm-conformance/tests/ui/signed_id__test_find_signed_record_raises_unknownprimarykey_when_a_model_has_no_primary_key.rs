// signed_id_test.rb:65 `Matey.find_signed(token)` on a model with no primary key raises
// `UnknownPrimaryKey`. A `key = none` model is not `Keyed`: it has no `find_signed`.

use loco_orm::prelude::*;

#[model(table_name = "mateys", primary_key = none)]
pub struct Matey {
    pub name: Option<String>,
}

async fn find(db: &Db) -> Result<Option<Matey>> {
    Matey::find_signed("token", db).await
}

fn main() {}
// probe-expects: E0599
