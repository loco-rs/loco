//! Hides filtered values in text written by code that does not know the
//! filter: a panic message, an error, a job's last error.
//!
//! Two passes. The names in `logger.filter_parameters` are looked for in the
//! text, as in a log line (`token: "abc"`). Then the values the running
//! request or job received under those names are looked for as they are, which
//! also finds `invalid input syntax for type bigint: "abc"`.

use std::{borrow::Cow, future::Future, sync::Arc};

use serde_json::Value;

use super::{filter, CURRENT};
use crate::logger::filter::FILTERED;

/// A value shorter than this is only replaced between quotes.
const SHORT: usize = 4;
/// A value shorter than this is only replaced as a whole word.
const LONG: usize = 8;

tokio::task_local! {
    /// The values of the filtered arguments of the running job.
    static ARGUMENTS: Arc<[String]>;
}

/// The values `params` holds under filtered names, at any depth, the longest
/// first.
pub fn secrets(params: &Value) -> Vec<String> {
    let mut found = Vec::new();
    collect(params, false, &mut found);
    found.sort_unstable_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    found.dedup();
    found
}

fn collect(value: &Value, hidden: bool, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                collect(value, hidden || filter::is_filtered(name), found);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect(item, hidden, found);
            }
        }
        Value::String(text) if hidden && !text.trim().is_empty() => found.push(text.clone()),
        Value::Number(number) if hidden => found.push(number.to_string()),
        _ => {}
    }
}

/// Runs a job with the values of its filtered arguments known to [`text`].
pub fn with_arguments<F: Future>(
    arguments: &Value,
    job: F,
) -> impl Future<Output = F::Output> + use<F> {
    ARGUMENTS.scope(secrets(arguments).into(), job)
}

/// `text` without the values of filtered names.
pub fn text(text: &str) -> String {
    values(filter_names(text))
}

/// `clean` without the values the running request or job received under
/// filtered names. Free when it received none.
pub fn values(mut clean: String) -> String {
    let _ = ARGUMENTS.try_with(|secrets| replace_all(&mut clean, secrets));
    let _ = CURRENT.try_with(|state| {
        if let Ok(secrets) = state.secrets.try_lock() {
            replace_all(&mut clean, &secrets);
        }
    });
    clean
}

/// `text` without the values of filtered names and of the filtered members of
/// `params`.
pub fn text_about(text: &str, params: &Value) -> String {
    let mut clean = filter_names(text);
    replace_all(&mut clean, &secrets(params));
    clean
}

fn filter_names(text: &str) -> String {
    crate::logger::filter::current().line(text).into_owned()
}

fn replace_all(text: &mut String, secrets: &[String]) {
    for secret in secrets {
        replace(text, secret);
        // As `Debug` or JSON writes it inside a string.
        let escaped = secret.escape_debug().to_string();
        if escaped != *secret {
            replace(text, &escaped);
        }
    }
}

fn replace(text: &mut String, secret: &str) {
    if !text.contains(secret) {
        return;
    }
    let mut clean = String::with_capacity(text.len());
    let mut from = 0;
    for (at, _) in text.match_indices(secret) {
        let (before, after) = (&text[..at], &text[at + secret.len()..]);
        if stands_alone(before, secret, after) {
            clean.push_str(&text[from..at]);
            clean.push_str(FILTERED);
            from = at + secret.len();
        }
    }
    clean.push_str(&text[from..]);
    *text = clean;
}

fn stands_alone(before: &str, secret: &str, after: &str) -> bool {
    let (left, right) = (before.chars().next_back(), after.chars().next());
    let length = secret.chars().count();
    if length >= LONG {
        return true;
    }
    if length < SHORT {
        return matches!(left, Some('"' | '\'' | '`'))
            && matches!(right, Some('"' | '\'' | '`' | '\\'));
    }
    !left.is_some_and(char::is_alphanumeric) && !right.is_some_and(char::is_alphanumeric)
}

/// The message a panic was raised with.
pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> Option<&str> {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
}

/// Makes the process print a panic without the values of filtered names. A
/// panic that holds none goes to the hook already set, unchanged; one that
/// holds some is printed here, because a hook can only be given the raw text.
pub fn filter_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let Some(message) = panic_message(info.payload()) else {
                return previous(info);
            };
            let clean = text(message);
            if clean == message {
                return previous(info);
            }
            let thread = std::thread::current();
            let at = info
                .location()
                .map_or(Cow::Borrowed("unknown location"), |at| {
                    Cow::Owned(at.to_string())
                });
            let backtrace = std::backtrace::Backtrace::capture();
            let trace = match backtrace.status() {
                std::backtrace::BacktraceStatus::Captured => {
                    format!("\nstack backtrace:\n{backtrace}")
                }
                _ => String::new(),
            };
            eprintln!(
                "\nthread '{}' panicked at {at}:\n{clean}{trace}",
                thread.name().unwrap_or("<unnamed>")
            );
        }));
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn debug_output_loses_the_values_of_filtered_names() {
        let clean = filter_names(
            "unexpected Params { name: \"ann\", otp: 123456, token: Token { value: \"t-1\" }, \
             nested: Inner { password: Some(\"p-1\"), page: 2 } }",
        );
        for secret in ["123456", "t-1", "p-1"] {
            assert!(!clean.contains(secret), "{clean}");
        }
        assert!(clean.contains("name: \"ann\""), "{clean}");
        assert!(clean.contains("page: 2"), "{clean}");

        let clean = filter_names("Params {\n    otp: 123456,\n    page: 2,\n}");
        assert!(!clean.contains("123456"), "{clean}");
        assert!(clean.contains("page: 2"), "{clean}");
    }

    #[test]
    fn prose_stays() {
        let text = "token: missing, or the secret is wrong";
        assert_eq!(filter_names(text), text);
    }

    #[test]
    fn values_are_replaced_where_no_name_is_near() {
        let params = json!({
            "secret": "abc-marker-1",
            "pages": [{ "token": "t0k3" }, { "pin_token": 42 }],
            "title": "hello world",
        });
        assert_eq!(
            text_about(
                "bigint: \"abc-marker-1\" t0k3 at0k3b 42 \"42\" hello world",
                &params
            ),
            "bigint: \"[FILTERED]\" [FILTERED] at0k3b 42 \"[FILTERED]\" hello world"
        );
    }

    #[test]
    fn an_escaped_value_is_found() {
        assert_eq!(
            text_about(
                r#"got "a\"quoted\"one""#,
                &json!({ "secret": "a\"quoted\"one" })
            ),
            r#"got "[FILTERED]""#
        );
    }
}
