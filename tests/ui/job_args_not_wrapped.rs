use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Args;

struct ReportJob;

impl Job for ReportJob {
    // Plain values go in `Json<Args>`.
    type Args = Args;

    async fn perform(_ctx: &AppContext, _args: Args) -> Result<()> {
        Ok(())
    }
}

fn main() {}
