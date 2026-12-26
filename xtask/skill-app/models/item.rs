use loco_rs::prelude::*;

use crate::controllers::posts::PostParams;

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
}

impl Item {
    pub async fn create_from(params: &PostParams) -> ModelResult<Self> {
        Ok(Self::new()
            .set(Self::name, params.title.as_str())
            .create()
            .await?)
    }
}
