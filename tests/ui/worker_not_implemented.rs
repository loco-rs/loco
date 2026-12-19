use loco_rs::bgworker::Queue;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Args;

// Not a `BackgroundWorker<Args>`.
struct NotAWorker;

async fn register(queue: &Queue) {
    let _ = queue.register::<Args, _>(NotAWorker).await;
}

fn main() {}
