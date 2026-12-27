use loco_rs::prelude::*;

pub async fn register() -> Result<Response> {
    format::empty()
}

pub async fn verify(Path(_token): Path<String>) -> Result<Response> {
    format::empty()
}
