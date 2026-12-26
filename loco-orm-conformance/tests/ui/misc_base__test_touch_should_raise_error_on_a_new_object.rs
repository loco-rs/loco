// base_test.rb:1650 `Company.new(..).touch :updated_at` raises ActiveRecordError ("Cannot touch on a
// new or destroyed record object"). `Company::new()` is a create draft, not a stored row, and only a
// stored row has `touch`, so touching a new object does not compile.

use loco_orm::prelude::*;
use loco_orm::Record;

#[model(table_name = "companies")]
pub struct Company {
    pub id: Id<Company>,
    pub name: Option<String>,
    pub rating: Option<i64>,
}

async fn touch(tx: &Transaction<'_>) -> Result<Company> {
    let draft = Company::new().set(Company::rating, 1).set(Company::name, "37signals");
    draft.touch().on(tx).await
}

fn main() {}
// probe-expects: E0599
