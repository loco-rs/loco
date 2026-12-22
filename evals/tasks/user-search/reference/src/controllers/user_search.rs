use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{models::user::User, views::user_search::UserSummary};

/// What this endpoint reads from the `settings:` block.
#[derive(Debug, Default, Deserialize)]
pub struct SearchSettings {
    #[serde(default)]
    pub user_search: UserSearch,
}

#[derive(Debug, Deserialize)]
pub struct UserSearch {
    pub page_size: u64,
}

/// Page size when `settings.user_search` is absent from config.
impl Default for UserSearch {
    fn default() -> Self {
        Self { page_size: 25 }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SearchParams {
    #[serde(default)]
    pub q: String,
    #[serde(default = "default_page")]
    pub page: u64,
}

const fn default_page() -> u64 {
    1
}

/// Search users by name or email.
///
/// `CurrentUser<User>` is what makes this endpoint authenticated: a signed-out
/// request is rejected with 401 before this body runs, so there is no "if not
/// logged in" branch to forget.
#[debug_handler]
pub async fn search(
    State(_ctx): State<AppContext>,
    CurrentUser(_user): CurrentUser<User>,
    Settings(settings): Settings<SearchSettings>,
    Query(params): Query<SearchParams>,
) -> Result<Response> {
    // Page size is configuration, not a literal in the handler.
    let pagination = PaginationQuery {
        page: params.page,
        page_size: settings.user_search.page_size,
    };

    let results = User::search(&params.q, &pagination).await?;

    format::json(UserSummary::page(results))
}
