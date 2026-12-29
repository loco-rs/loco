use loco_rs::prelude::*;

#[model(crate = loco_rs::orm)]
pub struct Project {
    pub id: Id<Project>,
    pub pid: Uuid,
    pub slack_url: Option<String>,
    pub hook_url: Option<String>,
    pub hook_secret: Option<String>,
}
