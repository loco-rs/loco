//! The `SharedStore<T>` extractor is deprecated in favour of `Service<T>`;
//! under `deny(deprecated)` using it fails with the note.
#![deny(deprecated)]

use loco_rs::prelude::*;

#[derive(Clone)]
struct Pricing;

async fn handler(SharedStore(_pricing): SharedStore<Pricing>) -> Result<Response> {
    format::text("ok")
}

fn main() {
    let _ = handler;
}
