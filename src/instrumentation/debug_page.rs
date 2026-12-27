//! The development page for a server error: the line that raised it, the
//! queries the request ran and the request itself.

use std::fmt::Write as _;

use axum::{
    body::Body,
    extract::Request,
    http::{header, HeaderValue},
    response::Response,
};
use serde_json::{json, Value};

use super::{RequestRecord, State};

/// Lines of source shown around the raising line.
const CONTEXT: usize = 4;
/// The most of a JSON error body kept when `debug` is added to it.
const MAX_BODY: usize = 64 * 1024;

/// Whether the client asked for JSON rather than a page.
pub fn wants_json(req: &Request) -> bool {
    let header = |name| {
        req.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    };
    let accept = header(header::ACCEPT);
    super::request_format(req.headers(), req.uri(), req.extensions()) == "JSON"
        || !accept.contains("text/html")
}

/// The line that raised the error, or else the last query's, and which of the
/// two it is.
fn origin(record: &RequestRecord) -> Option<(&'static str, &str)> {
    if let Some(source) = &record.error_source {
        return Some(("source", source));
    }
    record
        .sql
        .iter()
        .rev()
        .find_map(|entry| entry.source.as_deref())
        .map(|source| ("last_query", source))
}

/// The numbered lines around `file:line`, when the file can be read.
fn snippet(source: &str) -> Vec<(usize, String)> {
    let Some((file, line)) = source.rsplit_once(':') else {
        return Vec::new();
    };
    let (Ok(line), Some(text)) = (line.parse::<usize>(), read_source(file)) else {
        return Vec::new();
    };
    let first = line.saturating_sub(CONTEXT).max(1);
    text.lines()
        .enumerate()
        .map(|(i, text)| (i + 1, text.to_string()))
        .skip(first - 1)
        .take(line + CONTEXT + 1 - first)
        .collect()
}

/// The source file the compiler calls `file`. It names files from the workspace's folder, which
/// is a parent of the current one when the app is a member of a workspace.
fn read_source(file: &str) -> Option<String> {
    std::env::current_dir()
        .ok()?
        .ancestors()
        .find_map(|dir| std::fs::read_to_string(dir.join(file)).ok())
}

fn debug_json(record: &RequestRecord) -> Value {
    let mut debug = json!({
        "exception": record.error,
        "request": {
            "method": record.method,
            "path": record.path,
            "controller": record.controller,
            "action": record.action,
            "params": record.params,
            "request_id": record.request_id,
        },
        "sql": record.sql,
    });
    if let Some((kind, source)) = origin(record) {
        debug[kind] = json!(source);
    }
    debug
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn page(record: &RequestRecord) -> String {
    let title = record.error.as_deref().unwrap_or("Internal Server Error");
    let mut html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{status}</title>\
         <style>body{{font:14px/1.5 sans-serif;margin:2em;color:#222;background:#fff}}\
         h1{{color:#a00;font-size:1.4em}}pre{{background:#f5f5f5;padding:1em;overflow:auto}}\
         .hit{{background:#fdd}}</style></head><body><h1>{title}</h1>",
        status = record.status,
        title = escape(title),
    );
    if let Some((kind, source)) = origin(record) {
        let label = if kind == "source" {
            "Source"
        } else {
            "Last query from"
        };
        let _ = write!(html, "<h2>{label}: {}</h2>", escape(source));
        let lines = snippet(source);
        if !lines.is_empty() {
            let hit = source.rsplit_once(':').and_then(|(_, l)| l.parse().ok());
            html.push_str("<pre>");
            for (number, text) in lines {
                let class = if Some(number) == hit {
                    " class=\"hit\""
                } else {
                    ""
                };
                let _ = writeln!(html, "<span{class}>{number:>5}  {}</span>", escape(&text));
            }
            html.push_str("</pre>");
        }
    }
    let _ = write!(
        html,
        "<h2>Request</h2><pre>{} {}",
        escape(&record.method),
        escape(&record.path)
    );
    if let Some((controller, action)) = record.controller.as_ref().zip(record.action.as_ref()) {
        let _ = write!(html, "\n{}#{}", escape(controller), escape(action));
    }
    if let Some(params) = &record.params {
        let _ = write!(html, "\nparams={}", escape(&params.to_string()));
    }
    let _ = write!(html, "</pre><h2>SQL ({})</h2><pre>", record.queries);
    for entry in &record.sql {
        let _ = writeln!(html, "{}", escape(&entry.line()));
    }
    html.push_str("</pre></body></html>");
    html
}

/// Replace a server error's body: a page for a browser, the usual JSON with a
/// `debug` member for a client that asked for JSON.
pub(super) async fn render(state: &State, json: bool, response: Response) -> Response {
    let (mut parts, body) = response.into_parts();
    let (content_type, body) = if json {
        let original = axum::body::to_bytes(body, MAX_BODY)
            .await
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        let mut body = match original {
            Some(Value::Object(fields)) => Value::Object(fields),
            _ => json!({ "error": "internal_server_error" }),
        };
        body["debug"] = debug_json(&state.record());
        ("application/json", body.to_string())
    } else {
        ("text/html; charset=utf-8", page(&state.record()))
    };
    for name in [
        header::CONTENT_LENGTH,
        header::CONTENT_ENCODING,
        header::ETAG,
    ] {
        parts.headers.remove(name);
    }
    parts
        .headers
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    Response::from_parts(parts, Body::from(body))
}
