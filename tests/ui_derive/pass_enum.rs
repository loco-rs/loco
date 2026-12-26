use loco_rs::prelude::*;

#[derive(Debug, thiserror::Error, HttpError)]
pub enum OrderError {
    #[error("order {0} already shipped")]
    #[http(status = 409, code = "order_shipped")]
    Shipped(i32),
    #[error("ledger unavailable")]
    #[http(status = 502)]
    Ledger,
}

fn ship() -> Result<(), OrderError> {
    Err(OrderError::Shipped(1))
}

fn handler() -> loco_rs::Result<()> {
    ship()?;
    Ok(())
}

fn main() {
    assert!(handler().is_err());
    assert_eq!(OrderError::Ledger.code(), "bad_gateway");
}
