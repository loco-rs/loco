// Rails' `MinimumLengthError`: a secure token is at least 24 characters.
use loco_orm::prelude::*;

#[model(table_name = "rr_widgets")]
pub struct Widget {
    pub id: Id<Widget>,
    #[column(secure_token(length = 12))]
    pub token: String,
}

fn main() {}
