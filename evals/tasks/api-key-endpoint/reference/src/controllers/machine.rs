use loco_rs::prelude::*;

use crate::{models::user::User, views::machine::MachineIdentity};

/// Identify the calling machine client.
///
/// `CurrentUser<User>` is the framework's one way to ask who is calling. With
/// `api_key` in `auth.strategies` it resolves the bearer key through
/// `SessionUser::find_by_api_key`, and rejects an unknown or missing one with
/// 401 before this body runs. Parsing the Authorization header here, or
/// looking the user up by `api_key` in the handler, would reimplement it.
pub async fn whoami(CurrentUser(user): CurrentUser<User>) -> Result<Response> {
    format::json(MachineIdentity::new(&user))
}
