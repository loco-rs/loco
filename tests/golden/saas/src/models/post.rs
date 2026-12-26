use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence)]
    pub title: String,
    pub content: Option<String>,
}

// Finders and changes of state go here.
impl Post {}
