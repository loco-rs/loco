use loco_rs::prelude::*;

use crate::models::user::User;

/// Mark a user's address verified.
///
/// Each failure maps to the status that describes it. `Error::string(...)`
/// would render every one of these as a 500 while still compiling and
/// passing clippy — the framework's typed errors are what make the status
/// correct.
#[debug_handler]
pub async fn verify(Path(id): Path<i64>) -> Result<Response> {
    // A missing row is `orm::Error::NotFound`, so `?` already answers 404.
    let user = User::find(id).await?;

    if user.email_verified_at.is_some() {
        return bad_request("user is already verified");
    }

    user.mark_verified().await?;

    format::empty_json()
}
