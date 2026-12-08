use loco_orm::prelude::*;

#[model(table = "logins", filter_attributes = AttrFilter::name_contains("token"))]
pub struct Login {
    pub id: Id<Login>,
    pub token: Option<String>,
}

fn main() {}
