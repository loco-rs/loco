//! The props every page gets.

use axum::{extract::FromRequestParts, http::request::Parts};
use loco_rs::prelude::*;

use crate::models::user::User;

/// `Inertia` with the props of every page that depend on the request, Rails'
/// `inertia_share`. A handler that renders a page takes it in place of
/// `Inertia`: `AppInertia(inertia): AppInertia`.
///
/// Add a prop here and to `sharedPageProps` in `frontend/src/types.ts`. A page
/// reads it with `usePage().props`. One that is the same for every request,
/// such as the app's name, goes in `Hooks::after_context`.
pub struct AppInertia(pub Inertia);

impl FromRequestParts<AppContext> for AppInertia {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, ctx: &AppContext) -> Result<Self, Response> {
        let inertia = Inertia::from_request_parts(parts, ctx).await?;
        let MaybeCurrentUser(user) =
            MaybeCurrentUser::<User>::from_request_parts(parts, ctx).await?;
        let user = user.map(|user| data!({ "email": user.email }));
        Ok(Self(inertia.share("user", user)))
    }
}
