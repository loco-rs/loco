//! What one request did, and how it prints.

use std::{borrow::Cow, fmt::Write as _};

use serde::{Deserialize, Serialize};

/// One statement a request sent.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SqlEntry {
    /// `Post Load`; `SQL` when no model owns the statement.
    pub name: String,
    pub sql: String,
    /// The bound values as Rails prints them, filtered ones masked.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub binds: String,
    pub ms: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cached: bool,
    /// `src/controllers/posts.rs:31`: where the program asked for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Room for a record without its statements: the names of the fields and
/// short values, with a few parameters.
const ROOM: usize = 768;

impl SqlEntry {
    /// `Post Load (0.4ms) SELECT .. [["id", 1]] ↳ src/..:31`
    pub(crate) fn line(&self) -> String {
        let mut line = String::new();
        if self.cached {
            line.push_str("CACHE ");
        }
        let _ = write!(line, "{} ({:.1}ms) {}", self.name, self.ms, self.sql);
        if !self.binds.is_empty() {
            let _ = write!(line, "  {}", self.binds);
        }
        if let Some(source) = &self.source {
            let _ = write!(line, " \u{21b3} {source}");
        }
        if let Some(error) = &self.error {
            let _ = write!(line, " failed: {error}");
        }
        line
    }
}

/// Everything one request did: the object `format: json` writes on one line
/// and the block `format: rails` prints. Not `Clone`: each request writes the
/// one it has.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RequestRecord {
    pub timestamp: String,
    pub level: Cow<'static, str>,
    pub event: Cow<'static, str>,
    pub method: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller: Option<Cow<'static, str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Cow<'static, str>>,
    /// `HTML`, `JSON` or `*/*`.
    pub format: Cow<'static, str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
    pub status: u16,
    pub duration_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views_ms: Option<f64>,
    pub db_ms: f64,
    pub queries: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sql: Vec<SqlEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub jobs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mails: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The `Debug` form of an error that was not the app's (`4xx`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_details: Option<String>,
    /// The errors behind it, outermost first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_causes: Option<String>,
    /// Where the error was raised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_source: Option<String>,
}

impl RequestRecord {
    /// The record on one line. Most fit the room it starts with, so the text
    /// is not moved while it is written.
    pub(crate) fn json(&self) -> serde_json::Result<String> {
        let mut line = Vec::with_capacity(self.room());
        serde_json::to_writer(&mut line, self)?;
        String::from_utf8(line).map_err(serde::ser::Error::custom)
    }

    /// About how long [`json`](Self::json) is.
    fn room(&self) -> usize {
        let sql: usize = self
            .sql
            .iter()
            .map(|entry| (entry.sql.len() + entry.binds.len()) * 5 / 4 + 160)
            .sum();
        let error = [&self.error, &self.error_details, &self.error_causes]
            .into_iter()
            .flatten()
            .map(String::len)
            .sum::<usize>();
        ROOM + sql + error * 5 / 4
    }

    /// The Rails-style block.
    pub(crate) fn block(&self) -> String {
        let mut out = format!("Started {} {}", self.method, self.path);
        if let Some(ip) = &self.remote_ip {
            let _ = write!(out, " for {ip}");
        }
        if let Some(id) = &self.request_id {
            let _ = write!(out, " [req {id}]");
        }
        out.push('\n');
        let processing = self.controller.as_ref().zip(self.action.as_ref());
        if processing.is_some() || self.params.is_some() {
            out.push_str("  Processing");
            if let Some((controller, action)) = processing {
                let _ = write!(out, " by {controller}#{action}");
            }
            let _ = write!(out, " as {}", self.format);
            if let Some(params) = &self.params {
                let _ = write!(out, " params={params}");
            }
            out.push('\n');
        }
        for entry in &self.sql {
            let _ = writeln!(out, "  {}", entry.line());
        }
        let shown = u32::try_from(self.sql.len()).unwrap_or(u32::MAX);
        if self.queries > shown {
            let _ = writeln!(out, "  .. {} more statements", self.queries - shown);
        }
        for job in &self.jobs {
            let _ = writeln!(out, "  Enqueued {job}");
        }
        for mail in &self.mails {
            let _ = writeln!(out, "  {mail}");
        }
        if let Some(error) = &self.error {
            let _ = write!(out, "  Error: {error}");
            if let Some(source) = &self.error_source {
                let _ = write!(out, " \u{21b3} {source}");
            }
            out.push('\n');
            if let Some(causes) = &self.error_causes {
                let _ = writeln!(out, "  Caused by: {causes}");
            }
            if let Some(details) = &self.error_details {
                let _ = writeln!(out, "  Details: {details}");
            }
        }
        let reason = axum::http::StatusCode::from_u16(self.status)
            .ok()
            .and_then(|s| s.canonical_reason())
            .unwrap_or("");
        let _ = write!(
            out,
            "Completed {} {reason} in {:.0}ms (",
            self.status, self.duration_ms
        );
        if let Some(views) = self.views_ms {
            let _ = write!(out, "Views: {views:.1}ms | ");
        }
        let _ = write!(
            out,
            "DB: {:.1}ms, {} {}",
            self.db_ms,
            self.queries,
            if self.queries == 1 {
                "query"
            } else {
                "queries"
            }
        );
        if !self.jobs.is_empty() {
            let _ = write!(out, " | Jobs: {}", self.jobs.len());
        }
        out.push(')');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a type is `Clone`: the inherent constant wins where it exists.
    struct Copies<T>(std::marker::PhantomData<T>);
    trait Once {
        const CLONE: bool = false;
    }
    impl<T> Once for Copies<T> {}
    #[allow(dead_code)]
    impl<T: Clone> Copies<T> {
        const CLONE: bool = true;
    }

    #[test]
    fn a_record_is_never_copied() {
        const { assert!(Copies::<String>::CLONE) };
        const { assert!(!Copies::<RequestRecord>::CLONE) };
        const { assert!(!Copies::<SqlEntry>::CLONE) };
    }

    #[test]
    fn a_record_is_written_without_growing() {
        let sql = "SELECT \"posts\".* FROM \"posts\" WHERE \"posts\".\"id\" = $1 ".repeat(6);
        let entry = || SqlEntry {
            name: "Post Load".into(),
            sql: sql.clone(),
            binds: r#"[["id", 1]]"#.into(),
            ms: 1.234_567_890_123,
            source: Some("src/controllers/api/posts.rs:31".into()),
            ..SqlEntry::default()
        };
        let mut record = RequestRecord {
            timestamp: "2026-01-01T00:00:00.000000Z".into(),
            level: "INFO".into(),
            event: "request".into(),
            method: "GET".into(),
            path: "/api/posts/7".into(),
            request_id: Some("0123456789abcdef0123456789abcdef".into()),
            ..RequestRecord::default()
        };
        for _ in 0..5 {
            let room = record.room();
            let line = record.json().unwrap();
            assert_eq!(line, serde_json::to_string(&record).unwrap());
            assert!(line.len() <= room, "{} > {room}", line.len());
            record.sql.push(entry());
        }
    }

    #[test]
    fn prints_a_rails_block() {
        let record = RequestRecord {
            method: "PATCH".into(),
            path: "/api/posts/7".into(),
            remote_ip: Some("10.0.0.4".into()),
            request_id: Some("4f1c".into()),
            controller: Some("api/posts".into()),
            action: Some("update".into()),
            format: "JSON".into(),
            params: Some(serde_json::json!({"body": "[FILTERED]"})),
            status: 200,
            duration_ms: 6.2,
            views_ms: Some(0.2),
            db_ms: 1.3,
            queries: 2,
            sql: vec![
                SqlEntry {
                    name: "Post Load".into(),
                    sql: "SELECT ..".into(),
                    ms: 0.4,
                    source: Some("src/controllers/api/posts.rs:31".into()),
                    ..SqlEntry::default()
                },
                SqlEntry {
                    name: "Post Update".into(),
                    sql: "UPDATE ..".into(),
                    ms: 0.9,
                    ..SqlEntry::default()
                },
            ],
            jobs: vec!["NotifyCommentersJob (post 7)".into()],
            ..RequestRecord::default()
        };
        assert_eq!(
            record.block(),
            "Started PATCH /api/posts/7 for 10.0.0.4 [req 4f1c]\n  \
             Processing by api/posts#update as JSON params={\"body\":\"[FILTERED]\"}\n  \
             Post Load (0.4ms) SELECT .. \u{21b3} src/controllers/api/posts.rs:31\n  \
             Post Update (0.9ms) UPDATE ..\n  \
             Enqueued NotifyCommentersJob (post 7)\n\
             Completed 200 OK in 6ms (Views: 0.2ms | DB: 1.3ms, 2 queries | Jobs: 1)"
        );
    }
}
