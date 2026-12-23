use serde::Serialize;

use crate::models::link::Link;

#[derive(Debug, Serialize)]
pub struct LinkView {
    pub url: String,
}

impl From<&Link> for LinkView {
    fn from(link: &Link) -> Self {
        Self {
            url: link.url.clone(),
        }
    }
}
