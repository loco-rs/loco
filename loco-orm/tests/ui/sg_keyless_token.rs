// Rails' `UnknownPrimaryKey` from `find_by_token_for`: a keyless model cannot declare a token.
use loco_orm::prelude::*;
use loco_orm::token_for;

#[model(table_name = "mateys", primary_key = none)]
pub struct Matey {
    pub pirate_id: Option<i32>,
    pub weight: Option<i32>,
}

token_for!(pub Parley for Matey = "parley");

fn main() {}
