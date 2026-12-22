use loco_rs::{app::AppContext, bgworker::BackgroundWorker, Result};
use serde::Deserialize;

// Does not derive `Serialize`.
#[derive(Deserialize)]
struct Args;

struct Worker;

#[async_trait::async_trait]
impl BackgroundWorker<Args> for Worker {
    fn build(_ctx: &AppContext) -> Self {
        Self
    }

    async fn perform(&self, _args: Args) -> Result<()> {
        Ok(())
    }
}

fn main() {}
