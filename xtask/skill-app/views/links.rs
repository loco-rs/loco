use serde::Serialize;

use crate::models::link::Link;

#[derive(Debug, Serialize)]
pub struct LinkView {
    pub url: String,
}

impl LinkView {
    #[must_use]
    pub fn new(link: &Link) -> Self {
        Self {
            url: link.url.clone(),
        }
    }
}
