use serde::Deserialize;

/// The app's own settings, with the one `recipes/config.md` adds.
#[derive(Debug, Clone, Deserialize)]
pub struct AppSettings {
    pub support_email: String,
    pub trial_days: u32,
}
