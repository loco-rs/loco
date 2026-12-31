//! Signing in from a test, Devise's `sign_in user`.
//!
//! ```rust,ignore (needs an app)
//! use loco_rs::testing::prelude::*;
//!
//! #[tokio::test]
//! async fn shows_the_dashboard() {
//!     let mut app = boot_test::<App>().await.unwrap();
//!     let ann = app.fixture::<User>("ann").await.unwrap();
//!     let session = app.scope(Session::start(&ann, RemoteIP::None, None)).await.unwrap();
//!     sign_in(&mut app.request, &app.ctx, session.token.clone()).await.unwrap();
//!     app.request.get("/dashboard").await.assert_status_ok();
//! }
//! ```

use axum_test::TestServer;

use crate::{app::AppContext, auth::session, Result};

/// Signs `server` in as the user whose session id is `user_id`.
///
/// `user_id` is what
/// [`SessionUser::find_by_session_id`](crate::auth::session::SessionUser::find_by_session_id)
/// receives. Later requests from `server` carry a session for that user, on
/// whichever `auth.session.store` the app uses. Sign out again with
/// `server.clear_cookies()`.
///
/// # Errors
///
/// When the cookie key is unavailable or the server-side session store
/// cannot be written.
pub async fn sign_in(
    server: &mut TestServer,
    ctx: &AppContext,
    user_id: impl Into<String> + Send,
) -> Result<()> {
    for cookie in session::sign_in_cookies(ctx, user_id).await? {
        server.add_cookie(cookie);
    }
    Ok(())
}
