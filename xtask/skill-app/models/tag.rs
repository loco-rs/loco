use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}
