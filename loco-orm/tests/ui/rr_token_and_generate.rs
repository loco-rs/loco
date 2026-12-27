// A column has one source for its value on create.
use loco_orm::prelude::*;

fn mine() -> String {
    String::new()
}

#[model(table_name = "rr_widgets")]
pub struct Widget {
    pub id: Id<Widget>,
    #[column(secure_token, generate = mine)]
    pub token: String,
}

fn main() {}
