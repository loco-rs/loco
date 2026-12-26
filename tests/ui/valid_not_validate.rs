use axum::extract::FromRequest;
use loco_rs::prelude::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct Params {
    name: String,
}

fn assert_extractor<T: FromRequest<()>>() {}

fn main() {
    // `Params` does not derive `validator::Validate`.
    assert_extractor::<Valid<Json<Params>>>();
}
