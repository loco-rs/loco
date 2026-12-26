use loco_rs::prelude::*;

#[derive(Debug, thiserror::Error, HttpError)]
pub enum OrderError {
    #[error("order already shipped")]
    #[http(status = 99)]
    Shipped,
}

fn main() {}
