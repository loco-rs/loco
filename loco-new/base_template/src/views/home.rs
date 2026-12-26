use serde::{Deserialize, Serialize};

impl HomeResponse {
    #[must_use]
    pub fn new(app_name: &str, support_email: &str) -> Self {
        Self {
            app_name: app_name.to_string(),
            support_email: support_email.to_string(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[allow(clippy::module_name_repetitions)]
pub struct HomeResponse {
    pub app_name: String,
    pub support_email: String,
}
