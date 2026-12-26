//! What one request did, and how it prints.

use std::{
    borrow::Cow,
    fmt::Write as _,
    net::IpAddr,
    panic::Location,
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::{DateTime, Datelike as _, Timelike as _, Utc};
use serde::{Deserialize, Serialize};

use super::scrub;

/// A duration in milliseconds, to the microsecond.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Millis(u64);

impl Millis {
    pub(super) fn since(started: Instant) -> Self {
        started.elapsed().into()
    }

    #[allow(clippy::cast_precision_loss)]
    pub(super) fn as_f64(self) -> f64 {
        self.0 as f64 / 1000.0
    }

    /// The text of [`Self::as_f64`] in JSON, `1.25` or `2.0`.
    fn write(self, out: &mut Vec<u8>) {
        let (whole, part) = (self.0 / 1000, self.0 % 1000);
        let _ = serde_json::to_writer(&mut *out, &whole);
        out.push(b'.');
        #[allow(clippy::cast_possible_truncation, reason = "each is one digit")]
        let digits = [part / 100, part / 10 % 10, part % 10].map(|digit| b'0' + digit as u8);
        let shown = digits.iter().rposition(|digit| *digit != b'0').unwrap_or(0);
        out.extend_from_slice(&digits[..=shown]);
    }
}

impl From<Duration> for Millis {
    fn from(duration: Duration) -> Self {
        let nanos = duration.as_nanos() + 500;
        Self(u64::try_from(nanos / 1000).unwrap_or(u64::MAX))
    }
}

impl std::ops::AddAssign for Millis {
    fn add_assign(&mut self, other: Self) {
        self.0 = self.0.saturating_add(other.0);
    }
}

impl Serialize for Millis {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.as_f64())
    }
}

impl<'de> Deserialize<'de> for Millis {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        f64::deserialize(deserializer).map(|ms| Self((ms * 1000.0).round() as u64))
    }
}

/// When a request was answered, in UTC to the microsecond.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Stamp(DateTime<Utc>);

impl Stamp {
    pub(super) fn now() -> Self {
        Self(Utc::now())
    }

    /// `"2026-01-01T00:00:00.000000Z"`
    fn write(self, out: &mut Vec<u8>) {
        let (date, time) = (self.0.date_naive(), self.0.time());
        let year = u32::try_from(date.year()).unwrap_or_default();
        // A leap second is a nanosecond above 10^9.
        let micros = time.nanosecond() % 1_000_000_000 / 1000;
        let mut text = *b"\"0000-00-00T00:00:00.000000Z\"";
        for (from, digits, mut value) in [
            (1, 4, year),
            (6, 2, date.month()),
            (9, 2, date.day()),
            (12, 2, time.hour()),
            (15, 2, time.minute()),
            (18, 2, time.second()),
            (21, 6, micros),
        ] {
            for place in text[from..from + digits].iter_mut().rev() {
                *place = b'0' + (value % 10) as u8;
                value /= 10;
            }
        }
        out.extend_from_slice(&text);
    }
}

#[cfg(test)]
impl Serialize for Stamp {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let text = self.0.to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
        serializer.serialize_str(&text)
    }
}

#[cfg(test)]
#[allow(clippy::trivially_copy_pass_by_ref)] // what `skip_serializing_if` calls
fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// One statement a request sent.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SqlEntry {
    /// `Post Load`; `SQL` when no model owns the statement.
    pub name: String,
    pub sql: String,
    /// The bound values as Rails prints them, filtered ones masked.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub binds: String,
    pub ms: Millis,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cached: bool,
    /// `src/controllers/posts.rs:31`: where the program asked for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl SqlEntry {
    /// `Post Load (0.4ms) SELECT .. [["id", 1]] ↳ src/..:31`
    pub(crate) fn line(&self) -> String {
        let mut line = String::new();
        if self.cached {
            line.push_str("CACHE ");
        }
        let _ = write!(
            line,
            "{} ({:.1}ms) {}",
            self.name,
            self.ms.as_f64(),
            self.sql
        );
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
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(Serialize))]
pub struct RequestRecord {
    pub timestamp: Stamp,
    pub level: Cow<'static, str>,
    pub event: Cow<'static, str>,
    pub method: Cow<'static, str>,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_ip: Option<IpAddr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<Arc<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller: Option<Cow<'static, str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Cow<'static, str>>,
    /// `HTML`, `JSON` or `*/*`.
    pub format: Cow<'static, str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
    pub status: u16,
    pub duration_ms: Millis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views_ms: Option<Millis>,
    pub db_ms: Millis,
    pub queries: u32,
    /// Empty when no log wants the text of the statements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sql: Vec<SqlEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub jobs: Vec<Cow<'static, str>>,
    /// How many more jobs it queued than `jobs` lists.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub jobs_left_out: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mails: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The `Debug` form of the error, or the message of a panic: for a `5xx`,
    /// and for a `4xx` where the text of statements is logged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_details: Option<String>,
    /// The errors behind it, outermost first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_causes: Option<String>,
    /// Where the error was raised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_source: Option<String>,
    /// Its text is made when the line needs it.
    #[serde(skip)]
    pub(super) raised: Option<&'static Location<'static>>,
    /// The last statement that failed, of a request that did (`5xx`): without
    /// the values bound to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_sql: Option<String>,
}

impl RequestRecord {
    /// Appends the record to `out` as one JSON object without secrets.
    ///
    /// Filtered parameters and columns were masked when they were recorded.
    /// What a client or an error wrote as free text is searched here, field by
    /// field; names, numbers and what Loco wrote itself are not. Says whether
    /// something was hidden: if not, the line has the texts of the record.
    pub(crate) fn write(&self, out: &mut Vec<u8>) -> serde_json::Result<bool> {
        let from = out.len();
        let mut line = Line { out, hidden: false };
        line.out.extend_from_slice(b"{\"timestamp\":");
        self.timestamp.write(line.out);
        line.word("level", &self.level)?;
        line.word("event", &self.event)?;
        match &self.method {
            method @ Cow::Borrowed(_) => line.word("method", method)?,
            method @ Cow::Owned(_) => line.text("method", method)?,
        }
        line.text("path", &self.path)?;
        if let Some(ip) = &self.remote_ip {
            line.plain("remote_ip", ip)?;
        }
        if let Some(id) = &self.request_id {
            line.text("request_id", id)?;
        }
        if let Some(controller) = &self.controller {
            line.word("controller", controller)?;
        }
        if let Some(action) = &self.action {
            line.word("action", action)?;
        }
        line.word("format", &self.format)?;
        if let Some(params) = &self.params {
            line.text("params", params)?;
        }
        line.plain("status", &self.status)?;
        line.millis("duration_ms", self.duration_ms);
        if let Some(views) = &self.views_ms {
            line.millis("views_ms", *views);
        }
        line.millis("db_ms", self.db_ms);
        line.plain("queries", &self.queries)?;
        if !self.sql.is_empty() {
            line.text("sql", &self.sql)?;
        }
        if !self.jobs.is_empty() {
            line.text("jobs", &self.jobs)?;
        }
        if self.jobs_left_out > 0 {
            line.plain("jobs_left_out", &self.jobs_left_out)?;
        }
        if !self.mails.is_empty() {
            line.text("mails", &self.mails)?;
        }
        for (name, text) in [
            ("error", &self.error),
            ("error_details", &self.error_details),
            ("error_causes", &self.error_causes),
        ] {
            if let Some(text) = text {
                line.text(name, text)?;
            }
        }
        if let Some(source) = &self.error_source {
            line.plain("error_source", source)?;
        }
        if let Some(sql) = &self.error_sql {
            line.text("error_sql", sql)?;
        }
        let mut hidden = line.hidden;
        out.push(b'}');
        // `logger.filter_parameters` names a field of the record itself.
        if crate::logger::filter::current().hides_a_record_field() {
            hidden |= clean(out, from);
        }
        Ok(hidden)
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
        if shown > 0 && self.queries > shown {
            let _ = writeln!(out, "  .. {} more statements", self.queries - shown);
        }
        for job in &self.jobs {
            let _ = writeln!(out, "  Enqueued {job}");
        }
        if self.jobs_left_out > 0 {
            let _ = writeln!(out, "  .. {} more jobs", self.jobs_left_out);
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
            // Where statements are shown, the failed one is above.
            if let Some(sql) = self.error_sql.as_ref().filter(|_| self.sql.is_empty()) {
                let _ = writeln!(out, "  Statement: {sql}");
            }
        }
        let reason = axum::http::StatusCode::from_u16(self.status)
            .ok()
            .and_then(|s| s.canonical_reason())
            .unwrap_or("");
        let _ = write!(
            out,
            "Completed {} {reason} in {:.0}ms (",
            self.status,
            self.duration_ms.as_f64()
        );
        if let Some(views) = self.views_ms {
            let _ = write!(out, "Views: {:.1}ms | ", views.as_f64());
        }
        let _ = write!(
            out,
            "DB: {:.1}ms, {} {}",
            self.db_ms.as_f64(),
            self.queries,
            if self.queries == 1 {
                "query"
            } else {
                "queries"
            }
        );
        if !self.jobs.is_empty() {
            let _ = write!(out, " | Jobs: {}", self.jobs.len() + self.jobs_left_out);
        }
        out.push(')');
        out
    }
}

/// The names a record's line has, also those of its statements.
pub const FIELDS: [&str; 30] = [
    "timestamp",
    "level",
    "event",
    "method",
    "path",
    "remote_ip",
    "request_id",
    "controller",
    "action",
    "format",
    "params",
    "status",
    "duration_ms",
    "views_ms",
    "db_ms",
    "queries",
    "sql",
    "jobs",
    "jobs_left_out",
    "mails",
    "error",
    "error_details",
    "error_causes",
    "error_source",
    "error_sql",
    "name",
    "binds",
    "ms",
    "cached",
    "source",
];

/// Writes the members of a JSON object.
struct Line<'a> {
    out: &'a mut Vec<u8>,
    hidden: bool,
}

impl Line<'_> {
    #[inline]
    fn name(&mut self, name: &str) {
        self.out.extend_from_slice(b",\"");
        self.out.extend_from_slice(name.as_bytes());
        self.out.extend_from_slice(b"\":");
    }

    /// A [`plain`](Self::plain) text that seldom has a character to escape.
    fn word(&mut self, name: &str, value: &str) -> serde_json::Result<()> {
        let escaped = |byte: u8| byte < b' ' || byte == b'"' || byte == b'\\';
        if value.bytes().any(escaped) {
            return self.plain(name, value);
        }
        self.name(name);
        self.out.push(b'"');
        self.out.extend_from_slice(value.as_bytes());
        self.out.push(b'"');
        Ok(())
    }

    /// A value that cannot hold a secret.
    fn plain<T: Serialize + ?Sized>(&mut self, name: &str, value: &T) -> serde_json::Result<()> {
        self.name(name);
        serde_json::to_writer(&mut *self.out, value)
    }

    fn millis(&mut self, name: &str, value: Millis) {
        self.name(name);
        value.write(self.out);
    }

    /// A value that may: it is searched as it is written.
    fn text<T: Serialize + ?Sized>(&mut self, name: &str, value: &T) -> serde_json::Result<()> {
        self.name(name);
        let from = self.out.len();
        serde_json::to_writer(&mut *self.out, value)?;
        self.hidden |= clean(self.out, from);
        Ok(())
    }
}

/// Takes the secrets out of the JSON that `out` has from `from` on. Says
/// whether there were any.
fn clean(out: &mut Vec<u8>, from: usize) -> bool {
    let written = std::str::from_utf8(&out[from..])
        .map_or_else(|_| String::from_utf8_lossy(&out[from..]), Cow::Borrowed);
    let Cow::Owned(clean) = scrub::written(&written) else {
        return false;
    };
    out.truncate(from);
    out.extend_from_slice(clean.as_bytes());
    true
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
    fn a_record_is_written_into_the_room_of_the_last_one() {
        let sql = "SELECT \"posts\".* FROM \"posts\" WHERE \"posts\".\"id\" = $1 ".repeat(6);
        let entry = || SqlEntry {
            name: "Post Load".into(),
            sql: sql.clone(),
            binds: r#"[["id", 1]]"#.into(),
            ms: Millis(1235),
            source: Some("src/controllers/api/posts.rs:31".into()),
            ..SqlEntry::default()
        };
        let mut record = RequestRecord {
            timestamp: Stamp("2026-01-02T03:04:05.000067Z".parse().unwrap()),
            level: "INFO".into(),
            event: "request".into(),
            method: "GET".into(),
            path: "/api/posts/7".into(),
            request_id: Some("0123456789abcdef0123456789abcdef".into()),
            ..RequestRecord::default()
        };
        for _ in 0..5 {
            let mut line = Vec::new();
            record.write(&mut line).unwrap();
            assert_eq!(
                String::from_utf8(line.clone()).unwrap(),
                serde_json::to_string(&record).unwrap()
            );
            line.clear();
            let again = allocation_counter::measure(|| assert!(!record.write(&mut line).unwrap()));
            assert_eq!(again.count_total, 0);
            record.sql.push(entry());
        }
    }

    #[test]
    fn a_line_that_hides_something_says_so() {
        let said = |record: RequestRecord| {
            let mut line = Vec::new();
            let hidden = record.write(&mut line).unwrap();
            let line = String::from_utf8(line).unwrap();
            assert!(!line.contains("hunter2"), "{line}");
            hidden
        };
        let statement = |entry: SqlEntry| RequestRecord {
            sql: vec![entry],
            ..RequestRecord::default()
        };
        assert!(!said(RequestRecord::default()));
        let secret = || r#"password="hunter2-leak""#.to_string();
        for record in [
            RequestRecord {
                path: "/reset?password=hunter2-leak".into(),
                ..RequestRecord::default()
            },
            RequestRecord {
                request_id: Some(secret().into()),
                ..RequestRecord::default()
            },
            RequestRecord {
                params: Some(serde_json::json!({"password": "hunter2-leak"})),
                ..RequestRecord::default()
            },
            statement(SqlEntry {
                sql: secret(),
                ..SqlEntry::default()
            }),
            statement(SqlEntry {
                binds: secret(),
                ..SqlEntry::default()
            }),
            RequestRecord {
                jobs: vec![secret().into()],
                ..RequestRecord::default()
            },
            RequestRecord {
                mails: vec![secret()],
                ..RequestRecord::default()
            },
            RequestRecord {
                error: Some(secret()),
                ..RequestRecord::default()
            },
            RequestRecord {
                error_details: Some(secret()),
                ..RequestRecord::default()
            },
            RequestRecord {
                error_causes: Some(secret()),
                ..RequestRecord::default()
            },
            RequestRecord {
                error_sql: Some(secret()),
                ..RequestRecord::default()
            },
        ] {
            assert!(said(record));
        }
    }

    #[test]
    fn a_duration_is_written_to_the_microsecond() {
        for (nanos, text) in [
            (0, "0.0"),
            (499, "0.0"),
            (500, "0.001"),
            (50_000, "0.05"),
            (1_234_567, "1.235"),
            (1_250_000, "1.25"),
            (2_000_000, "2.0"),
            (61_000_010_000, "61000.01"),
        ] {
            let ms = Millis::from(Duration::from_nanos(nanos));
            let mut out = Vec::new();
            ms.write(&mut out);
            assert_eq!(String::from_utf8(out).unwrap(), text);
            assert_eq!(serde_json::to_string(&ms).unwrap(), text);
            assert_eq!(serde_json::from_str::<Millis>(text).unwrap(), ms);
        }
    }

    #[test]
    fn prints_a_rails_block() {
        let record = RequestRecord {
            method: "PATCH".into(),
            path: "/api/posts/7".into(),
            remote_ip: Some([10, 0, 0, 4].into()),
            request_id: Some("4f1c".into()),
            controller: Some("api/posts".into()),
            action: Some("update".into()),
            format: "JSON".into(),
            params: Some(serde_json::json!({"body": "[FILTERED]"})),
            status: 200,
            duration_ms: Millis(6200),
            views_ms: Some(Millis(200)),
            db_ms: Millis(1300),
            queries: 2,
            sql: vec![
                SqlEntry {
                    name: "Post Load".into(),
                    sql: "SELECT ..".into(),
                    ms: Millis(400),
                    source: Some("src/controllers/api/posts.rs:31".into()),
                    ..SqlEntry::default()
                },
                SqlEntry {
                    name: "Post Update".into(),
                    sql: "UPDATE ..".into(),
                    ms: Millis(900),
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
