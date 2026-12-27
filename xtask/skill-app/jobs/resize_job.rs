use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

pub struct ResizeJob;

#[derive(Debug, Deserialize, Serialize)]
pub struct ResizeArgs {
    pub upload_id: i64,
    pub width: u32,
}

impl Job for ResizeJob {
    type Args = Json<ResizeArgs>;

    async fn perform(_ctx: &AppContext, _args: Json<ResizeArgs>) -> Result<()> {
        Ok(())
    }
}
