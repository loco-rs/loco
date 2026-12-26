use serde::{Deserialize, Serialize};

use crate::{config::Server, controller::scope};

/// Set the default pagination page size.
pub(crate) const fn default_page_size() -> u64 {
    25
}

/// Set the default pagination page.
pub(crate) const fn default_page() -> u64 {
    1
}

/// Structure representing the pagination query parameters.
/// This struct allows to get the struct parameters from the query parameters.
///
/// A request cannot ask for more than `server.max_page_size` rows (100 unless
/// the config says otherwise): a larger `page_size` is lowered to it. Use
/// [`PaginationUpTo`] for an endpoint that allows more, and
/// `pagination.page_size.min(n)` for one that allows less. A value your code
/// builds is taken as it is.
///
/// # Example
///
/// ```
/// use serde::{Deserialize, Serialize};
/// use loco_rs::prelude::*;
///
/// #[derive(Debug, Deserialize)]
/// pub struct ListQueryParams {
///     pub title: Option<String>,
///     pub content: Option<String>,
///     #[serde(flatten)]
///     pub pagination: PaginationQuery,
/// }
/// ````
#[derive(Debug, Deserialize, Serialize)]
pub struct PaginationQuery {
    #[serde(
        default = "default_page_size",
        rename = "page_size",
        deserialize_with = "deserialize_page_size"
    )]
    pub page_size: u64,
    #[serde(
        default = "default_page",
        rename = "page",
        deserialize_with = "deserialize_pagination_filter"
    )]
    pub page: u64,
}

impl PaginationQuery {
    #[must_use]
    pub fn page(page: u64) -> Self {
        Self {
            page,
            ..Default::default()
        }
    }
}

/// Default implementation for `PaginationQuery`.
impl Default for PaginationQuery {
    fn default() -> Self {
        Self {
            page_size: default_page_size(),
            page: default_page(),
        }
    }
}

/// [`PaginationQuery`] for an endpoint with its own largest `page_size`, in
/// place of `server.max_page_size`.
///
/// ```
/// use loco_rs::prelude::*;
///
/// // `?page_size=5000` gives 1000 rows.
/// pub async fn export(Query(pagination): Query<PaginationUpTo<1000>>) -> String {
///     format!("{} rows of page {}", pagination.page_size, pagination.page)
/// }
/// ```
#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct PaginationUpTo<const MAX: u64>(pub PaginationQuery);

impl<const MAX: u64> std::ops::Deref for PaginationUpTo<MAX> {
    type Target = PaginationQuery;

    fn deref(&self) -> &PaginationQuery {
        &self.0
    }
}

impl<'de, const MAX: u64> Deserialize<'de> for PaginationUpTo<MAX> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Asked {
            #[serde(
                default = "default_page_size",
                deserialize_with = "deserialize_pagination_filter"
            )]
            page_size: u64,
            #[serde(
                default = "default_page",
                deserialize_with = "deserialize_pagination_filter"
            )]
            page: u64,
        }

        let asked = Asked::deserialize(deserializer)?;
        Ok(Self(PaginationQuery {
            page_size: asked.page_size.min(MAX),
            page: asked.page,
        }))
    }
}

/// The page size a request asks for, at most `server.max_page_size`.
fn deserialize_page_size<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let max = scope::context().map_or(Server::DEFAULT_MAX_PAGE_SIZE, |ctx| {
        ctx.config.server.max_page_size
    });
    let asked = deserialize_pagination_filter(deserializer)?;
    Ok(if max == 0 { asked } else { asked.min(max) })
}

/// Deserialize pagination filter from string to u64 following a bug in
/// `serde_urlencoded`.
fn deserialize_pagination_filter<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let s: String = Deserialize::deserialize(deserializer)?;
    s.parse().map_err(serde::de::Error::custom)
}

/// A page of results plus its pagination metadata.
///
/// The `info` field is named `pagination` on the wire. That rename applies to
/// **both** directions: it used to be `rename(serialize = ..)`, so `Pager`
/// serialized to `{"results": .., "pagination": ..}` and then failed to
/// deserialize its own output, reporting a missing `info` field. Nothing else
/// produces that shape, so no wire format changed — only the derive that had
/// been unusable since it was written.
#[derive(Debug, Deserialize, Serialize)]
pub struct Pager<T> {
    pub results: T,

    #[serde(rename = "pagination")]
    pub info: PagerMeta,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct PagerMeta {
    pub page: u64,
    pub page_size: u64,
    pub total_pages: u64,
    pub total_items: u64,
}

impl<T> Pager<T> {
    #[must_use]
    pub const fn new(results: T, meta: PagerMeta) -> Self {
        Self {
            results,
            info: meta,
        }
    }
}

/// A loco-orm page as the response envelope: `Pager::from(page)`, or `page.into()`.
/// The `items` map to `results`; `total_items` and `page_size` carry over.
impl<T> From<loco_orm::Page<T>> for Pager<Vec<T>> {
    fn from(page: loco_orm::Page<T>) -> Self {
        Self {
            results: page.items,
            info: PagerMeta {
                page: page.page,
                page_size: page.page_size,
                total_pages: page.total_pages,
                total_items: page.total_items,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Pager<Vec<i32>> {
        Pager::new(
            vec![1, 2, 3],
            PagerMeta {
                page: 1,
                page_size: 10,
                total_pages: 1,
                total_items: 3,
            },
        )
    }

    /// The wire shape is public API — pin it, so the rename above can never
    /// be "cleaned up" into a different response body.
    #[test]
    fn serializes_to_results_and_pagination() {
        let json = serde_json::to_value(sample()).expect("Pager serializes");
        assert_eq!(
            json,
            serde_json::json!({
                "results": [1, 2, 3],
                "pagination": {
                    "page": 1,
                    "page_size": 10,
                    "total_pages": 1,
                    "total_items": 3
                }
            })
        );
    }

    /// `Pager` derives `Deserialize`, so a client can use it to read a Loco
    /// response. It could not: the serialize-only rename emitted `pagination`
    /// while the deserializer looked for `info`.
    #[test]
    fn deserializes_what_it_serializes() {
        let json = serde_json::to_string(&sample()).expect("Pager serializes");
        let back: Pager<Vec<i32>> =
            serde_json::from_str(&json).expect("Pager should read its own output");

        assert_eq!(back.results, vec![1, 2, 3]);
        assert_eq!(back.info.page, 1);
        assert_eq!(back.info.page_size, 10);
        assert_eq!(back.info.total_pages, 1);
        assert_eq!(back.info.total_items, 3);
    }
}
