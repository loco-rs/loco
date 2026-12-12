// `JsonValidate` is deprecated; this case is about its trait bound.
#![allow(deprecated)]

use axum::extract::FromRequest;
use loco_rs::controller::extractor::validate::JsonValidate;
use serde::Deserialize;

#[derive(Deserialize)]
struct Params {
    name: String,
}

fn assert_extractor<T: FromRequest<()>>() {}

fn main() {
    // `Params` does not derive `validator::Validate`.
    assert_extractor::<JsonValidate<Params>>();
}
