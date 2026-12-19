use loco_rs::prelude::*;

#[derive(Debug, thiserror::Error, HttpError)]
pub enum OrderError {
    #[error("order already shipped")]
    #[http(status = 409)]
    Shipped,
    #[error("something else")]
    Other,
}

fn main() {}
