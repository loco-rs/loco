// token_for_test.rb:156 `no_pk.find_by_token_for(:parley, ..)` on a model with no primary key raises
// `UnknownPrimaryKey`. A `key = none` model is not `Keyed`: it has no `find_by_token_for`.

use loco_orm::prelude::*;

#[model(table_name = "mateys", primary_key = none)]
pub struct Matey {
    pub name: Option<String>,
}

pub struct Parley;

async fn find(db: &Db) -> Result<Option<Matey>> {
    Matey::find_by_token_for::<Parley, _>("this token will not be checked", db).await
}

fn main() {}
// probe-expects: E0599
