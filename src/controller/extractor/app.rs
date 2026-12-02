//! Extractors for what the app registered on its [`AppContext`]: services in
//! the shared store, the database connection, and typed settings.
//!
//! ```rust,ignore
//! use loco_rs::prelude::*;
//!
//! async fn show(
//!     Db(db): Db,
//!     Settings(settings): Settings<AppSettings>,
//!     Service(pricing): Service<Arc<Pricing>>,
//! ) -> Result<Response> {
//!     // ...
//! }
//! ```
use std::{any::type_name, sync::Arc};

use axum::{
    extract::{FromRef, FromRequestParts},
    http::request::Parts,
};
#[cfg(feature = "with-db")]
use sea_orm::DatabaseConnection;
use serde::de::DeserializeOwned;

use crate::{
    app::{cached_settings, AppContext, SharedStore},
    Error,
};

/// A service the app registered in `ctx.shared_store`, usually in
/// [`Hooks::after_context`](crate::app::Hooks::after_context):
///
/// ```rust,ignore
/// async fn after_context(ctx: AppContext) -> Result<AppContext> {
///     ctx.shared_store.insert(Arc::new(Pricing::new(&ctx)));
///     Ok(ctx)
/// }
///
/// async fn quote(Service(pricing): Service<Arc<Pricing>>) -> Result<Response> { .. }
/// ```
///
/// The value is cloned out of the store on every request, so register an
/// `Arc<YourService>`: the clone is then a reference-count bump.
///
/// A service that was never registered is a programming error: the request
/// fails with a 500, and the log names the missing type.
pub struct Service<T>(pub T);

impl<S, T> FromRequestParts<S> for Service<T>
where
    Arc<SharedStore>: FromRef<S>,
    S: Send + Sync,
    T: Clone + Send + Sync + 'static,
{
    type Rejection = Error;

    // A shared-store lookup, no I/O — see `extractor/auth.rs` for why the
    // `async fn` shape stays anyway.
    #[allow(clippy::unused_async_trait_impl)]
    async fn from_request_parts(_: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let store = Arc::<SharedStore>::from_ref(state);
        store.get::<T>().map(Self).ok_or_else(|| {
            let message = format!(
                "service `{}` is not registered; insert it in Hooks::after_context",
                type_name::<T>()
            );
            tracing::error!("{message}");
            Error::Message(message)
        })
    }
}

/// The database connection, named: `Db(db): Db`.
///
/// The same as `State(db): State<DatabaseConnection>`; the connection is a
/// pool handle, so cloning it per request is cheap.
#[cfg(feature = "with-db")]
pub struct Db(pub DatabaseConnection);

#[cfg(feature = "with-db")]
impl<S> FromRequestParts<S> for Db
where
    DatabaseConnection: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = std::convert::Infallible;

    // See the note on `Service`.
    #[allow(clippy::unused_async_trait_impl)]
    async fn from_request_parts(_: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self(DatabaseConnection::from_ref(state)))
    }
}

/// The config's `settings:` block as `T`, parsed once per process (see
/// [`AppContext::settings`]) and shared as an `Arc<T>`.
///
/// ```rust,ignore
/// #[derive(Debug, Deserialize)]
/// pub struct AppSettings {
///     pub support_email: String,
/// }
///
/// async fn contact(Settings(settings): Settings<AppSettings>) -> Result<Response> {
///     format::text(&settings.support_email)
/// }
/// ```
///
/// Validate the block at boot with `ctx.settings::<AppSettings>()?` in
/// [`Hooks::after_context`](crate::app::Hooks::after_context); otherwise a
/// malformed block surfaces as a 500 on the first request that reads it.
pub struct Settings<T>(pub Arc<T>);

impl<S, T> FromRequestParts<S> for Settings<T>
where
    AppContext: FromRef<S>,
    Arc<SharedStore>: FromRef<S>,
    S: Send + Sync,
    T: DeserializeOwned + Send + Sync + 'static,
{
    type Rejection = Error;

    // See the note on `Service`.
    #[allow(clippy::unused_async_trait_impl)]
    async fn from_request_parts(_: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        // The cached copy needs only the store; the whole context is cloned
        // only for the first parse.
        if let Some(settings) = cached_settings::<T>(&Arc::<SharedStore>::from_ref(state)) {
            return Ok(Self(settings));
        }
        AppContext::from_ref(state).settings::<T>().map(Self)
    }
}
