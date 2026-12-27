use loco_rs::prelude::*;

pub async fn index(Path(_post_id): Path<i64>) -> Result<Response> {
    format::empty()
}
pub async fn create(Path(_post_id): Path<i64>) -> Result<Response> {
    format::empty()
}
pub async fn show(Path((_post_id, _id)): Path<(i64, i64)>) -> Result<Response> {
    format::empty()
}
