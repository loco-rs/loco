use loco_rs::prelude::*;

pub struct Report;

impl Job for Report {
    type Args = Json<i64>;

    async fn perform(_ctx: &AppContext, _args: Json<i64>) -> Result<()> {
        Ok(())
    }
}
