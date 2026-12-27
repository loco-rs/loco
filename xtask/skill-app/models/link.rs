use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
pub struct Link {
    pub id: Id<Link>,
    pub slug: String,
    pub url: String,
}
