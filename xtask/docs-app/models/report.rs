use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
pub struct Report {
    pub id: Id<Report>,
    pub name: String,
}
