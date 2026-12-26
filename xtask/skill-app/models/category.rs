use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
}
