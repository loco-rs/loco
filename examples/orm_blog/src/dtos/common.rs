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
        let page = page.map(T::from);
        Self {
            items: page.items,
            page: page.page,
            page_size: page.page_size,
            total_pages: page.total_pages,
            total_items: page.total_items,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}
