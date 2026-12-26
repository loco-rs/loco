// Rails' `UnknownPrimaryKey` from `find_signed`: a model with no primary key is not `Keyed`, so
// it has no `find_signed` to call.
use loco_orm::prelude::*;

#[model(table_name = "mateys", primary_key = none)]
pub struct Matey {
    pub pirate_id: Option<i32>,
    pub weight: Option<i32>,
}

async fn find(db: &Db) -> Result<()> {
    Matey::find_signed("this will not be even verified", db).await?;
    Ok(())
}

fn main() {}
