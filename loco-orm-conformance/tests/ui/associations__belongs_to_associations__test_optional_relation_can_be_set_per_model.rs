// belongs_to_associations_test.rb:120 `optional_relation_can_be_set_per_model`: one model is
// `valid?` without a company (`belongs_to_required_by_default = false`), the other is not (`= true`).
// Optional is the field's type, per model: `Option<Id<Company>>` creates without a company,
// `Id<Company>` does not compile without one.

use loco_orm::prelude::*;

#[model(table_name = "companies")]
pub struct Company {
    pub id: Id<Company>,
}

#[model(table_name = "accounts")]
#[belongs_to(company: Company)]
pub struct FirstModel {
    pub id: Id<FirstModel>,
    pub company_id: Option<Id<Company>>,
}

#[model(table_name = "accounts")]
#[belongs_to(company: Company)]
pub struct SecondModel {
    pub id: Id<SecondModel>,
    pub company_id: Id<Company>,
}

async fn create(db: &Db) -> Result<(FirstModel, SecondModel)> {
    let first = FirstModel::create(NewFirstModel { company_id: None }).on(db).await?;
    let second = SecondModel::create(NewSecondModel {}).on(db).await?;
    Ok((first, second))
}

fn main() {}
