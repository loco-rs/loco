use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::models::category::Category;

#[derive(Debug, Deserialize, Serialize, Validate)]
pub struct PostParams {
    pub title: String,
    pub body: String,
}

#[derive(Debug, Deserialize)]
pub struct CreatePost {
    pub title: String,
    pub slug: String,
    pub category_id: Id<Category>,
}

pub async fn index() -> Result<Response> {
    format::empty()
}
pub async fn new() -> Result<Response> {
    format::empty()
}
pub async fn show(Path(_id): Path<i64>) -> Result<Response> {
    format::empty()
}
pub async fn edit(Path(_id): Path<i64>) -> Result<Response> {
    format::empty()
}
pub async fn create() -> Result<Response> {
    format::empty()
}
pub async fn update(Path(_id): Path<i64>) -> Result<Response> {
    format::empty()
}
pub async fn destroy(Path(_id): Path<i64>) -> Result<Response> {
    format::empty()
}
pub async fn publish(Path(_id): Path<i64>) -> Result<Response> {
    format::empty()
}
