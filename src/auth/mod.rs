#[cfg(feature = "auth")]
pub mod jwt;

#[cfg(feature = "auth")]
mod authentication;
#[cfg(feature = "auth")]
pub mod cookies;
#[cfg(feature = "auth")]
pub(crate) use authentication::asks_for_sign_in;
#[cfg(feature = "auth")]
pub use authentication::{
    AllowUnauthenticated, Authenticated, Authentication, Permitted, RequireAuthentication,
    RequireUser,
};
#[cfg(feature = "auth")]
pub mod session;
#[cfg(feature = "auth")]
pub mod session_store;

#[cfg(feature = "oauth")]
pub mod oauth;
