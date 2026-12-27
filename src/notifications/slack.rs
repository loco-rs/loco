//! Slack incoming webhooks.
//!
//! The default payload is a single `text` message in Slack's `mrkdwn`: the
//! title in bold, then the body, the fields as `*name:* value` lines and the
//! URL as a link. Override [`super::Notifier::slack_payload`] to send Block Kit
//! `blocks` instead.

use std::fmt::Write as _;

use serde_json::{json, Value};

use super::{check_status, is_permanent, transport_error, Message, Outcome};
use crate::Result;

/// Escapes the three characters Slack's `mrkdwn` treats as control
/// characters, so user-supplied text cannot inject links or mentions.
#[must_use]
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The default Slack payload for `message`.
#[must_use]
pub fn payload(message: &Message) -> Value {
    let mut text = format!("*{}*", escape(&message.title));
    if let Some(body) = message.body.as_deref().filter(|b| !b.is_empty()) {
        text.push('\n');
        text.push_str(&escape(body));
    }
    for field in &message.fields {
        let _ = write!(
            text,
            "\n*{}:* {}",
            escape(&field.name),
            escape(&field.value)
        );
    }
    if let Some(url) = &message.url {
        // Inside `<url|label>` only `|` and `>` are structural.
        let url = url.replace('>', "%3E").replace('|', "%7C");
        let _ = write!(text, "\n<{url}|Open>");
    }
    json!({ "text": text })
}

pub(super) async fn send(http: &reqwest::Client, url: &str, payload: &Value) -> Result<Outcome> {
    let response = match http.post(url).json(payload).send().await {
        Ok(response) => response,
        Err(err) => return transport_error("slack", err),
    };
    let status = response.status();
    let body = if status.is_success() || is_permanent(status) {
        String::new()
    } else {
        response.text().await.unwrap_or_default()
    };
    check_status("slack webhook", status, || body.chars().take(200).collect())
}

#[cfg(test)]
mod tests {
    use reqwest::StatusCode;

    use super::*;

    #[test]
    fn status_classification() {
        let ok = |code: u16| {
            check_status(
                "slack webhook",
                StatusCode::from_u16(code).unwrap(),
                String::new,
            )
        };
        for code in [200, 204] {
            assert_eq!(ok(code).unwrap(), Outcome::Delivered, "{code}");
        }
        for code in [400, 401, 403, 404, 410, 422] {
            let status = StatusCode::from_u16(code).unwrap();
            assert_eq!(ok(code).unwrap(), Outcome::Rejected(status), "{code}");
        }
        for code in [408, 429, 500, 502, 503] {
            assert!(ok(code).is_err(), "{code} should retry");
        }
    }
}
