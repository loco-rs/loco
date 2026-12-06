use serde::{Deserialize, Serialize};

/// A page of results, in the field names of Loco's own `PagerMeta`.
#[derive(Debug, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: u64,
    pub page_size: u64,
    pub total_pages: u64,
    pub total_items: u64,
}

impl<T> Page<T> {
    /// Maps an ORM page onto the DTO (G8: the field names differ).
    pub fn from_orm<M>(page: loco_rs::orm::Page<M>) -> Self
    where
        T: From<M>,
    {
        Self {
            items: page.items.into_iter().map(T::from).collect(),
            page: page.page,
            page_size: page.per_page,
            total_pages: page.total_pages,
            total_items: u64::try_from(page.total).unwrap_or(0),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}
