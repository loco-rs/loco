use loco_rs::prelude::*;

use crate::models::user::User;

/// Mark a user's address verified.
///
/// `Record` answers 404 for a missing row before this body runs. Each failure
/// maps to the status that describes it. `Error::string(...)`
/// would render every one of these as a 500 while still compiling and
/// passing clippy — the framework's typed errors are what make the status
/// correct.
pub async fn verify(Record(user): Record<User>) -> Result<Response> {
    if user.email_verified_at.is_some() {
        return bad_request("user is already verified");
    }

    user.mark_verified().await?;

    format::empty_json()
}
