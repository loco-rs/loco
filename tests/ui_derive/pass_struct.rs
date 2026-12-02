use loco_rs::prelude::*;

#[derive(Debug, thiserror::Error, HttpError)]
#[error("slow down")]
#[http(status = 429, code = "rate_limited", expose = false)]
pub struct RateLimited;

fn main() {
    assert_eq!(RateLimited.code(), "rate_limited");
    assert_eq!(RateLimited.description(), None);
}
