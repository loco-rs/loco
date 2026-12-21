//! Which parameter and column names are hidden from logs and the debug page
//! (Rails' `filter_parameters`).

use serde_json::Value;

pub(crate) const FILTERED: &str = "[FILTERED]";

/// Parts of a name that hide its value, matched without regard to case
/// anywhere in the name: Rails' `filter_parameters` defaults.
const PARTS: [&str; 12] = [
    "passw",
    "email",
    "secret",
    "token",
    "_key",
    "crypt",
    "salt",
    "certificate",
    "otp",
    "ssn",
    "cvv",
    "cvc",
];

pub(crate) fn is_filtered(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    PARTS.iter().any(|part| name.contains(part))
}

/// `value` with every filtered member replaced, at any depth.
pub(crate) fn filtered(value: Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(name, value)| {
                    let value = if is_filtered(&name) {
                        Value::String(FILTERED.to_string())
                    } else {
                        filtered(value)
                    };
                    (name, value)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(filtered).collect()),
        other => other,
    }
}

/// A path with the filtered values of its query string replaced.
pub(crate) fn path(path: &str, query: Option<&str>) -> String {
    let Some(query) = query.filter(|q| !q.is_empty()) else {
        return path.to_string();
    };
    let pairs: Vec<String> = query
        .split('&')
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let decoded = url::form_urlencoded::parse(pair.as_bytes())
                .next()
                .map_or_else(String::new, |(name, _)| name.into_owned());
            if is_filtered(&decoded) && !value.is_empty() {
                format!("{name}={FILTERED}")
            } else {
                pair.to_string()
            }
        })
        .collect();
    format!("{path}?{}", pairs.join("&"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn hides_secrets_at_any_depth() {
        assert_eq!(
            filtered(json!({"user": {"Password": "x", "name": "a"}, "items": [{"api_key": 1}]})),
            json!({"user": {"Password": FILTERED, "name": "a"}, "items": [{"api_key": FILTERED}]})
        );
        assert_eq!(
            path("/a", Some("token=abc&page=2")),
            "/a?token=[FILTERED]&page=2"
        );
        assert_eq!(path("/a", None), "/a");
    }
}
