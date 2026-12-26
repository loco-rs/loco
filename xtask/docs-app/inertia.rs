//! `src/inertia.rs` of an app with Inertia pages.

use axum::{extract::FromRequestParts, http::request::Parts};
use loco_rs::prelude::*;

pub struct AppInertia(pub Inertia);

impl FromRequestParts<AppContext> for AppInertia {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, ctx: &AppContext) -> Result<Self, Response> {
        Inertia::from_request_parts(parts, ctx).await.map(Self)
    }
}
