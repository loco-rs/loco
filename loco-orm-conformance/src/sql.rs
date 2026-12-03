//! SQL capture and the §5.4 comparison.
//!
//! [`crate::db::Cx`] registers [`record`] with `Db::on_statement` (SPEC §7.8), so
//! every statement the test's database runs, and the values bound to it, reach the
//! buffer while [`capture`] runs. The captured text carries placeholders where Rails
//! may inline literals; the binds say what each placeholder stood for.

use std::future::Future;
use std::sync::{Mutex, MutexGuard, PoisonError};

use loco_orm::{StatementEvent, Value};

/// Statements captured by [`capture`], in the order they were sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sql {
    /// The statement texts, transaction control left out.
    pub statements: Vec<String>,
    /// The values bound to each statement, one per placeholder, in order.
    pub binds: Vec<Vec<Value>>,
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

    /// The `i`-th captured statement (0-based), with its binds, as its own `Sql`.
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
            binds: vec![self.binds_of(i).to_vec()],
        }
    }

    /// The binds of statement `i`; empty when it had none.
    #[must_use]
    pub fn binds_of(&self, i: usize) -> &[Value] {
        self.binds.get(i).map_or(&[], Vec::as_slice)
    }
}

type Buffer = Option<(Vec<String>, Vec<Vec<Value>>)>;

static BUFFER: Mutex<Buffer> = Mutex::new(None);

fn buffer() -> MutexGuard<'static, Buffer> {
    BUFFER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The statement hook [`crate::db::Cx`] registers: while [`capture`] runs, keep
/// every statement but transaction control, with its binds.
pub fn record(event: &StatementEvent<'_>) {
    if event.is_transaction_control() {
        return;
    }
    if let Some((statements, binds)) = buffer().as_mut() {
        statements.push(event.sql().trim().to_owned());
        binds.push(event.binds().to_vec());
    }
}

/// Run `fut` and return its output together with the statements it sent.
pub async fn capture<F: Future>(fut: F) -> (F::Output, Sql) {
    *buffer() = Some((Vec::new(), Vec::new()));
    let out = fut.await;
    let (statements, binds) = buffer().take().unwrap_or_default();
    (out, Sql { statements, binds })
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
///
/// `bind-vs-literal` lets a placeholder of `loco` stand for a literal of `rails`
/// only when the value bound to it (`binds`, one per placeholder of `loco`, in
/// order) equals that literal ([`literal_matches`]).
#[must_use]
pub fn reason_holds(
    reason: &str,
    rails: &[Tok],
    loco: &[Tok],
    binds: &[Value],
    fragment: bool,
) -> Option<bool> {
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
    // `first`: how many of `loco`'s placeholders come before `b`.
    let same = |a: &[Tok], b: &[Tok], first: usize| {
        if !bind {
            return a == b;
        }
        let mut n = first;
        let mut differs = false;
        a.len() == b.len()
            && a.iter().zip(b).all(|(x, y)| {
                if *y != Tok::Placeholder {
                    return x == y;
                }
                n += 1;
                if x == y {
                    return true;
                }
                differs = true;
                binds.get(n - 1).is_some_and(|v| literal_matches(x, v))
            })
            && differs
    };
    Some(if fragment {
        !r.is_empty()
            && l.windows(r.len()).enumerate().any(|(at, w)| {
                let first = l[..at].iter().filter(|t| **t == Tok::Placeholder).count();
                same(&r, w, first)
            })
    } else {
        same(&r, &l, 0)
    })
}

/// Does the bound `value` equal the literal `lit` Rails wrote in its place?
///
/// Numbers compare by value (`10`, `10.0` and a decimal `10` agree); strings by
/// content, with dates, times and UUIDs in their SQL text form; `NULL`, `TRUE` and
/// `FALSE` as themselves, and SQLite's `1`/`0` for a boolean.
#[must_use]
pub fn literal_matches(lit: &Tok, value: &Value) -> bool {
    match lit {
        Tok::Num(n) => number_matches(n, value),
        Tok::Str(s) => text_matches(s, value),
        Tok::Word(w) => match w.as_str() {
            "NULL" => *value == Value::Null,
            "TRUE" => *value == Value::Bool(true),
            "FALSE" => *value == Value::Bool(false),
            _ => false,
        },
        _ => false,
    }
}

/// Does the bound `value` equal what Rails bound (a JSON value in its trace)?
///
/// The same rules as [`literal_matches`]: a JSON number is a number literal, a
/// string a string literal. A JSON object (Rails' encoding of a binary value or a
/// non-finite float) is not compared.
#[must_use]
pub fn json_bind_matches(rails: &serde_json::Value, value: &Value) -> bool {
    use serde_json::Value as J;
    match rails {
        J::Null => *value == Value::Null,
        J::Bool(b) => *value == Value::Bool(*b),
        J::Number(n) => number_matches(&n.to_string(), value),
        J::String(s) => text_matches(s, value),
        J::Object(_) => true,
        J::Array(_) => false,
    }
}

fn number_matches(lit: &str, value: &Value) -> bool {
    if let Some(i) = value.as_i64() {
        // Integers compare exactly: `f64` would blur large ids.
        return lit.parse::<i64>().map_or_else(
            |_| lit.parse::<rust_decimal::Decimal>() == Ok(rust_decimal::Decimal::from(i)),
            |l| l == i,
        );
    }
    let Ok(want) = lit.parse::<f64>() else {
        return false;
    };
    let got = match value {
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Decimal(d) => {
            return lit.parse::<rust_decimal::Decimal>().is_ok_and(|l| l == *d);
        }
        Value::F32(f) => f64::from(*f),
        Value::F64(f) => *f,
        _ => return false,
    };
    (got - want).abs() <= f64::EPSILON * want.abs().max(1.0)
}

fn text_matches(lit: &str, value: &Value) -> bool {
    let text = match value {
        Value::Text(s) => return s == lit,
        Value::Uuid(u) => u.to_string(),
        Value::Date(d) => d.to_string(),
        Value::Time(t) => t.to_string(),
        Value::NaiveDateTime(t) => t.to_string(),
        Value::Timestamp(t) => t.naive_utc().to_string(),
        Value::Json(j) => j.to_string(),
        _ => return false,
    };
    instant(&text) == instant(lit)
}

/// A date/time text with the spellings that do not change its meaning folded:
/// `T` or space between date and time, a UTC suffix, trailing zero fractions.
fn instant(s: &str) -> String {
    let s = s.trim();
    let s = s
        .strip_suffix(" UTC")
        .or_else(|| s.strip_suffix("+00:00"))
        .or_else(|| s.strip_suffix('Z'))
        .unwrap_or(s);
    let s = if s.len() > 10 && s.as_bytes()[10] == b'T' {
        format!("{} {}", &s[..10], &s[11..])
    } else {
        s.to_owned()
    };
    match s.rsplit_once('.') {
        Some((whole, frac)) if whole.contains(':') && frac.bytes().all(|b| b.is_ascii_digit()) => {
            let frac = frac.trim_end_matches('0');
            if frac.is_empty() {
                whole.to_owned()
            } else {
                format!("{whole}.{frac}")
            }
        }
        _ => s,
    }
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
        let ten = [Value::I64(10)];
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &ten, false),
            Some(true)
        );
        assert_eq!(
            reason_holds("explicit-asc", &r, &l, &ten, false),
            Some(false)
        );
        assert_eq!(reason_holds("no-such-reason", &r, &l, &ten, false), None);
    }

    #[test]
    fn bind_vs_literal_needs_the_bound_value_to_equal_the_literal() {
        let r = tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" > 10");
        let l = tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" > ?");
        let holds = |binds: &[Value]| reason_holds("bind-vs-literal", &r, &l, binds, false);
        // Off by one: the shape agrees, the query does not.
        assert_eq!(holds(&[Value::I64(11)]), Some(false));
        assert_eq!(holds(&[Value::Text("10".into())]), Some(false));
        assert_eq!(holds(&[]), Some(false));
        assert_eq!(holds(&[Value::I32(10)]), Some(true));
        assert_eq!(holds(&[Value::F64(10.0)]), Some(true));

        let r = tokens("SELECT 1 FROM u WHERE name = 'fake_name' AND x IN (1, 2) AND d IS NULL");
        let l = tokens("SELECT 1 FROM u WHERE name = ? AND x IN (?, ?) AND d IS ?");
        let name = || Value::Text("fake_name".into());
        let ok = [name(), Value::I64(1), Value::I64(2), Value::Null];
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &ok, false),
            Some(true)
        );
        // The right values in the wrong order.
        let swapped = [name(), Value::I64(2), Value::I64(1), Value::Null];
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &swapped, false),
            Some(false)
        );
        let other = [
            Value::Text("fake".into()),
            Value::I64(1),
            Value::I64(2),
            Value::Null,
        ];
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &other, false),
            Some(false)
        );
    }

    #[test]
    fn literals_normalise_sensibly() {
        let date = chrono::NaiveDate::from_ymd_opt(1999, 12, 31).unwrap_or_default();
        let at = date.and_hms_opt(12, 0, 0).unwrap_or_default();
        let lit = |s: &str| Tok::Str(s.into());
        assert!(literal_matches(&lit("1999-12-31"), &Value::Date(date)));
        assert!(literal_matches(
            &lit("1999-12-31 12:00:00"),
            &Value::NaiveDateTime(at)
        ));
        assert!(literal_matches(
            &lit("1999-12-31T12:00:00.000000Z"),
            &Value::Timestamp(at.and_utc())
        ));
        assert!(!literal_matches(
            &lit("1999-12-31 12:00:01"),
            &Value::NaiveDateTime(at)
        ));
        assert!(literal_matches(
            &Tok::Word("TRUE".into()),
            &Value::Bool(true)
        ));
        assert!(!literal_matches(
            &Tok::Word("TRUE".into()),
            &Value::Bool(false)
        ));
        assert!(literal_matches(&Tok::Word("NULL".into()), &Value::Null));
        assert!(literal_matches(&Tok::Num("1".into()), &Value::Bool(true)));
        let d = Value::Decimal(rust_decimal::Decimal::new(25, 1));
        assert!(literal_matches(&Tok::Num("2.50".into()), &d));
        let big = Value::I64(9_007_199_254_740_992);
        assert!(!literal_matches(&Tok::Num("9007199254740993".into()), &big));
        assert!(json_bind_matches(&serde_json::json!(6), &Value::I64(6)));
        assert!(!json_bind_matches(&serde_json::json!(6), &Value::I64(7)));
        assert!(json_bind_matches(&serde_json::json!(null), &Value::Null));
        let text = serde_json::json!("1999-12-31 12:00:00");
        assert!(json_bind_matches(&text, &Value::NaiveDateTime(at)));
    }

    #[test]
    fn composed_reasons_and_fragments() {
        let r = tokens("(\"u\".\"id\" < 1 OR \"u\".\"id\" > 3)");
        let l = tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" < ? OR \"u\".\"id\" > ?");
        let b = [Value::I64(1), Value::I64(3)];
        let both = "redundant-parentheses+bind-vs-literal";
        assert_eq!(reason_holds(both, &r, &l, &b, true), Some(true));
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &b, true),
            Some(false)
        );
        assert_eq!(reason_holds(both, &r, &l, &b, false), Some(false));
        let off = [Value::I64(1), Value::I64(4)];
        assert_eq!(reason_holds(both, &r, &l, &off, true), Some(false));
        let other =
            tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" < ? OR \"u\".\"id\" >= ?");
        assert_eq!(reason_holds(both, &r, &other, &b, true), Some(false));
        assert!(is_fragment(&r));
        assert!(!is_fragment(&tokens("( SELECT 1 UNION SELECT 2 )")));
    }

    #[test]
    fn a_fragment_window_reads_the_binds_after_the_placeholders_before_it() {
        // The window starts after one placeholder, so its literal is bind 1, not 0.
        let r = tokens("\"u\".\"id\" > 3");
        let l = tokens("SELECT 1 FROM \"u\" WHERE \"u\".\"name\" = ? AND \"u\".\"id\" > ?");
        let b = [Value::Text("x".into()), Value::I64(3)];
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &b, true),
            Some(true)
        );
        let b = [Value::I64(3), Value::I64(4)];
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &b, true),
            Some(false)
        );
    }
}
