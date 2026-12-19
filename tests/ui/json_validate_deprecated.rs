//! `JsonValidate<T>` is deprecated in favour of `Valid<Json<T>>`; under
//! `deny(deprecated)` using it fails with the note.
#![deny(deprecated)]

use loco_rs::prelude::*;
use serde::Deserialize;

#[derive(Deserialize, Validate)]
struct Params {
    #[validate(length(min = 1))]
    name: String,
}

async fn handler(JsonValidate(_params): JsonValidate<Params>) -> Result<Response> {
    format::text("ok")
}

fn main() {
    let _ = handler;
}
