use loco_rs::orm;
use ts_rs::TS;

/// A page of results: the items, plus the framework's pagination metadata
/// flattened alongside them.
///
/// The field names are exactly `PagerMeta`'s (`page`, `page_size`,
/// `total_pages`, `total_items`), so an app has one pagination vocabulary
/// whether a handler answers with this typed envelope or with the framework's
/// own `Pager`. Build it with [`Page::from_orm`] rather than by hand — that
/// is what keeps the two in step.
#[derive(serde::Serialize, serde::Deserialize, TS)]
{%- if settings.asset and settings.asset.kind in ["client", "inertia"] %}
#[ts(export, export_to = "../frontend/src/bindings/")]
{%- endif %}
pub struct Page<T: TS> {
    pub items: Vec<T>,
    #[ts(type = "number")]
    pub page: u64,
    #[ts(type = "number")]
    pub page_size: u64,
    #[ts(type = "number")]
    pub total_pages: u64,
    #[ts(type = "number")]
    pub total_items: u64,
}

impl<T: TS> Page<T> {
    /// Build a page from a paginated query (`Query::paginate`), mapping each
    /// model onto its DTO.
    pub fn from_orm<M>(page: orm::Page<M>) -> Self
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

#[derive(serde::Serialize, serde::Deserialize, TS)]
{%- if settings.asset and settings.asset.kind in ["client", "inertia"] %}
#[ts(export, export_to = "../frontend/src/bindings/")]
{%- endif %}
pub struct ApiError {
    pub code: String,
    pub message: String,
    #[ts(type = "unknown")]
    pub details: Option<serde_json::Value>,
}
