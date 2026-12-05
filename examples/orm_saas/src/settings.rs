//! The app's own settings: the `settings:` block of `config/<env>.yaml`.
//!
//! Validated once at boot in `Hooks::after_context` (`ctx.settings::<AppSettings>()?`),
//! then read in handlers with the `Settings<AppSettings>` extractor or in
//! mailers and workers with `ctx.settings::<AppSettings>()?`. Both return the
//! same parsed `Arc<AppSettings>`; nothing re-parses per request.
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct AppSettings {
    /// Where users can reach a human. Shown in outgoing mail and the API.
    pub support_email: String,
}
