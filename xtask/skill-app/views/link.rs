use serde::Serialize;

use crate::models::links::Link;

#[derive(Debug, Serialize)]
pub struct LinkResponse {
    pub url: String,
}

impl From<&Link> for LinkResponse {
    fn from(link: &Link) -> Self {
        Self {
            url: link.url.clone(),
        }
    }
}
