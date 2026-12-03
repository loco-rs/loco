//! SQL capture and the §5.4 comparison.
//!
//! loco-orm has no public `to_sql` (planned, deferred with `explain`), so the
//! harness runs the query and records what reached the driver: sqlx emits every
//! statement as a `sqlx::query` tracing event, and a process-wide subscriber keeps
//! the ones sent while [`capture`] runs. Binds are not part of that text, so the
//! captured statements carry placeholders where Rails inlines literals.

use std::future::Future;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use tracing_core::field::{Field, Visit};
use tracing_core::span::{Attributes, Id, Record};
use tracing_core::subscriber::{Interest, Subscriber};
use tracing_core::{Event, LevelFilter, Metadata};

/// Statements captured by [`capture`], in the order they were sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sql {
    /// The statement texts, transaction control left out.
    pub statements: Vec<String>,
}

impl Sql {
    /// The single statement.
    ///
    /// # Panics
    /// When there was not exactly one; the message lists them.
    #[must_use]
    pub fn only(&self) -> &str {
        match self.statements.as_slice() {
            [one] => one,
            all => panic!(
                "oracle: expected exactly one captured statement, got {}: {all:#?}\n\
                 use `sql.nth(i)` to pick one",
                all.len()
            ),
        }
    }

    /// The `i`-th captured statement (0-based), as its own `Sql`.
    ///
    /// # Panics
    /// When fewer than `i + 1` statements were captured.
    #[must_use]
    pub fn nth(&self, i: usize) -> Self {
        let s = self
            .statements
            .get(i)
            .unwrap_or_else(|| panic!("oracle: no statement {i}; captured {:#?}", self.statements));
        Self {
            statements: vec![s.clone()],
        }
    }
}

static BUFFER: Mutex<Option<Vec<String>>> = Mutex::new(None);

fn buffer() -> MutexGuard<'static, Option<Vec<String>>> {
    BUFFER.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Capture;

impl Capture {
    fn wanted(meta: &Metadata<'_>) -> bool {
        meta.target() == "sqlx::query"
    }
}

impl Subscriber for Capture {
    fn register_callsite(&self, meta: &'static Metadata<'static>) -> Interest {
        if Self::wanted(meta) {
            Interest::always()
        } else {
            Interest::never()
        }
    }

    fn enabled(&self, meta: &Metadata<'_>) -> bool {
        Self::wanted(meta)
    }

    fn max_level_hint(&self) -> Option<LevelFilter> {
        Some(LevelFilter::TRACE)
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        if buffer().is_none() {
            return;
        }
        let mut v = Fields::default();
        event.record(&mut v);
        // sqlx puts the whole text in `db.statement` when `summary` is shortened.
        let text = if v.statement.trim().is_empty() {
            v.summary
        } else {
            v.statement
        };
        let text = text.trim().to_owned();
        if !text.is_empty()
            && !is_transaction_control(&text)
            && let Some(buf) = buffer().as_mut()
        {
            buf.push(text);
        }
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

#[derive(Default)]
struct Fields {
    summary: String,
    statement: String,
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "summary" => value.clone_into(&mut self.summary),
            "db.statement" => value.clone_into(&mut self.statement),
            _ => {}
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if matches!(field.name(), "summary" | "db.statement") {
            let s = format!("{value:?}");
            let s = s
                .trim_matches('"')
                .replace("\\n", "\n")
                .replace("\\\"", "\"");
            self.record_str(field, &s);
        }
    }
}

fn is_transaction_control(sql: &str) -> bool {
    let first = sql
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    matches!(
        first.as_str(),
        "BEGIN" | "COMMIT" | "ROLLBACK" | "SAVEPOINT" | "RELEASE" | "START" | "END"
    )
}

/// Install the process-wide capture subscriber (idempotent). [`crate::db::Cx`]
/// calls it before anything connects.
///
/// # Panics
/// When another global tracing subscriber is already installed.
pub fn install() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        // Another global subscriber would hide sqlx's events from the harness.
        tracing_core::dispatcher::set_global_default(tracing_core::Dispatch::new(Capture))
            .unwrap_or_else(|_| panic!("oracle: a global tracing subscriber is already set"));
    });
}

/// Run `fut` and return its output together with the statements it sent.
pub async fn capture<F: Future>(fut: F) -> (F::Output, Sql) {
    install();
    *buffer() = Some(Vec::new());
    let out = fut.await;
    // The SQLite worker logs a statement when its iterator drops, which can trail
    // the last row by a moment; let it land.
    for _ in 0..4 {
        tokio::task::yield_now().await;
    }
    let statements = buffer().take().unwrap_or_default();
    (out, Sql { statements })
}

// ---- §5.4 normalisation ------------------------------------------------------

/// One SQL token after normalisation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tok {
    /// A keyword or bare identifier, upper-cased.
    Word(String),
    /// A quoted identifier (`"x"` or `` `x` ``), case kept.
    Ident(String),
    /// A string literal's content.
    Str(String),
    /// A numeric literal, as written.
    Num(String),
    /// `?`, `$n` or `:name`.
    Placeholder,
    /// Punctuation or an operator.
    Op(String),
}

impl Tok {
    /// Is this a literal value a bind may stand for?
    #[must_use]
    pub fn is_literal(&self) -> bool {
        match self {
            Self::Str(_) | Self::Num(_) => true,
            Self::Word(w) => matches!(w.as_str(), "NULL" | "TRUE" | "FALSE"),
            _ => false,
        }
    }
}

/// Tokenise and normalise: whitespace, keyword case, quote style and placeholder
/// style no longer matter.
#[must_use]
pub fn tokens(sql: &str) -> Vec<Tok> {
    let c: Vec<char> = sql.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch == '-' && c.get(i + 1) == Some(&'-') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '\'' || ch == '"' || ch == '`' {
            let mut s = String::new();
            i += 1;
            while i < c.len() {
                if c[i] == ch {
                    if c.get(i + 1) == Some(&ch) {
                        s.push(ch);
                        i += 2;
                        continue;
                    }
                    break;
                }
                s.push(c[i]);
                i += 1;
            }
            i += 1;
            out.push(if ch == '\'' {
                Tok::Str(s)
            } else {
                Tok::Ident(s)
            });
        } else if ch.is_ascii_digit() {
            let st = i;
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '.' || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Num(c[st..i].iter().collect()));
        } else if ch == '?' {
            i += 1;
            out.push(Tok::Placeholder);
        } else if (ch == '$' || ch == ':')
            && c.get(i + 1)
                .is_some_and(|n| n.is_ascii_alphanumeric() || *n == '_')
            && !(ch == ':' && c.get(i + 1) == Some(&':'))
        {
            i += 1;
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Placeholder);
        } else if ch.is_alphabetic() || ch == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$') {
                i += 1;
            }
            out.push(Tok::Word(
                c[st..i].iter().collect::<String>().to_uppercase(),
            ));
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            if matches!(two.as_str(), "<=" | ">=" | "<>" | "!=" | "||" | "::" | "->") {
                out.push(Tok::Op(two));
                i += 2;
            } else {
                out.push(Tok::Op(ch.to_string()));
                i += 1;
            }
        }
    }
    out
}

/// The normalised form, for messages.
#[must_use]
pub fn render(toks: &[Tok]) -> String {
    toks.iter()
        .map(|t| match t {
            Tok::Word(w) | Tok::Num(w) | Tok::Op(w) => w.clone(),
            Tok::Ident(s) => format!("\"{s}\""),
            Tok::Str(s) => format!("'{}'", s.replace('\'', "''")),
            Tok::Placeholder => "?".into(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Does `hay` contain `needle` as a contiguous run? (Arel fragments.)
#[must_use]
pub fn contains(hay: &[Tok], needle: &[Tok]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// Is the recorded SQL a fragment (a node that is not a whole statement)?
///
/// Leading parentheses are looked through: Arel wraps a set operation as
/// `( SELECT … UNION SELECT … )`, a statement, and a grouping as
/// `( a OR b )`, a fragment.
#[must_use]
pub fn is_fragment(toks: &[Tok]) -> bool {
    let first = toks.iter().find(|t| !matches!(t, Tok::Op(o) if o == "("));
    !matches!(
        first,
        Some(Tok::Word(w)) if matches!(w.as_str(), "SELECT" | "INSERT" | "UPDATE" | "DELETE" | "WITH")
    )
}

/// The closed list of §5.4 `equivalent` reasons, each with the structural check
/// that must hold between the two token streams.
///
/// `reason` is one reason or several joined by `+`
/// (`redundant-parentheses+bind-vs-literal`): the token-dropping reasons
/// (parentheses, `AS`, `ASC`) are applied to both sides first, then
/// `bind-vs-literal`, if named, compares what is left. With `fragment` set (an Arel
/// node that is not a whole statement), the check holds when it holds against some
/// contiguous run of `loco`. `None` when a reason is not on the list.
#[must_use]
pub fn reason_holds(reason: &str, rails: &[Tok], loco: &[Tok], fragment: bool) -> Option<bool> {
    let mut drop_paren = false;
    let mut drop_words: Vec<&str> = Vec::new();
    let mut bind = false;
    for r in reason.split('+') {
        match r.trim() {
            "redundant-parentheses" => drop_paren = true,
            "explicit-as" => drop_words.push("AS"),
            "explicit-asc" => drop_words.push("ASC"),
            "bind-vs-literal" => bind = true,
            _ => return None,
        }
    }
    let keep = |t: &&Tok| match t {
        Tok::Op(o) => !(drop_paren && (o == "(" || o == ")")),
        Tok::Word(w) => !drop_words.contains(&w.as_str()),
        _ => true,
    };
    let r: Vec<Tok> = rails.iter().filter(keep).cloned().collect();
    let l: Vec<Tok> = loco.iter().filter(keep).cloned().collect();
    let same = |a: &[Tok], b: &[Tok]| {
        if bind {
            a.len() == b.len()
                && a.iter().zip(b).any(|(x, y)| x != y)
                && a.iter()
                    .zip(b)
                    .all(|(x, y)| x == y || (*y == Tok::Placeholder && x.is_literal()))
        } else {
            a == b
        }
    };
    Some(if fragment {
        !r.is_empty() && l.windows(r.len()).any(|w| same(&r, w))
    } else {
        same(&r, &l)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_quotes_case_and_placeholders() {
        let a = tokens("select `users`.`id` from users where id = $1");
        let b = tokens("SELECT  \"users\".\"id\"\nFROM USERS WHERE ID = ?");
        assert_eq!(a, b);
    }

    #[test]
    fn bind_vs_literal() {
        let r = tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" > 10");
        let l = tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" > $1");
        assert_eq!(reason_holds("bind-vs-literal", &r, &l, false), Some(true));
        assert_eq!(reason_holds("explicit-asc", &r, &l, false), Some(false));
        assert_eq!(reason_holds("no-such-reason", &r, &l, false), None);
    }

    #[test]
    fn composed_reasons_and_fragments() {
        let r = tokens("(\"u\".\"id\" < 1 OR \"u\".\"id\" > 3)");
        let l = tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" < ? OR \"u\".\"id\" > ?");
        let both = "redundant-parentheses+bind-vs-literal";
        assert_eq!(reason_holds(both, &r, &l, true), Some(true));
        assert_eq!(reason_holds("bind-vs-literal", &r, &l, true), Some(false));
        assert_eq!(reason_holds(both, &r, &l, false), Some(false));
        let other =
            tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" < ? OR \"u\".\"id\" >= ?");
        assert_eq!(reason_holds(both, &r, &other, true), Some(false));
        assert!(is_fragment(&r));
        assert!(!is_fragment(&tokens("( SELECT 1 UNION SELECT 2 )")));
    }
}
