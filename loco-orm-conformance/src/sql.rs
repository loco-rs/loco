//! SQL capture and the §5.4 comparison.
//!
//! [`crate::db::Cx`] registers [`record`] with `Db::on_statement` (SPEC §7.8), so
//! every statement the test's database runs, and the values bound to it, reach the
//! buffer while [`capture`] runs. The captured text carries placeholders where Rails
//! may inline literals; the binds say what each placeholder stood for.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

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

    /// The statement `query` would send, without running it (Rails' `relation.to_sql`).
    ///
    /// # Panics
    /// When the dialect cannot render the query.
    #[must_use]
    pub fn of(query: &impl Renders, dialect: loco_orm::Dialect) -> Self {
        let (text, binds) = query
            .render(dialect)
            .unwrap_or_else(|e| panic!("oracle: cannot render the query: {e}"));
        Self {
            statements: vec![text],
            binds: vec![binds],
        }
    }

    /// [`Sql::of`], but a dialect that has no spelling for the query (`Unsupported`) gives no statement at all, as a
    /// query that was refused before anything was sent.
    ///
    /// # Panics
    /// When the query fails to render for another reason.
    #[must_use]
    pub fn try_of(query: &impl Renders, dialect: loco_orm::Dialect) -> Self {
        match query.render(dialect) {
            Ok((text, binds)) => Self {
                statements: vec![text],
                binds: vec![binds],
            },
            Err(loco_orm::Error::Unsupported { .. }) => Self {
                statements: Vec::new(),
                binds: Vec::new(),
            },
            Err(e) => panic!("oracle: cannot render the query: {e}"),
        }
    }

    /// The binds of statement `i`; empty when it had none.
    #[must_use]
    pub fn binds_of(&self, i: usize) -> &[Value] {
        self.binds.get(i).map_or(&[], Vec::as_slice)
    }
}

/// A query value that renders its statement without running it.
pub trait Renders {
    /// The statement and the values bound to its placeholders.
    ///
    /// # Errors
    /// When the dialect cannot render the query.
    fn render(&self, dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)>;
}

impl<M: loco_orm::__private::Model, S, L: loco_orm::load::LoadSet<M>> Renders
    for loco_orm::Query<M, S, L>
{
    fn render(&self, dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        self.to_sql_with_binds(dialect)
    }
}

impl Renders for loco_orm::raw::RawInsertValues {
    fn render(&self, dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        self.to_sql_with_binds(dialect)
    }
}

impl Renders for loco_orm::raw::RawUpdate {
    fn render(&self, dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        Ok((self.try_to_sql(dialect)?, Vec::new()))
    }
}

/// A statement or fragment written out as text (Loco's own quoting applied by the caller): the SQL of an Arel
/// table, attribute or manager that has no builder of its own.
#[derive(Clone, Debug)]
pub struct SqlText(pub String);

impl Renders for SqlText {
    fn render(&self, _dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        Ok((self.0.clone(), Vec::new()))
    }
}

impl Renders for loco_orm::raw::RawDelete {
    fn render(&self, _dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        Ok((self.to_sql(), Vec::new()))
    }
}

impl Renders for loco_orm::raw::RawCompound {
    fn render(&self, _dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        Ok((self.to_sql(), Vec::new()))
    }
}

impl Renders for loco_orm::raw::RawSelect {
    fn render(&self, dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        Ok((self.try_to_sql_for(dialect)?, Vec::new()))
    }
}

impl Renders for loco_orm::sql::Cte {
    fn render(&self, _dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        Ok(self.to_sql_with_binds())
    }
}

impl Renders for loco_orm::sql::TableName {
    fn render(&self, _dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        Ok((self.to_sql(), Vec::new()))
    }
}

impl Renders for loco_orm::raw::Fragments {
    fn render(&self, _dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        Ok((self.to_sql(), Vec::new()))
    }
}

impl<S, T> Renders for loco_orm::Select<S, T> {
    fn render(&self, dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        self.to_sql_with_binds(dialect)
    }
}

impl<S, M> Renders for loco_orm::Grouped<S, M> {
    fn render(&self, dialect: loco_orm::Dialect) -> loco_orm::Result<(String, Vec<Value>)> {
        self.to_sql_with_binds(dialect)
    }
}

type Buffer = Option<(Vec<String>, Vec<Vec<Value>>, usize)>;

static BUFFER: Mutex<Buffer> = Mutex::new(None);

/// `StatementEvent::allow_retry` of each statement [`capture`] saw, in order (Rails `payload[:allow_retry]`, the
/// collector's `retryable`), kept for the last capture.
static RETRY: Mutex<(Vec<bool>, Vec<bool>)> = Mutex::new((Vec::new(), Vec::new()));

fn retry() -> MutexGuard<'static, (Vec<bool>, Vec<bool>)> {
    RETRY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether each statement of the last [`capture`] could be retried after a connection error, in the order sent.
#[must_use]
pub fn captured_allow_retry() -> Vec<bool> {
    retry().1.clone()
}

fn buffer() -> MutexGuard<'static, Buffer> {
    BUFFER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The statement hook [`crate::db::Cx`] registers: while [`capture`] runs, keep
/// every statement but transaction control, with its binds.
pub fn record(event: &StatementEvent<'_>) {
    if event.is_transaction_control() {
        if let Some((_, _, control)) = buffer().as_mut() {
            *control += 1;
        }
        return;
    }
    if let Some((statements, binds, _)) = buffer().as_mut() {
        statements.push(event.sql().trim().to_owned());
        binds.push(event.binds().to_vec());
        retry().0.push(event.allow_retry());
    }
}

/// Run `fut` and return its output together with the statements it sent.
pub async fn capture<F: IntoFuture>(fut: F) -> (F::Output, Sql) {
    let (out, sql, _) = capture_counted(fut).await;
    (out, sql)
}

/// [`capture`], plus how many transaction-control statements (`SAVEPOINT`, `RELEASE`, ..) the
/// hook saw. `sql.statements.len() + control` is what Rails' `assert_queries_count` counts.
pub async fn capture_counted<F: IntoFuture>(fut: F) -> (F::Output, Sql, usize) {
    retry().0.clear();
    *buffer() = Some((Vec::new(), Vec::new(), 0));
    let out = fut.await;
    let (statements, binds, control) = buffer().take().unwrap_or_default();
    {
        let mut r = retry();
        r.1 = std::mem::take(&mut r.0);
    }
    (out, Sql { statements, binds }, control)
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

/// Whether the `)` that ends `toks` closes a parenthesis opened right after `LATERAL`.
fn closes_lateral(toks: &[Tok]) -> bool {
    let mut depth = 0usize;
    for (at, tok) in toks.iter().enumerate().rev() {
        match tok {
            Tok::Op(op) if op == ")" => depth += 1,
            Tok::Op(op) if op == "(" => {
                depth -= 1;
                if depth == 0 {
                    return at > 0 && toks[at - 1] == Tok::Word("LATERAL".into());
                }
            }
            _ => {}
        }
    }
    false
}

/// Tokenise and normalise: whitespace, keyword case, quote style and placeholder
/// style no longer matter.
///
/// Quote style includes an alias written bare: `AS foo` is `AS "foo"` when `foo` is
/// all lower case, since both dialects read an unquoted lower-case name as that
/// name (D79). The type of a `CAST(x AS type)` is not an alias and stays a word.
#[must_use]
pub fn tokens(sql: &str) -> Vec<Tok> {
    let c: Vec<char> = sql.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    // One entry per open parenthesis: is it the one of a `CAST(`?
    let mut casts: Vec<bool> = Vec::new();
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
            let text: String = c[st..i].iter().collect();
            let lower = !text.chars().any(char::is_uppercase);
            // A bare lower-case name PostgreSQL folds to itself is the quoted one (D273): the
            // alias after `AS`, the alias of a subselect before its `ON`, a qualifier before `.`.
            let rest: String = c[i..].iter().take(4).collect();
            let before_on = out.last() == Some(&Tok::Op(")".into()))
                && rest.trim_start().len() >= 3
                && rest.trim_start()[..2].eq_ignore_ascii_case("on")
                && !rest.trim_start().as_bytes()[2].is_ascii_alphanumeric();
            // A bare alias after a `LATERAL` subselect (`LATERAL (..) bar`, D563; the alias of a
            // derived table such as Rails' `) subquery_for_count` stays a word) is `AS "bar"` without the `AS`.
            let after_paren = out.last() == Some(&Tok::Op(")".into()))
                && closes_lateral(&out)
                && c[i..]
                    .iter()
                    .find(|x| !x.is_whitespace())
                    .is_none_or(|x| matches!(x, ')' | ','));
            let alias = lower
                && !RESERVED.contains(&text.to_uppercase().as_str())
                && ((out.last() == Some(&Tok::Word("AS".into())) && casts.last() != Some(&true))
                    || before_on
                    || after_paren
                    || c.get(i) == Some(&'.'));
            out.push(if alias {
                Tok::Ident(text)
            } else {
                Tok::Word(text.to_uppercase())
            });
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            if matches!(two.as_str(), "<=" | ">=" | "<>" | "!=" | "||" | "::" | "->") {
                out.push(Tok::Op(two));
                i += 2;
            } else {
                if ch == '(' {
                    casts.push(out.last() == Some(&Tok::Word("CAST".into())));
                } else if ch == ')' {
                    casts.pop();
                }
                out.push(Tok::Op(ch.to_string()));
                i += 1;
            }
        }
    }
    out
}

/// Words PostgreSQL never reads as a bare name: they are not folded to a quoted identifier (D273).
const RESERVED: &[&str] = &[
    "ALL",
    "AND",
    "ANY",
    "AS",
    "ASC",
    "BETWEEN",
    "BY",
    "CASE",
    "CAST",
    "CROSS",
    "DESC",
    "DISTINCT",
    "ELSE",
    "END",
    "EXCEPT",
    "EXISTS",
    "FALSE",
    "FETCH",
    "FOR",
    "FROM",
    "FULL",
    "GROUP",
    "HAVING",
    "IN",
    "INNER",
    "INTERSECT",
    "IS",
    "JOIN",
    "LEFT",
    "LIKE",
    "LIMIT",
    "NATURAL",
    "NOT",
    "NULL",
    "OFFSET",
    "ON",
    "OR",
    "ORDER",
    "OUTER",
    "RIGHT",
    "SELECT",
    "THEN",
    "TRUE",
    "UNION",
    "USING",
    "WHEN",
    "WHERE",
    "WINDOW",
    "WITH",
];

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

/// Index of the `)` that closes the `(` at `open`.
fn closing_paren(toks: &[Tok], open: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (at, t) in toks.iter().enumerate().skip(open) {
        if let Tok::Op(o) = t {
            if o == "(" {
                depth += 1;
            } else if o == ")" {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
        }
    }
    None
}

/// `SELECT * FROM ( member ) AS "__setN"` written as `( member )`, and how many were.
fn unwrap_compound_members(toks: &[Tok]) -> (Vec<Tok>, usize) {
    let mut out = Vec::new();
    let mut count = 0;
    let mut i = 0;
    while i < toks.len() {
        let head = matches!(
            toks.get(i..i + 4),
            Some([Tok::Word(s), Tok::Op(star), Tok::Word(f), Tok::Op(open)])
                if s == "SELECT" && star == "*" && f == "FROM" && open == "("
        );
        if head && let Some(close) = closing_paren(toks, i + 3) {
            let tail = matches!(
                toks.get(close + 1..close + 3),
                Some([Tok::Word(a), Tok::Ident(alias)]) if a == "AS" && alias.starts_with("__set")
            );
            if tail {
                out.extend_from_slice(&toks[i + 3..=close]);
                count += 1;
                i = close + 3;
                continue;
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    (out, count)
}

/// `( A | B ) - ( A & B )` written as `A ^ B`; the second pair's binds are dropped. `None` when the statement
/// holds no such pair.
fn fold_xor(toks: &[Tok], binds: &[Value]) -> Option<(Vec<Tok>, Vec<Value>)> {
    let split = |inner: &[Tok], op: &str| -> Option<(Vec<Tok>, Vec<Tok>)> {
        let at = inner
            .iter()
            .position(|t| matches!(t, Tok::Op(o) if o == op))?;
        Some((inner[..at].to_vec(), inner[at + 1..].to_vec()))
    };
    let placeholders = |t: &[Tok]| t.iter().filter(|t| **t == Tok::Placeholder).count();
    let mut out = Vec::new();
    let mut kept = Vec::new();
    let mut seen = 0_usize; // placeholders of `toks` already passed
    let mut folded = false;
    let mut i = 0;
    while i < toks.len() {
        if matches!(&toks[i], Tok::Op(o) if o == "(")
            && let Some(c1) = closing_paren(toks, i)
            && matches!(toks.get(c1 + 1), Some(Tok::Op(o)) if o == "-")
            && matches!(toks.get(c1 + 2), Some(Tok::Op(o)) if o == "(")
            && let Some(c2) = closing_paren(toks, c1 + 2)
            && let Some((a1, b1)) = split(&toks[i + 1..c1], "|")
            && let Some((a2, b2)) = split(&toks[c1 + 3..c2], "&")
            && a1 == a2
            && b1 == b2
        {
            let first = placeholders(&a1) + placeholders(&b1);
            let second = placeholders(&a2) + placeholders(&b2);
            let range = seen + first..seen + first + second;
            if binds.get(seen..seen + first) == binds.get(range.clone()) {
                out.extend(a1);
                out.push(Tok::Op("^".into()));
                out.extend(b1);
                kept.extend_from_slice(binds.get(seen..seen + first)?);
                seen += first + second;
                folded = true;
                i = c2 + 1;
                continue;
            }
        }
        if toks[i] == Tok::Placeholder {
            kept.push(binds.get(seen)?.clone());
            seen += 1;
        }
        out.push(toks[i].clone());
        i += 1;
    }
    folded.then_some((out, kept))
}

/// `JOIN "t" [AS] "alias"`: every alias renamed to `"~j<n>"` (n by position), and the
/// original names in order.
fn canon_join_aliases(toks: &[Tok]) -> (Vec<Tok>, Vec<String>) {
    let mut names: Vec<String> = Vec::new();
    let mut note = |alias: &String| {
        if !names.contains(alias) {
            names.push(alias.clone());
        }
    };
    for w in toks.windows(4) {
        match w {
            [Tok::Word(j), Tok::Ident(_), Tok::Word(a), Tok::Ident(alias)]
                if j == "JOIN" && a == "AS" =>
            {
                note(alias);
            }
            [Tok::Word(j), Tok::Ident(_), Tok::Ident(alias), _] if j == "JOIN" => note(alias),
            _ => {}
        }
    }
    let out = toks
        .iter()
        .map(|t| match t {
            Tok::Ident(n) => names
                .iter()
                .position(|x| x == n)
                .map_or_else(|| t.clone(), |i| Tok::Ident(format!("~j{i}"))),
            _ => t.clone(),
        })
        .collect();
    (out, names)
}

/// The closed list of §5.4 `equivalent` reasons, each with the structural check
/// that must hold between the two token streams.
///
/// `reason` is one reason or several joined by `+`
/// (`redundant-parentheses+bind-vs-literal`). The rewriting reasons go first, in
/// a fixed order whatever the order written: `result-type-cast` unwraps loco's
/// casts, `star-vs-columns` expands Rails' stars, `not-equal-spelling` folds `!=`
/// into `<>` (D74); then the token-dropping reasons (parentheses, `AS`, `ASC`) are
/// applied to both sides, then `bind-vs-literal`, if named, compares what is
/// left. `unqualified-column` qualifies Rails' bare select-list names and
/// `exists-select-list` drops the select list of an `EXISTS` subquery on both
/// sides (D79); `count-derived-table` (D89) takes the alias and select list out of
/// `COUNT(..) FROM (SELECT …) AS alias` on both. `outer-join-spelling` (D92) drops
/// Rails' `OUTER` from `LEFT OUTER JOIN`. Each of the three D74 reasons and the
/// D79, D89 and D92 ones must rewrite something: an entry naming one
/// that changes nothing does not hold. With `fragment` set (an Arel node that is
/// not a whole statement), the check holds when it holds against some contiguous
/// run of `loco`. `None` when a reason is not on the list.
///
/// `bind-vs-literal` lets a placeholder of `loco` stand for a literal of `rails`
/// only when the value bound to it (`binds`, one per placeholder of `loco`, in
/// order) equals that literal ([`literal_matches`]). `schema` is the tables the
/// statements ran against ([`Schema::arel`] or [`Schema::active_record`]): the
/// column lists for `star-vs-columns` and the column types for
/// `result-type-cast`.
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "one arm per equivalence reason; splitting scatters the table"
)]
pub fn reason_holds(
    reason: &str,
    rails: &[Tok],
    loco: &[Tok],
    binds: &[Value],
    fragment: bool,
    schema: &Schema,
) -> Option<bool> {
    let mut drop_paren = false;
    let mut drop_words: Vec<&str> = Vec::new();
    let mut bind = false;
    let (mut star, mut not_equal, mut cast) = (false, false, false);
    let (mut bare, mut exists, mut derived) = (false, false, false);
    let mut outer = false;
    let mut join_alias = false;
    let mut term_order = false;
    let mut derived_names = false;
    let mut empty_projection = false;
    let mut unbounded_limit = false;
    let mut array_cast = false;
    let (mut member_wrap, mut xor_spelling) = (false, false);
    for r in reason.split('+') {
        match r.trim() {
            "redundant-parentheses" => drop_paren = true,
            "explicit-as" => drop_words.push("AS"),
            "explicit-asc" => drop_words.push("ASC"),
            "bind-vs-literal" => bind = true,
            "star-vs-columns" => star = true,
            "not-equal-spelling" => not_equal = true,
            "result-type-cast" => cast = true,
            "unqualified-column" => bare = true,
            "exists-select-list" => exists = true,
            "count-derived-table" => derived = true,
            "outer-join-spelling" => outer = true,
            "join-alias-name" => join_alias = true,
            "on-term-order" => term_order = true,
            "derived-alias-names" => derived_names = true,
            "empty-projection" => empty_projection = true,
            "unbounded-limit" => unbounded_limit = true,
            "array-cast" => array_cast = true,
            "compound-member-wrap" => member_wrap = true,
            "xor-spelling" => xor_spelling = true,
            _ => return None,
        }
    }
    let mut rails = rails.to_vec();
    let mut loco = loco.to_vec();
    let mut owned_binds: Vec<Value> = binds.to_vec();
    if unbounded_limit {
        // An `OFFSET` with no `LIMIT`: Rails spells the missing limit per dialect (`LIMIT -1` on
        // SQLite, `LIMIT 18446744073709551615` on MySQL, nothing on Postgres); loco-orm binds
        // `LIMIT ?` with `i64::MAX`. Fold both to no limit.
        match fold_unbounded_limit(&rails, &loco, &owned_binds) {
            Some((r, l, b)) => {
                rails = r;
                loco = l;
                owned_binds = b;
            }
            None => return Some(false),
        }
    }
    if member_wrap {
        // D2163: SQLite refuses a parenthesised member of a compound select, so each member of `a UNION b` is
        // sent as `SELECT * FROM (a) AS "__setN"`; Rails writes `(a) UNION (b)`.
        match unwrap_compound_members(&loco) {
            (l, n) if n > 0 => loco = l,
            _ => return Some(false),
        }
    }
    if xor_spelling {
        // D2163: SQLite has no `^`; loco-orm writes `(a | b) - (a & b)`, the same exclusive or.
        match fold_xor(&loco, &owned_binds) {
            Some((l, b)) => {
                loco = l;
                owned_binds = b;
            }
            // PostgreSQL spells exclusive or `#` (`^` is power there).
            None if loco.contains(&Tok::Op("#".into())) => {
                for t in &mut loco {
                    if *t == Tok::Op("#".into()) {
                        *t = Tok::Op("^".into());
                    }
                }
            }
            None => return Some(false),
        }
    }
    let binds: &[Value] = &owned_binds;
    if empty_projection {
        match drop_listed_columns(&rails, &loco) {
            Some(l) => loco = l,
            None => return Some(false),
        }
    }
    if derived_names {
        match fold_derived_names(&rails, schema) {
            Some(r) => rails = r,
            None => return Some(false),
        }
    }
    if array_cast {
        // D3300: the column side of an array containment / overlap comes wrapped in `CAST(col AS T[])`
        // (loco-orm binds a `text[]` against a `varchar[]` or `text[]` column); Rails has the bare column.
        match strip_array_column_casts(&loco) {
            (l, n) if n > 0 => loco = l,
            _ => return Some(false),
        }
    }
    if cast {
        match strip_result_casts(&loco, schema) {
            (l, n) if n > 0 => loco = l,
            _ => return Some(false),
        }
    }
    if star {
        match expand_stars(&rails, schema) {
            Some((r, n)) if n > 0 => rails = r,
            _ => return Some(false),
        }
    }
    if bare {
        match qualify_columns(&rails, schema) {
            (r, n) if n > 0 => rails = r,
            _ => return Some(false),
        }
    }
    if exists {
        let (r, n) = drop_exists_lists(&rails);
        let (l, m) = drop_exists_lists(&loco);
        if n.is_empty() || n == m {
            return Some(false);
        }
        rails = r;
        loco = l;
    }
    if derived {
        match (normal_derived_count(&rails), normal_derived_count(&loco)) {
            (Some(r), Some(l)) if rails != loco => {
                rails = r;
                loco = l;
            }
            _ => return Some(false),
        }
    }
    if outer {
        // Rails writes `LEFT OUTER JOIN`; loco-orm writes `LEFT JOIN`. The same join.
        let word = |t: &Tok| matches!(t, Tok::Word(w) if w == "OUTER");
        if !rails.iter().any(word) || loco.iter().any(word) {
            return Some(false);
        }
        rails.retain(|t| !word(t));
    }
    if join_alias {
        // Only the identifier of a `JOIN "t" AS "alias"` differs (D190): rename every
        // alias to its place in the statement on both sides. Both must have aliases,
        // under names that differ.
        let (r, rn) = canon_join_aliases(&rails);
        let (l, ln) = canon_join_aliases(&loco);
        if rn.is_empty() || rn.len() != ln.len() || rn == ln {
            return Some(false);
        }
        rails = r;
        loco = l;
    }
    if term_order {
        // Only the order of the top-level `AND` terms of a `WHERE` / `ON` differs (D195, D214).
        // With `redundant-parentheses` claimed too, a pure-`AND` group that stands as one term
        // (a scope's `AND (..)` wrapper) is compared flat. A group holding an `OR` stays.
        if drop_paren {
            let (r0, l0) = (drop_and_groups(&rails), drop_and_groups(&loco));
            if reorder_and_terms(&r0, &l0).is_some() {
                rails = r0;
                loco = l0;
            }
        }
        match reorder_and_terms(&rails, &loco) {
            Some(r) if r != rails => rails = r,
            _ => return Some(false),
        }
    }
    if not_equal {
        let bang = |t: &[Tok]| t.iter().filter(|t| **t == Tok::Op("!=".into())).count();
        if bang(&rails) == bang(&loco) {
            return Some(false);
        }
        rails = fold_not_equal(rails);
        loco = fold_not_equal(loco);
    }
    let keep = |t: &&Tok| match t {
        Tok::Op(o) => !(drop_paren && (o == "(" || o == ")")),
        Tok::Word(w) => !drop_words.contains(&w.as_str()),
        _ => true,
    };
    let r: Vec<Tok> = rails.iter().filter(keep).cloned().collect();
    let l: Vec<Tok> = loco.iter().filter(keep).cloned().collect();
    // `first`: how many of `loco`'s placeholders come before `b`. `arrays`: the
    // placeholders (by position among all of `loco`'s) that stand for an array.
    let same = |a: &[Tok], b: &[Tok], first: usize, arrays: &[usize]| {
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
                if arrays.contains(&(n - 1)) {
                    // A bound array stands only for a string literal of equal elements.
                    differs = true;
                    return match (x, binds.get(n - 1)) {
                        (Tok::Str(lit), Some(Value::Text(bound))) => arrays_equal(lit, bound),
                        _ => false,
                    };
                }
                if x == y {
                    return true;
                }
                differs = true;
                binds.get(n - 1).is_some_and(|v| literal_matches(x, v))
            })
            && differs
    };
    let holds = |l: &[Tok], arrays: &[usize]| {
        if fragment {
            !r.is_empty()
                && l.windows(r.len()).enumerate().any(|(at, w)| {
                    let first = l[..at].iter().filter(|t| **t == Tok::Placeholder).count();
                    same(&r, w, first, arrays)
                })
        } else {
            same(&r, l, 0, arrays)
        }
    };
    Some(
        holds(&l, &[])
            || (bind && {
                let (collapsed, arrays) = collapse_array_casts(&l);
                !arrays.is_empty() && holds(&collapsed, &arrays)
            }),
    )
}

/// `array-cast`: unwrap `CAST ( <column> AS <T> [ ] )` where an array operator (`@>`, `<@`, `&&`)
/// follows it. The cast of a bound placeholder is `bind-vs-literal`'s business. The second result is
/// how many casts were unwrapped; a cast not followed by one of the three operators stays.
fn strip_array_column_casts(toks: &[Tok]) -> (Vec<Tok>, usize) {
    let op = |t: Option<&Tok>, o: &str| matches!(t, Some(Tok::Op(x)) if x == o);
    let word = |t: Option<&Tok>, w: &str| matches!(t, Some(Tok::Word(x)) if x == w);
    let array_op = |at: usize| {
        (op(toks.get(at), "@") && op(toks.get(at + 1), ">"))
            || (op(toks.get(at), "<") && op(toks.get(at + 1), "@"))
            || (op(toks.get(at), "&") && op(toks.get(at + 1), "&"))
    };
    let (mut out, mut n) = (Vec::new(), 0);
    let mut i = 0;
    while i < toks.len() {
        if word(toks.get(i), "CAST") && op(toks.get(i + 1), "(") {
            // The matching `)`, and the `AS T [ ]` just before it.
            let mut depth = 0;
            let mut close = None;
            for (j, t) in toks.iter().enumerate().skip(i + 1) {
                match t {
                    Tok::Op(o) if o == "(" => depth += 1,
                    Tok::Op(o) if o == ")" => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(j);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(close) = close
                && close >= i + 6
                && op(toks.get(close - 1), "]")
                && op(toks.get(close - 2), "[")
                && matches!(toks.get(close - 3), Some(Tok::Word(_)))
                && word(toks.get(close - 4), "AS")
                && !toks[i + 2..close - 4].contains(&Tok::Placeholder)
                && array_op(close + 1)
            {
                out.extend_from_slice(&toks[i + 2..close - 4]);
                n += 1;
                i = close + 1;
                continue;
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    (out, n)
}

/// loco-orm sends an array as its text form under a cast, `CAST(? AS text[])`.
/// Each such cast becomes one placeholder; the second result is the position of
/// those placeholders among all of the statement's.
fn collapse_array_casts(toks: &[Tok]) -> (Vec<Tok>, Vec<usize>) {
    let word = |t: Option<&Tok>, w: &str| matches!(t, Some(Tok::Word(x)) if x == w);
    let op = |t: Option<&Tok>, o: &str| matches!(t, Some(Tok::Op(x)) if x == o);
    let (mut out, mut arrays) = (Vec::new(), Vec::new());
    let mut placeholders = 0;
    let mut i = 0;
    while i < toks.len() {
        let cast = word(toks.get(i), "CAST")
            && op(toks.get(i + 1), "(")
            && toks.get(i + 2) == Some(&Tok::Placeholder)
            && word(toks.get(i + 3), "AS")
            && matches!(toks.get(i + 4), Some(Tok::Word(_)))
            && op(toks.get(i + 5), "[")
            && op(toks.get(i + 6), "]")
            && op(toks.get(i + 7), ")");
        if cast {
            arrays.push(placeholders);
            placeholders += 1;
            out.push(Tok::Placeholder);
            i += 8;
            continue;
        }
        if toks[i] == Tok::Placeholder {
            placeholders += 1;
        }
        out.push(toks[i].clone());
        i += 1;
    }
    (out, arrays)
}

/// The elements of a PostgreSQL array literal (`{a,"b c"}`), or `None` if the text
/// is not one. Quotes and backslash escapes are resolved.
fn array_elements(text: &str) -> Option<Vec<String>> {
    let inner = text.trim().strip_prefix('{')?.strip_suffix('}')?;
    let mut items = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut escaped, mut any) = (false, false, false);
    for ch in inner.chars() {
        any = true;
        if escaped {
            current.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            quoted = !quoted;
        } else if ch == ',' && !quoted {
            items.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    if any {
        items.push(current);
    }
    Some(items)
}

/// Do two array literals hold the same elements, in order?
fn arrays_equal(rails: &str, bound: &str) -> bool {
    match (array_elements(rails), array_elements(bound)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

// ---- the harness schema (star-vs-columns, result-type-cast) ---------------------

/// What `result-type-cast` needs to know of a column's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeClass {
    /// An integer type: its `SUM` is cast to `BIGINT`.
    Integer,
    /// A floating-point type: its `SUM` is cast to `DOUBLE PRECISION`.
    Float,
    /// Anything else (decimal, text, ...): loco-orm casts no aggregate of it.
    Other,
}

impl TypeClass {
    fn of(sql_type: &str) -> Self {
        let t = sql_type.trim().to_ascii_uppercase();
        let base = t.split(['(', ' ']).next().unwrap_or("");
        match base {
            "BIGINT" | "INTEGER" | "INT" | "SMALLINT" | "INT2" | "INT4" | "INT8" => Self::Integer,
            "REAL" | "DOUBLE" | "FLOAT" | "FLOAT4" | "FLOAT8" => Self::Float,
            _ => Self::Other,
        }
    }
}

/// Tables and their columns, in schema order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Schema {
    tables: Vec<(String, Vec<(String, TypeClass)>)>,
}

impl Schema {
    /// The Arel tables: `src/arel_schema.sql`.
    #[must_use]
    pub fn arel() -> &'static Self {
        static S: OnceLock<Schema> = OnceLock::new();
        S.get_or_init(|| Self::from_ddl(include_str!("arel_schema.sql")))
    }

    /// The Rails test schema: `src/schema/columns.tsv` (generated with the models).
    #[must_use]
    pub fn active_record() -> &'static Self {
        static S: OnceLock<Schema> = OnceLock::new();
        S.get_or_init(|| Self::from_tsv(include_str!("schema/columns.tsv")))
    }

    /// The tables of a script of `CREATE TABLE "t" ("c" TYPE ..., ...)` statements.
    #[must_use]
    pub fn from_ddl(script: &str) -> Self {
        let toks = tokens(script);
        let mut tables = Vec::new();
        let mut i = 0;
        while i + 3 < toks.len() {
            let head = (&toks[i], &toks[i + 1], &toks[i + 2], &toks[i + 3]);
            let (Tok::Word(create), Tok::Word(table), Tok::Ident(name), Tok::Op(open)) = head
            else {
                i += 1;
                continue;
            };
            if create != "CREATE" || table != "TABLE" || open != "(" {
                i += 1;
                continue;
            }
            i += 4;
            let mut columns = Vec::new();
            // One column definition per comma at depth 1.
            let mut item: Vec<&Tok> = Vec::new();
            let mut depth = 1;
            while i < toks.len() && depth > 0 {
                let t = &toks[i];
                i += 1;
                match t {
                    Tok::Op(paren) if paren == "(" => depth += 1,
                    Tok::Op(paren) if paren == ")" => depth -= 1,
                    _ => {}
                }
                let end = depth == 0 || (depth == 1 && *t == Tok::Op(",".into()));
                if !end {
                    item.push(t);
                    continue;
                }
                if let [Tok::Ident(col), Tok::Word(ty), ..] = item.as_slice() {
                    columns.push((col.clone(), TypeClass::of(ty)));
                }
                item.clear();
            }
            tables.push((name.clone(), columns));
        }
        Self { tables }
    }

    /// The tables of `columns.tsv` (`table column sqlite_type pg_type ...`, a
    /// header line first), types read from the PostgreSQL column.
    #[must_use]
    pub fn from_tsv(tsv: &str) -> Self {
        let mut tables: Vec<(String, Vec<(String, TypeClass)>)> = Vec::new();
        for line in tsv.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            let [table, column, _, pg, ..] = f.as_slice() else {
                continue;
            };
            let col = ((*column).to_owned(), TypeClass::of(pg));
            match tables.last_mut() {
                Some((t, cols)) if t == table => cols.push(col),
                _ => tables.push(((*table).to_owned(), vec![col])),
            }
        }
        Self { tables }
    }

    /// The columns of `table`, in schema order.
    #[must_use]
    pub fn columns(&self, table: &str) -> Option<&[(String, TypeClass)]> {
        self.tables
            .iter()
            .find(|(t, _)| t == table)
            .map(|(_, c)| c.as_slice())
    }
}

fn op(t: &Tok, o: &str) -> bool {
    matches!(t, Tok::Op(x) if x == o)
}

fn word(t: &Tok, w: &str) -> bool {
    matches!(t, Tok::Word(x) if x == w)
}

/// `"q"."c1" , "q"."c2" , ...`: every column of `table`, qualified by `q`.
fn column_list(out: &mut Vec<Tok>, q: &str, table: &str, schema: &Schema) -> Option<()> {
    let cols = schema.columns(table)?;
    for (n, (c, _)) in cols.iter().enumerate() {
        if n > 0 {
            out.push(Tok::Op(",".into()));
        }
        out.extend([
            Tok::Ident(q.into()),
            Tok::Op(".".into()),
            Tok::Ident(c.clone()),
        ]);
    }
    (!cols.is_empty()).then_some(())
}

/// The tables after the `FROM` that closes the projection starting at `from`:
/// `(table, qualifier)` in order, through `JOIN`s and commas. `None` for anything
/// that is not a quoted schema table (a subquery, a common table, a bare name).
fn from_tables(toks: &[Tok], from: usize) -> Option<Vec<(String, String)>> {
    let mut depth = 0usize;
    let mut i = from;
    loop {
        let t = toks.get(i)?;
        if op(t, "(") {
            depth += 1;
        } else if op(t, ")") {
            depth = depth.checked_sub(1)?;
        } else if depth == 0 && word(t, "FROM") {
            break;
        }
        i += 1;
    }
    i += 1;
    let mut tables = Vec::new();
    loop {
        // A quoted table, or the bare one a verbatim `from` writes (`FROM edges /*! USE INDEX … */`).
        let table = match toks.get(i) {
            Some(Tok::Ident(table)) => table.clone(),
            Some(Tok::Word(w)) if !["SELECT", "LATERAL", "ONLY"].contains(&w.as_str()) => {
                w.to_ascii_lowercase()
            }
            _ => return None,
        };
        let table = &table;
        i += 1;
        if toks.get(i).is_some_and(|t| word(t, "AS")) {
            i += 1;
        }
        let q = match toks.get(i) {
            Some(Tok::Ident(alias)) => {
                i += 1;
                alias.clone()
            }
            _ => table.clone(),
        };
        tables.push((table.clone(), q));
        // Skip an `ON` condition, then look for the next table.
        let mut depth = 0usize;
        loop {
            let Some(t) = toks.get(i) else {
                return Some(tables);
            };
            if op(t, "(") {
                depth += 1;
            } else if op(t, ")") {
                let Some(d) = depth.checked_sub(1) else {
                    return Some(tables);
                };
                depth = d;
            } else if depth == 0 && (op(t, ",") || word(t, "JOIN")) {
                i += 1;
                break;
            } else if depth == 0
                && matches!(t, Tok::Word(w) if matches!(w.as_str(),
                    "WHERE" | "GROUP" | "HAVING" | "ORDER" | "LIMIT" | "OFFSET" | "UNION"
                    | "INTERSECT" | "EXCEPT" | "WINDOW" | "FOR" | "RETURNING"))
            {
                return Some(tables);
            }
            i += 1;
        }
    }
}

/// `schema` plus the common tables the statement defines itself: `"t" AS (SELECT
/// …)` is a table whose columns are those of its select (D79), either the columns
/// of the table a `*` reads or the names of a list of plain columns. A common
/// table whose columns cannot be read that way is not added, so a star over it
/// still fails to expand.
fn with_common_tables(toks: &[Tok], schema: &Schema) -> Schema {
    let mut schema = schema.clone();
    for i in 0..toks.len() {
        let (Some(Tok::Ident(name)), Some(a), Some(open), Some(select)) = (
            toks.get(i),
            toks.get(i + 1),
            toks.get(i + 2),
            toks.get(i + 3),
        ) else {
            continue;
        };
        if !(word(a, "AS") && op(open, "(") && word(select, "SELECT")) {
            continue;
        }
        let first = i + 4;
        let columns = if toks.get(first).is_some_and(|t| op(t, "*")) {
            from_tables(toks, first + 1).and_then(|tables| match tables.as_slice() {
                [(table, _)] => schema.columns(table).map(<[_]>::to_vec),
                _ => None,
            })
        } else {
            plain_columns(&toks[first..], &schema)
        };
        if let Some(columns) = columns {
            schema.tables.push((name.clone(), columns));
        }
    }
    schema
}

/// The select list `"t"."a", "t"."b" FROM` as columns, with the types `schema`
/// gives them. `None` for anything but qualified columns.
fn plain_columns(toks: &[Tok], schema: &Schema) -> Option<Vec<(String, TypeClass)>> {
    let mut columns = Vec::new();
    let mut i = 0;
    loop {
        let [Tok::Ident(table), dot, Tok::Ident(column)] = toks.get(i..i + 3)? else {
            return None;
        };
        if !op(dot, ".") {
            return None;
        }
        let class = schema
            .columns(table)
            .and_then(|cols| cols.iter().find(|(c, _)| c == column))
            .map_or(TypeClass::Other, |(_, class)| *class);
        columns.push((column.clone(), class));
        i += 3;
        match toks.get(i)? {
            t if op(t, ",") => i += 1,
            t if word(t, "FROM") => return Some(columns),
            _ => return None,
        }
    }
}

/// `star-vs-columns`: Rails' `*` (right after `SELECT`) or `"t".*`, replaced by
/// every column of the table(s) in schema order, qualified as loco-orm writes
/// them. A bare `*` takes the tables of its `FROM`. `None` when a star's tables
/// are not in `schema`; otherwise the rewritten tokens and how many stars.
fn expand_stars(toks: &[Tok], schema: &Schema) -> Option<(Vec<Tok>, usize)> {
    let schema = &with_common_tables(toks, schema);
    let mut out = Vec::with_capacity(toks.len());
    let mut n = 0;
    for (i, t) in toks.iter().enumerate() {
        if !op(t, "*") {
            out.push(t.clone());
            continue;
        }
        let prev = i.checked_sub(1).map(|p| &toks[p]);
        if prev.is_some_and(|p| word(p, "SELECT")) {
            n += 1;
            for (k, (table, q)) in from_tables(toks, i + 1)?.iter().enumerate() {
                if k > 0 {
                    out.push(Tok::Op(",".into()));
                }
                column_list(&mut out, q, table, schema)?;
            }
        } else if prev.is_some_and(|p| op(p, "."))
            && let Some(Tok::Ident(table)) = i.checked_sub(2).map(|p| &toks[p])
        {
            n += 1;
            out.truncate(out.len() - 2);
            // `"t" AS "a"`: the star over the alias reads the table's columns, qualified by it.
            let source = toks
                .windows(3)
                .find_map(|w| match w {
                    [Tok::Ident(t), a, Tok::Ident(alias)] if word(a, "AS") && alias == table => {
                        Some(t)
                    }
                    _ => None,
                })
                // Postgres (and Rails on it) spell the alias without `AS`: `"t" "a"`.
                .or_else(|| {
                    toks.windows(3).find_map(|w| match w {
                        [Tok::Word(f), Tok::Ident(t), Tok::Ident(alias)]
                            if f == "FROM" && alias == table =>
                        {
                            Some(t)
                        }
                        _ => None,
                    })
                })
                .unwrap_or(table);
            column_list(&mut out, table, source, schema)?;
        } else {
            out.push(t.clone());
        }
    }
    Some((out, n))
}

/// `empty-projection` (D273): Arel's `SELECT FROM "t" ..` (a select manager with no projection,
/// which states no columns) against loco-orm's `SELECT "t"."a", .. FROM "t" ..`. Holds only where
/// Rails' statement has `FROM` straight after `SELECT` and loco-orm's list is plain columns of the
/// table Rails reads from; the loco list is then dropped and the rest must be identical.
/// See `unbounded-limit` in `reason_holds`.
#[allow(
    clippy::many_single_char_names,
    reason = "single-letter names mirror the SQL being built"
)]
fn fold_unbounded_limit(
    rails: &[Tok],
    loco: &[Tok],
    binds: &[Value],
) -> Option<(Vec<Tok>, Vec<Tok>, Vec<Value>)> {
    let at = loco
        .windows(2)
        .position(|w| word(&w[0], "LIMIT") && w[1] == Tok::Placeholder)?;
    let ordinal = loco[..at]
        .iter()
        .filter(|t| **t == Tok::Placeholder)
        .count();
    if binds.get(ordinal) != Some(&Value::I64(i64::MAX)) {
        return None;
    }
    let mut l = loco.to_vec();
    l.drain(at..at + 2);
    let mut b = binds.to_vec();
    b.remove(ordinal);
    let mut r = rails.to_vec();
    if let Some(p) = r.iter().position(|t| word(t, "LIMIT")) {
        let end = match (r.get(p + 1), r.get(p + 2)) {
            (Some(Tok::Op(m)), Some(Tok::Num(n))) if m == "-" && n == "1" => p + 3,
            (Some(Tok::Num(n)), _) if n == "18446744073709551615" => p + 2,
            _ => return None,
        };
        r.drain(p..end);
    }
    Some((r, l, b))
}

fn drop_listed_columns(rails: &[Tok], loco: &[Tok]) -> Option<Vec<Tok>> {
    // The table of Rails' first projection-less select (`SELECT FROM "users"`), also inside the parentheses
    // Arel puts around a set operation (D2163).
    let source = rails.windows(3).find_map(|w| match w {
        [Tok::Word(s), Tok::Word(f), Tok::Ident(t)] if s == "SELECT" && f == "FROM" => Some(t),
        _ => None,
    })?;
    let mut out = Vec::with_capacity(loco.len());
    let mut dropped = 0;
    let mut i = 0;
    while i < loco.len() {
        out.push(loco[i].clone());
        if word(&loco[i], "SELECT")
            && let Some(rel) = loco[i + 1..].iter().position(|t| word(t, "FROM"))
        {
            let list = &loco[i + 1..i + 1 + rel];
            // `"t"."a" , "t"."b"`: every entry a column of the source.
            let columns = !list.is_empty()
                && list.split(|t| op(t, ",")).all(|entry| {
                    matches!(entry, [Tok::Ident(t), Tok::Op(dot), Tok::Ident(_)] if dot == "." && t == source)
                });
            if columns {
                dropped += 1;
                i += rel + 1;
                continue;
            }
        }
        i += 1;
    }
    (dropped > 0).then_some(out)
}

/// `derived-alias-names` (D247): Arel writes the literal names of `SELECT name FROM (SELECT * FROM
/// zomg) foo` bare; loco-orm quotes every name and qualifies the outer column by the derived
/// table's alias (`SELECT "foo"."name" FROM (SELECT .. FROM "zomg") AS "foo"`). It holds only for
/// that one shape: a select list of bare names over `( SELECT * FROM <table> ) [AS] <alias>`, the
/// inner list exactly `*`, the table (bare or quoted) one of the schema's tables, the alias bare.
/// The bare table and alias become quoted lower-case identifiers and each outer name
/// `alias.name`; any other shape is `None`. An outer name the table lacks (`lol`) is kept: the
/// token-for-token comparison with loco-orm's statement decides whether the port selects that name.
fn fold_derived_names(toks: &[Tok], schema: &Schema) -> Option<Vec<Tok>> {
    if !toks.first().is_some_and(|t| word(t, "SELECT")) {
        return None;
    }
    let from = toks.iter().position(|t| word(t, "FROM"))?;
    if !toks.get(from + 1).is_some_and(|t| op(t, "(")) {
        return None;
    }
    // The inner select: `( SELECT * FROM <table> )`, no deeper nesting.
    let close = toks
        .iter()
        .skip(from + 2)
        .position(|t| op(t, ")"))
        .map(|k| k + from + 2)?;
    let inner = &toks[from + 2..close];
    let [Tok::Word(select), Tok::Op(star), Tok::Word(inner_from), table] = inner else {
        return None;
    };
    if select != "SELECT" || star != "*" || inner_from != "FROM" {
        return None;
    }
    let table = match table {
        Tok::Word(t) | Tok::Ident(t) => t.to_ascii_lowercase(),
        _ => return None,
    };
    schema.columns(&table)?;
    // `[AS] alias` and nothing after.
    let mut rest = &toks[close + 1..];
    let has_as = rest.first().is_some_and(|t| word(t, "AS"));
    if has_as {
        rest = &rest[1..];
    }
    // The tokenizer reads the name after `AS` as an identifier.
    let [Tok::Word(alias) | Tok::Ident(alias)] = rest else {
        return None;
    };
    let alias = alias.to_ascii_lowercase();
    // The outer list: bare names separated by commas, each read from the derived table. The
    // name need not be a column of the inner table (the database decides); the comparison with
    // loco-orm's statement, token for token, is what ties it to the port's column.
    let list = &toks[1..from];
    if list.is_empty() {
        return None;
    }
    let mut out = vec![Tok::Word("SELECT".into())];
    for (k, t) in list.iter().enumerate() {
        match t {
            Tok::Word(name) if k % 2 == 0 => {
                out.extend([
                    Tok::Ident(alias.clone()),
                    Tok::Op(".".into()),
                    Tok::Ident(name.to_ascii_lowercase()),
                ]);
            }
            Tok::Op(c) if k % 2 == 1 && c == "," => out.push(t.clone()),
            _ => return None,
        }
    }
    out.extend([
        Tok::Word("FROM".into()),
        Tok::Op("(".into()),
        Tok::Word("SELECT".into()),
        Tok::Op("*".into()),
        Tok::Word("FROM".into()),
        Tok::Ident(table),
        Tok::Op(")".into()),
    ]);
    if has_as {
        out.push(Tok::Word("AS".into()));
    }
    out.push(Tok::Ident(alias));
    Some(out)
}

/// `unqualified-column` (D79): a bare column name in a select list of Rails'
/// (`SELECT id FROM "users"`) is the column of the one table that select reads,
/// written as loco-orm qualifies it. It holds only where the name cannot mean
/// anything else: the select's `FROM` is exactly one schema table, with no join,
/// and that table has a column of that name. Returns the rewritten tokens and how
/// many names were qualified.
fn qualify_columns(toks: &[Tok], schema: &Schema) -> (Vec<Tok>, usize) {
    // `comments.body` written bare (D173): a table and a column of that table, as identifiers.
    let mut owned: Vec<Tok> = Vec::with_capacity(toks.len());
    let mut k = 0;
    let mut bare = 0;
    while k < toks.len() {
        // The qualifier is a bare word, or the bare lower-case one `tokens()` already folded.
        let qualifier = match &toks[k] {
            Tok::Word(t) => Some(t),
            Tok::Ident(t) if !t.chars().any(char::is_uppercase) => Some(t),
            _ => None,
        };
        if let (Some(t), Some(Tok::Op(dot)), Some(Tok::Word(c))) =
            (qualifier, toks.get(k + 1), toks.get(k + 2))
            && dot == "."
        {
            let hit = schema.columns(&t.to_ascii_lowercase()).and_then(|cols| {
                cols.iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(c))
                    .map(|(name, _)| name.clone())
            });
            if let Some(col) = hit {
                owned.extend([
                    Tok::Ident(t.to_ascii_lowercase()),
                    Tok::Op(".".into()),
                    Tok::Ident(col),
                ]);
                bare += 1;
                k += 3;
                continue;
            }
        }
        owned.push(toks[k].clone());
        k += 1;
    }
    let toks = owned.as_slice();
    let mut out = Vec::with_capacity(toks.len());
    let mut n = bare;
    for (i, t) in toks.iter().enumerate() {
        let column = (|| {
            let Tok::Word(name) = t else { return None };
            let prev = toks.get(i.checked_sub(1)?)?;
            let next = toks.get(i + 1)?;
            // `ORDER BY title DESC`: a bare name after `BY` (D169), read against the `FROM` before it.
            let by = word(prev, "BY")
                && (word(next, "ASC") || word(next, "DESC") || word(next, "LIMIT"));
            // `WHERE replies_count > 0` (D173): a bare name that opens a comparison, read against
            // the `FROM` before it.
            let cmp = matches!(next, Tok::Op(o) if ["<", ">", "=", "<=", ">=", "<>", "!="].contains(&o.as_str()))
                || word(next, "LIKE")
                || word(next, "IN")
                || word(next, "IS");
            let by = by
                || ((word(prev, "WHERE")
                    || word(prev, "AND")
                    || word(prev, "OR")
                    || op(prev, "("))
                    && cmp);
            if !by
                && (!(word(prev, "SELECT") || op(prev, ","))
                    || !(word(next, "FROM") || op(next, ",")))
            {
                return None;
            }
            let start = if by {
                toks[..i].iter().rposition(|t| word(t, "FROM"))?
            } else {
                i + 1
            };
            let tables = from_tables(toks, start)?;
            let [(table, q)] = tables.as_slice() else {
                return None;
            };
            let (column, _) = schema
                .columns(table)?
                .iter()
                .find(|(c, _)| c.eq_ignore_ascii_case(name))?;
            Some((q.clone(), column.clone()))
        })();
        if let Some((q, column)) = column {
            n += 1;
            out.extend([Tok::Ident(q), Tok::Op(".".into()), Tok::Ident(column)]);
        } else {
            out.push(t.clone());
        }
    }
    (out, n)
}

/// `exists-select-list` (D79): `EXISTS (SELECT <list> FROM …)` is true when the
/// subquery returns a row, whatever `<list>` is, so the list is dropped on both
/// sides. Returns the rewritten tokens and the lists dropped; the reason holds only
/// when the two sides' lists differ.
fn drop_exists_lists(toks: &[Tok]) -> (Vec<Tok>, Vec<Vec<Tok>>) {
    let mut out = Vec::with_capacity(toks.len());
    let mut n = Vec::new();
    let mut i = 0;
    while let Some(t) = toks.get(i) {
        out.push(t.clone());
        i += 1;
        let opens = word(t, "EXISTS")
            && toks.get(i).is_some_and(|t| op(t, "("))
            && toks.get(i + 1).is_some_and(|t| word(t, "SELECT"));
        if !opens {
            continue;
        }
        // The end of the list: the `FROM` of this select, outside any parentheses.
        let mut depth = 0usize;
        let mut end = None;
        for (j, t) in toks.iter().enumerate().skip(i + 2) {
            if op(t, "(") {
                depth += 1;
            } else if op(t, ")") {
                let Some(d) = depth.checked_sub(1) else { break };
                depth = d;
            } else if depth == 0 && word(t, "FROM") {
                end = Some(j);
                break;
            }
        }
        if let Some(end) = end {
            out.extend([toks[i].clone(), toks[i + 1].clone()]);
            n.push(toks[i + 2..end].to_vec());
            i = end;
        }
    }
    (out, n)
}

/// `count-derived-table` (D89): `SELECT COUNT(x) FROM (SELECT [DISTINCT] <list> FROM …)
/// [AS] <alias>` with the alias and the inner select list taken out: Rails writes
/// `1 AS one` (or `"t".*`) and `subquery_for_count`, loco-orm the columns and its own
/// alias. For `COUNT(*)` the list is dropped; for `COUNT(col)` the list is kept but
/// its trailing `AS col` and the outer `col` are both renamed to one fixed name.
/// `None` when the text is not that shape.
#[allow(
    clippy::too_many_lines,
    reason = "one Rails test row ported as a single function; splitting it would diverge from the Rails test it mirrors"
)]
fn normal_derived_count(toks: &[Tok]) -> Option<Vec<Tok>> {
    // `SELECT /*+ hint */ COUNT(..) FROM (..)`: Rails and loco-orm both put the optimizer hints
    // on the counting select (D3771). The comment is carried over as it stands, so it still
    // compares token by token.
    if toks.len() > 4
        && word(&toks[0], "SELECT")
        && op(&toks[1], "/")
        && op(&toks[2], "*")
        && op(&toks[3], "+")
    {
        let close = (4..toks.len() - 1).find(|&i| op(&toks[i], "*") && op(&toks[i + 1], "/"))?;
        let mut bare = vec![toks[0].clone()];
        bare.extend_from_slice(&toks[close + 2..]);
        let mut out = normal_derived_count(&bare)?;
        out.splice(1..1, toks[1..close + 2].iter().cloned());
        return Some(out);
    }
    let matching = |open: usize| {
        let mut depth = 0usize;
        (open..toks.len()).find(|&i| {
            if op(&toks[i], "(") {
                depth += 1;
            } else if op(&toks[i], ")") {
                depth -= 1;
            }
            depth == 0
        })
    };
    if !word(toks.first()?, "SELECT") || !word(toks.get(1)?, "COUNT") || !op(toks.get(2)?, "(") {
        return None;
    }
    let arg_end = matching(2)?;
    let star = matches!(&toks[3..arg_end], [t] if op(t, "*"));
    let name = match &toks[3..arg_end] {
        [Tok::Ident(n)] => Some(n.clone()),
        // A bare name is folded to lower case, like a bare alias.
        [Tok::Word(n)] => Some(n.to_lowercase()),
        _ => None,
    };
    if !star && name.is_none() {
        return None;
    }
    if !word(toks.get(arg_end + 1)?, "FROM") || !op(toks.get(arg_end + 2)?, "(") {
        return None;
    }
    let inner_end = matching(arg_end + 2)?;
    let inner = &toks[arg_end + 3..inner_end];
    // The alias: `[AS] <ident>` and nothing after.
    let tail = &toks[inner_end + 1..];
    let tail = match tail {
        [a, rest @ ..] if word(a, "AS") => rest,
        other => other,
    };
    if !matches!(tail, [Tok::Ident(_) | Tok::Word(_)]) || !word(inner.first()?, "SELECT") {
        return None;
    }
    let distinct = inner.get(1).is_some_and(|t| word(t, "DISTINCT"));
    let list_at = if distinct { 2 } else { 1 };
    let mut depth = 0usize;
    let from = (list_at..inner.len()).find(|&i| {
        if op(&inner[i], "(") {
            depth += 1;
        } else if op(&inner[i], ")") {
            depth = depth.saturating_sub(1);
        }
        depth == 0 && word(&inner[i], "FROM")
    })?;
    let fixed = || Tok::Ident("count_column".into());
    let mut out = vec![
        Tok::Word("SELECT".into()),
        Tok::Word("COUNT".into()),
        Tok::Op("(".into()),
    ];
    out.push(if star { Tok::Op("*".into()) } else { fixed() });
    out.extend([
        Tok::Op(")".into()),
        Tok::Word("FROM".into()),
        Tok::Op("(".into()),
    ]);
    out.push(Tok::Word("SELECT".into()));
    if distinct {
        out.push(Tok::Word("DISTINCT".into()));
    }
    if !star {
        let mut list = inner[list_at..from].to_vec();
        let n = list.len();
        if n >= 2
            && word(&list[n - 2], "AS")
            && matches!(&list[n - 1], Tok::Ident(a) if Some(a) == name.as_ref())
        {
            list[n - 1] = fixed();
        }
        out.extend(list);
    }
    // SQLite spells "no limit" `LIMIT -1`; loco binds it.
    let mut rest = inner[from..].to_vec();
    while let Some(at) = rest.windows(3).position(|w| {
        word(&w[0], "LIMIT") && op(&w[1], "-") && matches!(&w[2], Tok::Num(n) if n == "1")
    }) {
        rest.splice(at + 1..at + 3, [Tok::Placeholder]);
    }
    out.extend(rest);
    out.extend([
        Tok::Op(")".into()),
        Tok::Word("AS".into()),
        Tok::Ident("subquery".into()),
    ]);
    Some(out)
}

/// `not-equal-spelling`: `!=` and `<>` are one operator; fold to `<>`.
fn fold_not_equal(toks: Vec<Tok>) -> Vec<Tok> {
    toks.into_iter()
        .map(|t| {
            if op(&t, "!=") {
                Tok::Op("<>".into())
            } else {
                t
            }
        })
        .collect()
}

/// The type loco-orm casts `agg(args)` to (SPEC §6): `COUNT` -> `BIGINT`, `AVG` ->
/// `DOUBLE PRECISION`, `SUM`/`MIN`/`MAX` of one schema column by its type
/// (integer -> `BIGINT`, float -> `DOUBLE PRECISION`, anything else: no cast).
/// loco-orm spells both types the same on SQLite and PostgreSQL
/// (`render::expr`, `Node::Cast`).
fn result_cast(agg: &str, args: &[Tok], schema: &Schema) -> Option<&'static [&'static str]> {
    const BIGINT: &[&str] = &["BIGINT"];
    const DOUBLE: &[&str] = &["DOUBLE", "PRECISION"];
    match agg {
        "COUNT" => Some(BIGINT),
        "AVG" => Some(DOUBLE),
        "SUM" | "MIN" | "MAX" => {
            let args = match args {
                [Tok::Word(d), rest @ ..] if d == "DISTINCT" => rest,
                _ => args,
            };
            let [Tok::Ident(t), dot, Tok::Ident(c)] = args else {
                return None;
            };
            if !op(dot, ".") {
                return None;
            }
            let (_, class) = schema.columns(t)?.iter().find(|(name, _)| name == c)?;
            match class {
                TypeClass::Integer => Some(BIGINT),
                TypeClass::Float => Some(DOUBLE),
                TypeClass::Other => None,
            }
        }
        _ => None,
    }
}

/// `result-type-cast`: `CAST ( AGG ( args ) AS <type> )` in loco-orm's text
/// becomes `AGG ( args )` where `<type>` is exactly [`result_cast`]'s. Other casts
/// stay. Returns the rewritten tokens and how many casts went.
fn strip_result_casts(toks: &[Tok], schema: &Schema) -> (Vec<Tok>, usize) {
    let mut out = Vec::with_capacity(toks.len());
    let mut n = 0;
    let mut i = 0;
    while i < toks.len() {
        if let Some((inner, next)) = result_cast_at(toks, i, schema) {
            out.extend_from_slice(inner);
            n += 1;
            i = next;
        } else {
            out.push(toks[i].clone());
            i += 1;
        }
    }
    (out, n)
}

/// At `i`, a `CAST` of an aggregate to its result type: the aggregate's tokens and
/// the index after the closing parenthesis.
fn result_cast_at<'t>(toks: &'t [Tok], i: usize, schema: &Schema) -> Option<(&'t [Tok], usize)> {
    if !word(toks.get(i)?, "CAST") || !op(toks.get(i + 1)?, "(") {
        return None;
    }
    // A `DISTINCT` aggregate is written `CAST((AVG(DISTINCT x)) AS ..)`: the aggregate in its own parentheses.
    let wrapped = op(toks.get(i + 2)?, "(") && matches!(toks.get(i + 3), Some(Tok::Word(_)));
    let at = i + usize::from(wrapped);
    let Tok::Word(agg) = toks.get(at + 2)? else {
        return None;
    };
    if !op(toks.get(at + 3)?, "(") {
        return None;
    }
    // The aggregate's closing parenthesis.
    let mut depth = 0usize;
    let mut close = at + 3;
    loop {
        let t = toks.get(close)?;
        if op(t, "(") {
            depth += 1;
        } else if op(t, ")") {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
        close += 1;
    }
    let want = result_cast(agg, &toks[at + 4..close], schema)?;
    let mut after = close + 1;
    if wrapped {
        if !op(toks.get(after)?, ")") {
            return None;
        }
        after += 1;
    }
    if !word(toks.get(after)?, "AS") {
        return None;
    }
    let ty = toks.get(after + 1..after + 1 + want.len())?;
    if !ty.iter().zip(want).all(|(t, w)| word(t, w)) {
        return None;
    }
    let end = after + 1 + want.len();
    op(toks.get(end)?, ")").then_some((&toks[at + 2..=close], end + 1))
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
        // Rails' abstract quoting writes a boolean as `'t'` / `'f'` (D83).
        Value::Bool(b) => return lit == if *b { "t" } else { "f" },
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
        .or_else(|| s.strip_suffix(" +0000"))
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

/// The spans of the `WHERE` / `ON` conditions of `toks` (after the keyword, up to the next clause
/// keyword or the closing parenthesis that ends the enclosing group).
fn condition_spans(toks: &[Tok]) -> Vec<(usize, usize)> {
    let stop = |w: &str| {
        matches!(
            w,
            "JOIN"
                | "INNER"
                | "LEFT"
                | "RIGHT"
                | "FULL"
                | "CROSS"
                | "WHERE"
                | "GROUP"
                | "HAVING"
                | "ORDER"
                | "LIMIT"
                | "OFFSET"
                | "UNION"
                | "RETURNING"
                | "WINDOW"
                | "FOR"
        )
    };
    let mut spans = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if matches!(&toks[i], Tok::Word(w) if w == "WHERE" || w == "ON") {
            let start = i + 1;
            let mut depth = 0usize;
            let mut end = start;
            while end < toks.len() {
                match &toks[end] {
                    Tok::Op(o) if o == "(" => depth += 1,
                    Tok::Op(o) if o == ")" => {
                        if depth == 0 {
                            break;
                        }
                        depth -= 1;
                    }
                    Tok::Word(w) if depth == 0 && stop(w) => break,
                    _ => {}
                }
                end += 1;
            }
            spans.push((start, end));
            i = end;
        } else {
            i += 1;
        }
    }
    spans
}

/// `toks[span]` split at the top-level `AND`s. The `AND` of a `BETWEEN a AND b` is part of its
/// term; `None` when the condition has a top-level `OR`, whose precedence makes the order of the
/// other terms matter (`a AND b OR c` is not `b OR c AND a`).
fn and_terms(toks: &[Tok], (start, end): (usize, usize)) -> Option<Vec<Vec<Tok>>> {
    let mut terms = vec![Vec::new()];
    let mut depth = 0usize;
    let mut between = false;
    for t in &toks[start..end] {
        match t {
            Tok::Op(o) if o == "(" => depth += 1,
            Tok::Op(o) if o == ")" => depth = depth.saturating_sub(1),
            Tok::Word(w) if depth == 0 && w == "OR" => return None,
            Tok::Word(w) if depth == 0 && w == "BETWEEN" => between = true,
            Tok::Word(w) if depth == 0 && w == "AND" => {
                if between {
                    between = false;
                } else {
                    terms.push(Vec::new());
                    continue;
                }
            }
            _ => {}
        }
        if let Some(term) = terms.last_mut() {
            term.push(t.clone());
        }
    }
    Some(terms)
}

/// A term with every literal read as a placeholder, to match a Rails literal with loco-orm's bind.
fn term_key(term: &[Tok]) -> Vec<Tok> {
    term.iter()
        .map(|t| match t {
            Tok::Str(_) | Tok::Num(_) => Tok::Placeholder,
            other => other.clone(),
        })
        .collect()
}

/// `toks` without the parentheses of each group that is only `AND` terms: one that follows
/// `ON`, `WHERE` or `AND`, does not open a subquery (`SELECT`), and holds no `OR` at its own
/// depth. Any other group stays.
fn drop_and_groups(toks: &[Tok]) -> Vec<Tok> {
    let is = |t: &Tok, w: &str| matches!(t, Tok::Word(x) if x == w);
    let mut drop = vec![false; toks.len()];
    let mut open: Vec<(usize, bool, bool)> = Vec::new(); // (index, may drop, saw OR)
    for (i, t) in toks.iter().enumerate() {
        match t {
            Tok::Op(o) if o == "(" => {
                let after = i > 0
                    && (is(&toks[i - 1], "ON")
                        || is(&toks[i - 1], "WHERE")
                        || is(&toks[i - 1], "AND"))
                    && !toks.get(i + 1).is_some_and(|n| is(n, "SELECT"));
                open.push((i, after, false));
            }
            Tok::Op(o) if o == ")" => {
                if let Some((at, may, or)) = open.pop()
                    && may
                    && !or
                {
                    drop[at] = true;
                    drop[i] = true;
                }
            }
            t if is(t, "OR") => {
                if let Some(top) = open.last_mut() {
                    top.2 = true;
                }
            }
            _ => {}
        }
    }
    toks.iter()
        .zip(&drop)
        .filter(|(_, d)| !**d)
        .map(|(t, _)| t.clone())
        .collect()
}

/// `rails` with the `AND` terms of each `WHERE` / `ON` put in the order `loco` has them; `None`
/// unless every condition holds the same terms (literals read as placeholders) in both.
fn reorder_and_terms(rails: &[Tok], loco: &[Tok]) -> Option<Vec<Tok>> {
    let (rs, ls) = (condition_spans(rails), condition_spans(loco));
    if rs.len() != ls.len() {
        return None;
    }
    let mut out: Vec<Tok> = Vec::with_capacity(rails.len());
    let mut at = 0;
    for (&r, &l) in rs.iter().zip(&ls) {
        out.extend_from_slice(&rails[at..r.0]);
        let mut pool = and_terms(rails, r)?;
        let mut ordered: Vec<Vec<Tok>> = Vec::new();
        for want in and_terms(loco, l)? {
            let key = term_key(&want);
            let found = pool.iter().position(|t| term_key(t) == key)?;
            ordered.push(pool.remove(found));
        }
        if !pool.is_empty() {
            return None;
        }
        for (n, term) in ordered.into_iter().enumerate() {
            if n > 0 {
                out.push(Tok::Word("AND".into()));
            }
            out.extend(term);
        }
        at = r.1;
    }
    out.extend_from_slice(&rails[at..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No tables: the reasons that do not read the schema.
    const S: &Schema = &Schema { tables: Vec::new() };

    /// `on-term-order` reorders `AND` terms only where the order cannot change the meaning.
    #[test]
    fn and_terms_reorder_only_when_the_order_is_free() {
        let re = |r: &str, l: &str| reorder_and_terms(&tokens(r), &tokens(l)).is_some();
        // Plain `AND` terms: any order.
        assert!(re(
            "SELECT 1 WHERE a = 1 AND b = 2",
            "SELECT 1 WHERE b = 2 AND a = 1"
        ));
        // A top-level `OR` binds looser than `AND`: `a AND b OR c` is not `b OR c AND a`.
        assert!(!re(
            "SELECT 1 WHERE a = 1 AND b = 2 OR c = 3",
            "SELECT 1 WHERE b = 2 OR c = 3 AND a = 1"
        ));
        // The `AND` of a `BETWEEN` stays in its term, and the term still moves as one.
        let toks = tokens("SELECT 1 WHERE x BETWEEN 1 AND 2 AND y = 3");
        let span = condition_spans(&toks)[0];
        assert_eq!(and_terms(&toks, span).map(|terms| terms.len()), Some(2));
        assert!(re(
            "SELECT 1 WHERE x BETWEEN 1 AND 2 AND y = 3",
            "SELECT 1 WHERE y = 3 AND x BETWEEN 1 AND 2"
        ));
        // A parenthesised `OR` is one term.
        assert!(re(
            "SELECT 1 WHERE (a = 1 OR b = 2) AND c = 3",
            "SELECT 1 WHERE c = 3 AND (a = 1 OR b = 2)"
        ));
    }

    /// `on-term-order` with `redundant-parentheses` flattens a pure-`AND` group only.
    #[test]
    fn and_groups_flatten_but_or_groups_do_not() {
        let holds = |r: &str, l: &str| {
            reason_holds(
                "redundant-parentheses+on-term-order",
                &tokens(r),
                &tokens(l),
                &[],
                false,
                S,
            )
        };
        assert_eq!(
            holds(
                "SELECT 1 WHERE y = 2 AND z = 3 AND x = 1",
                "SELECT 1 WHERE x = 1 AND (y = 2 AND z = 3)"
            ),
            Some(true)
        );
        assert_eq!(
            holds(
                "SELECT 1 WHERE (a = 1 OR b = 2) AND c = 3",
                "SELECT 1 WHERE a = 1 OR (b = 2 AND c = 3)"
            ),
            Some(false)
        );
    }

    #[test]
    fn normalises_quotes_case_and_placeholders() {
        let a = tokens("select `users`.`id` from users where id = $1");
        let b = tokens("SELECT  \"users\".\"id\"\nFROM USERS WHERE ID = ?");
        assert_eq!(a, b);
    }

    #[test]
    fn a_bare_lower_case_qualifier_is_the_quoted_one() {
        assert_eq!(
            tokens("counts.\"user_id\" = 1"),
            tokens("\"counts\".\"user_id\" = 1")
        );
        assert_eq!(
            tokens("JOIN (SELECT 1) counts ON x"),
            tokens("JOIN (SELECT 1) \"counts\" ON x")
        );
        // PostgreSQL folds `Counts` to `counts`, which is not `"Counts"`.
        assert_ne!(
            tokens("Counts.\"user_id\""),
            tokens("\"Counts\".\"user_id\"")
        );
        assert_ne!(
            tokens("COUNTS.\"user_id\""),
            tokens("\"counts\".\"user_id\"")
        );
        assert_ne!(
            tokens("JOIN (SELECT 1) Counts ON x"),
            tokens("JOIN (SELECT 1) \"Counts\" ON x")
        );
        // A reserved word is never folded, in a fold position: `AS limit` is not `AS "limit"`.
        assert_ne!(tokens("SELECT 1 AS limit"), tokens("SELECT 1 AS \"limit\""));
        assert_ne!(
            tokens("JOIN (SELECT 1) order ON x"),
            tokens("JOIN (SELECT 1) \"order\" ON x")
        );
        assert_ne!(tokens("limit.\"id\""), tokens("\"limit\".\"id\""));
    }

    #[test]
    fn unqualified_column_keeps_a_quoted_mixed_case_qualifier() {
        let s = Schema::arel();
        let holds = |r: &str, l: &str| {
            reason_holds("unqualified-column", &tokens(r), &tokens(l), &[], false, s)
        };
        let l = "SELECT \"users\".\"id\" FROM \"users\" ORDER BY \"users\".\"name\" DESC";
        assert_eq!(
            holds(&l.replace("\"users\".\"name\"", "users.name"), l),
            Some(true)
        );
        // `"Users".name` is a different table than `users`: not folded.
        assert_eq!(
            holds(&l.replace("\"users\".\"name\"", "\"Users\".name"), l),
            Some(false)
        );
    }

    #[test]
    fn empty_projection_drops_only_a_plain_list_of_the_source() {
        let s = Schema::arel();
        let holds = |r: &str, l: &str| {
            reason_holds("empty-projection", &tokens(r), &tokens(l), &[], false, s)
        };
        let r = "SELECT FROM \"users\" WHERE \"users\".\"id\" = 1";
        let l =
            "SELECT \"users\".\"id\", \"users\".\"name\" FROM \"users\" WHERE \"users\".\"id\" = 1";
        assert_eq!(holds(r, l), Some(true));
        // The rest must be identical.
        assert_eq!(holds(r, &l.replace("= 1", "= 2")), Some(false));
        // A Rails statement with a list is never rewritten by it.
        assert_eq!(
            holds(&r.replace("SELECT FROM", "SELECT \"users\".\"id\" FROM"), l),
            Some(false)
        );
        // The list names columns of the source only, and plain columns only.
        assert_eq!(
            holds(r, &l.replace("\"users\".\"name\"", "\"posts\".\"name\"")),
            Some(false)
        );
        assert_eq!(
            holds(r, &l.replace("\"users\".\"name\"", "COUNT(*)")),
            Some(false)
        );
        // An empty list on both sides rewrites nothing.
        assert_eq!(holds(r, r), Some(false));
    }

    #[test]
    fn a_bare_lower_case_alias_is_the_quoted_one() {
        assert_eq!(
            tokens("COUNT(\"u\".\"id\") AS foo"),
            tokens("COUNT(\"u\".\"id\") AS \"foo\"")
        );
        // PostgreSQL folds `Foo` to `foo`, which is not `"Foo"`.
        assert_ne!(tokens("x AS Foo"), tokens("x AS \"Foo\""));
        assert_ne!(tokens("x AS FOO"), tokens("x AS \"foo\""));
        // A cast's type is not an alias, also behind a nested call.
        assert_eq!(
            tokens("CAST(SUM(x) AS bigint) AS n"),
            vec![
                Tok::Word("CAST".into()),
                Tok::Op("(".into()),
                Tok::Word("SUM".into()),
                Tok::Op("(".into()),
                Tok::Word("X".into()),
                Tok::Op(")".into()),
                Tok::Word("AS".into()),
                Tok::Word("BIGINT".into()),
                Tok::Op(")".into()),
                Tok::Word("AS".into()),
                Tok::Ident("n".into()),
            ]
        );
    }

    #[test]
    fn bind_vs_literal() {
        let r = tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" > 10");
        let l = tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" > $1");
        let ten = [Value::I64(10)];
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &ten, false, S),
            Some(true)
        );
        assert_eq!(
            reason_holds("explicit-asc", &r, &l, &ten, false, S),
            Some(false)
        );
        assert_eq!(reason_holds("no-such-reason", &r, &l, &ten, false, S), None);
    }

    #[test]
    fn bind_vs_literal_needs_the_bound_value_to_equal_the_literal() {
        let r = tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" > 10");
        let l = tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" > ?");
        let holds = |binds: &[Value]| reason_holds("bind-vs-literal", &r, &l, binds, false, S);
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
            reason_holds("bind-vs-literal", &r, &l, &ok, false, S),
            Some(true)
        );
        // The right values in the wrong order.
        let swapped = [name(), Value::I64(2), Value::I64(1), Value::Null];
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &swapped, false, S),
            Some(false)
        );
        let other = [
            Value::Text("fake".into()),
            Value::I64(1),
            Value::I64(2),
            Value::Null,
        ];
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &other, false, S),
            Some(false)
        );
    }

    #[test]
    fn bind_vs_literal_covers_array_binds() {
        let r = tokens("SELECT 1 FROM p WHERE p.tags @> '{foo,bar}'");
        let l = tokens("SELECT 1 FROM p WHERE p.tags @> CAST($1 AS text[])");
        let holds = |r: &[Tok], l: &[Tok], bound: &str| {
            reason_holds(
                "bind-vs-literal",
                r,
                l,
                &[Value::Text(bound.into())],
                true,
                S,
            )
        };
        // The same elements, however the bound text quotes them.
        assert_eq!(holds(&r, &l, "{\"foo\",\"bar\"}"), Some(true));
        assert_eq!(holds(&r, &l, "{foo,bar}"), Some(true));
        // A different element, a different order, a missing or extra element.
        assert_eq!(holds(&r, &l, "{foo,baz}"), Some(false));
        assert_eq!(holds(&r, &l, "{bar,foo}"), Some(false));
        assert_eq!(holds(&r, &l, "{foo}"), Some(false));
        assert_eq!(holds(&r, &l, "{foo,bar,baz}"), Some(false));
        // Not an array at all.
        assert_eq!(holds(&r, &l, "foo,bar"), Some(false));
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &[Value::I64(1)], true, S),
            Some(false)
        );
        // A number literal is not an array literal.
        let n = tokens("SELECT 1 FROM p WHERE p.tags @> 5");
        assert_eq!(holds(&n, &l, "{5}"), Some(false));
        // Only an array cast gets this: a scalar cast keeps the old rule.
        let scalar = tokens("SELECT 1 FROM p WHERE p.tags @> CAST($1 AS text)");
        assert_eq!(holds(&r, &scalar, "{foo,bar}"), Some(false));
        // Two arrays: each is held to its own bind.
        let r2 = tokens("SELECT 1 FROM p WHERE a && '{1,2}' AND b && '{3}'");
        let l2 = tokens(
            "SELECT 1 FROM p WHERE a && CAST($1 AS integer[]) AND b && CAST($2 AS integer[])",
        );
        let two = |a: &str, b: &str| {
            reason_holds(
                "bind-vs-literal",
                &r2,
                &l2,
                &[Value::Text(a.into()), Value::Text(b.into())],
                true,
                S,
            )
        };
        assert_eq!(two("{1,2}", "{3}"), Some(true));
        assert_eq!(two("{3}", "{1,2}"), Some(false));
        assert_eq!(two("{1,2}", "{4}"), Some(false));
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
        assert_eq!(reason_holds(both, &r, &l, &b, true, S), Some(true));
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &b, true, S),
            Some(false)
        );
        assert_eq!(reason_holds(both, &r, &l, &b, false, S), Some(false));
        let off = [Value::I64(1), Value::I64(4)];
        assert_eq!(reason_holds(both, &r, &l, &off, true, S), Some(false));
        let other =
            tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" < ? OR \"u\".\"id\" >= ?");
        assert_eq!(reason_holds(both, &r, &other, &b, true, S), Some(false));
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
            reason_holds("bind-vs-literal", &r, &l, &b, true, S),
            Some(true)
        );
        let b = [Value::I64(3), Value::I64(4)];
        assert_eq!(
            reason_holds("bind-vs-literal", &r, &l, &b, true, S),
            Some(false)
        );
    }

    const USERS: &str = "\"users\".\"id\", \"users\".\"name\", \"users\".\"bool\", \
        \"users\".\"created_at\", \"users\".\"karma\", \"users\".\"income\", \
        \"users\".\"first_name\", \"users\".\"last_name\", \"users\".\"age\", \"users\".\"nickname\", \"users\".\"active\"";

    #[test]
    fn the_arel_schema_parses_in_order() {
        let s = Schema::arel();
        let names = |t: &str| {
            s.columns(t)
                .unwrap_or_default()
                .iter()
                .map(|(c, _)| c.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names("users"),
            [
                "id",
                "name",
                "bool",
                "created_at",
                "karma",
                "income",
                "first_name",
                "last_name",
                "age",
                "nickname",
                "active"
            ]
        );
        assert_eq!(
            names("products"),
            ["id", "price", "tags", "metadata", "bitmap"]
        );
        assert_eq!(
            names("comments"),
            ["id", "parent_id", "author_id", "user_id"]
        );
        assert_eq!(names("bar"), ["id", "score"]);
        assert_eq!(names("currency_rates"), ["id", "product_id", "rate"]);
        let class = |t: &str, c: &str| {
            s.columns(t)
                .and_then(|cs| cs.iter().find(|(n, _)| n == c))
                .map(|(_, k)| *k)
        };
        assert_eq!(class("users", "karma"), Some(TypeClass::Integer));
        assert_eq!(class("products", "price"), Some(TypeClass::Other));
        let ar = Schema::active_record();
        assert!(ar.columns("accounts").is_some_and(|c| c[0].0 == "id"));
    }

    #[test]
    fn derived_alias_names_fold_one_shape() {
        let s = Schema::arel();
        let holds = |r: &str, l: &str| {
            reason_holds(
                "derived-alias-names+star-vs-columns+explicit-as",
                &tokens(r),
                &tokens(l),
                &[],
                is_fragment(&tokens(r)),
                s,
            )
        };
        let l = r#"SELECT "foo"."name" FROM (SELECT "zomg"."name" FROM "zomg") AS "foo""#;
        assert_eq!(
            holds("SELECT name FROM (SELECT * FROM zomg) foo", l),
            Some(true)
        );
        assert_eq!(
            holds("SELECT name FROM (SELECT * FROM zomg) AS foo", l),
            Some(true)
        );
        // Another alias, another table, a column the table lacks, a join, a WHERE: no.
        let other_alias = l.replace("\"foo\"", "\"bar\"");
        assert_eq!(
            holds("SELECT name FROM (SELECT * FROM zomg) foo", &other_alias),
            Some(false)
        );
        // A name the table lacks is folded all the same; it must be the port's own name.
        assert_eq!(
            holds("SELECT nope FROM (SELECT * FROM zomg) foo", l),
            Some(false)
        );
        let nope = l.replace("\"foo\".\"name\"", "\"foo\".\"nope\"");
        assert_eq!(
            holds("SELECT nope FROM (SELECT * FROM zomg) foo", &nope),
            Some(true)
        );
        // A quoted inner table, and an inner list that is not `*`.
        assert_eq!(
            holds("SELECT name FROM (SELECT * FROM \"zomg\") foo", l),
            Some(true)
        );
        assert_eq!(
            holds("SELECT name FROM (SELECT name FROM zomg) foo", l),
            Some(false)
        );
        assert_eq!(
            holds("SELECT name FROM (SELECT * FROM missing) foo", l),
            Some(false)
        );
        assert_eq!(
            holds(
                "SELECT name FROM (SELECT * FROM zomg) foo WHERE name = 1",
                l
            ),
            Some(false)
        );
        // Nothing bare to fold: the reason does not hold.
        assert_eq!(holds(l, l), Some(false));
    }

    #[test]
    fn unqualified_column_and_exists_list() {
        let s = Schema::arel();
        let holds = |r: &str, l: &str, reason: &str| {
            reason_holds(
                reason,
                &tokens(r),
                &tokens(l),
                &[],
                is_fragment(&tokens(r)),
                s,
            )
        };
        let r = "SELECT id FROM \"users\" WHERE \"users\".\"name\" = 'a'";
        let l = "SELECT \"users\".\"id\" FROM \"users\" WHERE \"users\".\"name\" = 'a'";
        assert_eq!(holds(r, l, "unqualified-column"), Some(true));
        // Another column, a name the table lacks, or a join: not the same column.
        let other = l.replace("\"users\".\"id\"", "\"users\".\"age\"");
        assert_eq!(holds(r, &other, "unqualified-column"), Some(false));
        let missing = "SELECT nope FROM \"users\"";
        assert_eq!(
            holds(
                missing,
                "SELECT \"users\".\"nope\" FROM \"users\"",
                "unqualified-column"
            ),
            Some(false)
        );
        let joined = "SELECT id FROM \"users\" INNER JOIN \"photos\" ON 1 = 1";
        let joined_l = "SELECT \"users\".\"id\" FROM \"users\" INNER JOIN \"photos\" ON 1 = 1";
        assert_eq!(holds(joined, joined_l, "unqualified-column"), Some(false));
        // Named where nothing is bare: does not hold.
        assert_eq!(holds(l, l, "unqualified-column"), Some(false));

        let r = "SELECT EXISTS (SELECT * FROM \"users\")";
        let l = "SELECT EXISTS (SELECT 1 FROM \"users\")";
        assert_eq!(holds(r, l, "exists-select-list"), Some(true));
        // Only the list of the EXISTS subquery is dropped.
        let filtered = "SELECT EXISTS (SELECT 1 FROM \"users\" WHERE \"users\".\"id\" = 1)";
        assert_eq!(holds(r, filtered, "exists-select-list"), Some(false));
        let other = "SELECT EXISTS (SELECT 1 FROM \"photos\")";
        assert_eq!(holds(r, other, "exists-select-list"), Some(false));
        let plain = "SELECT * FROM \"users\"";
        assert_eq!(
            holds(plain, "SELECT 1 FROM \"users\"", "exists-select-list"),
            Some(false)
        );
        assert_eq!(holds(l, l, "exists-select-list"), Some(false));
    }

    #[test]
    fn star_over_an_alias_reads_the_aliased_table() {
        let s = Schema::arel();
        let cols = |t: &str| {
            s.columns(t)
                .unwrap()
                .iter()
                .map(|(c, _)| format!("\"{t}\".\"{c}\""))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let aliased = |t: &str| t.replace("\"users\".\"", "\"u\".\"");
        let r = "SELECT \"u\".* FROM \"users\" AS \"u\"";
        let ok = format!("SELECT {} FROM \"users\" AS \"u\"", aliased(&cols("users")));
        assert_eq!(expand_stars(&tokens(r), s), Some((tokens(&ok), 1)));
    }

    #[test]
    fn star_vs_columns() {
        let s = Schema::arel();
        let holds = |r: &str, l: &str, b: &[Value], reason: &str| {
            reason_holds(
                reason,
                &tokens(r),
                &tokens(l),
                b,
                is_fragment(&tokens(r)),
                s,
            )
        };
        let full = format!("SELECT {USERS} FROM \"users\" ORDER BY \"users\".\"id\"");
        let r = "SELECT * FROM \"users\" ORDER BY \"users\".\"id\"";
        assert_eq!(holds(r, &full, &[], "star-vs-columns"), Some(true));
        let qualified = "SELECT \"users\".* FROM \"users\" ORDER BY \"users\".\"id\"";
        assert_eq!(holds(qualified, &full, &[], "star-vs-columns"), Some(true));
        // A subset, a reordering, or an extra column is not the star.
        let subset = full.replace(", \"users\".\"age\"", "");
        assert_eq!(holds(r, &subset, &[], "star-vs-columns"), Some(false));
        let swapped = full.replace(
            "\"users\".\"id\", \"users\".\"name\"",
            "\"users\".\"name\", \"users\".\"id\"",
        );
        assert_eq!(holds(r, &swapped, &[], "star-vs-columns"), Some(false));
        let extra = full.replace("\"users\".\"age\"", "\"users\".\"age\", \"users\".\"age\"");
        assert_eq!(holds(r, &extra, &[], "star-vs-columns"), Some(false));
        // Not named: no folding; named where there is no star: does not hold.
        assert_eq!(holds(r, &full, &[], "bind-vs-literal"), Some(false));
        assert_eq!(holds(&full, &full, &[], "star-vs-columns"), Some(false));
        // An unknown table cannot be checked.
        let cte = "SELECT * FROM \"expr1\"";
        assert_eq!(
            holds(
                cte,
                "SELECT \"expr1\".\"id\" FROM \"expr1\"",
                &[],
                "star-vs-columns"
            ),
            Some(false)
        );
        // `COUNT(*)` and `a * 2` are not projections.
        let count = "SELECT COUNT(*) FROM \"users\"";
        assert_eq!(holds(count, count, &[], "star-vs-columns"), Some(false));
        // A common table is a table of the statement's own (D79): its columns are
        // those of its select, a star or a list of plain columns.
        let r = "WITH \"t\" AS (SELECT * FROM \"bar\") SELECT * FROM \"t\"";
        let l = "WITH \"t\" AS (SELECT \"bar\".\"id\", \"bar\".\"score\" FROM \"bar\") \
                 SELECT \"t\".\"id\", \"t\".\"score\" FROM \"t\"";
        assert_eq!(holds(r, l, &[], "star-vs-columns"), Some(true));
        let r = "WITH \"t\" AS (SELECT \"bar\".\"score\" FROM \"bar\") SELECT * FROM \"t\"";
        let l = "WITH \"t\" AS (SELECT \"bar\".\"score\" FROM \"bar\") \
                 SELECT \"t\".\"score\" FROM \"t\"";
        assert_eq!(holds(r, l, &[], "star-vs-columns"), Some(true));
        let more = "WITH \"t\" AS (SELECT \"bar\".\"score\" FROM \"bar\") \
                    SELECT \"t\".\"id\", \"t\".\"score\" FROM \"t\"";
        assert_eq!(holds(r, more, &[], "star-vs-columns"), Some(false));
        // A common table whose columns are not plain columns is not expanded.
        let r = "WITH \"t\" AS (SELECT COUNT(*) FROM \"bar\") SELECT * FROM \"t\"";
        assert_eq!(holds(r, r, &[], "star-vs-columns"), Some(false));
        // A star over a join is every column of each table, by qualifier.
        let r =
            "SELECT * FROM \"bar\" INNER JOIN \"bar\" AS \"b2\" ON \"bar\".\"id\" = \"b2\".\"id\"";
        let l = "SELECT \"bar\".\"id\", \"bar\".\"score\", \"b2\".\"id\", \"b2\".\"score\" \
                 FROM \"bar\" INNER JOIN \"bar\" AS \"b2\" ON \"bar\".\"id\" = \"b2\".\"id\"";
        assert_eq!(holds(r, l, &[], "star-vs-columns"), Some(true));
        let half = "SELECT \"bar\".\"id\", \"bar\".\"score\" \
                    FROM \"bar\" INNER JOIN \"bar\" AS \"b2\" ON \"bar\".\"id\" = \"b2\".\"id\"";
        assert_eq!(holds(r, half, &[], "star-vs-columns"), Some(false));
        // Composes: with a bound LIMIT, and inside a set operation.
        let r = "SELECT * FROM \"bar\" LIMIT 1";
        let l = "SELECT \"bar\".\"id\", \"bar\".\"score\" FROM \"bar\" LIMIT ?";
        let both = "star-vs-columns+bind-vs-literal";
        assert_eq!(holds(r, l, &[Value::I64(1)], both), Some(true));
        assert_eq!(holds(r, l, &[Value::I64(2)], both), Some(false));
        let r =
            "( SELECT * FROM \"bar\" WHERE \"bar\".\"score\" < 18 UNION SELECT * FROM \"bar\" )";
        let l =
            "( SELECT \"bar\".\"id\", \"bar\".\"score\" FROM \"bar\" WHERE \"bar\".\"score\" < 18 \
                 UNION SELECT \"bar\".\"id\", \"bar\".\"score\" FROM \"bar\" )";
        assert_eq!(holds(r, l, &[], "star-vs-columns"), Some(true));
    }

    #[test]
    fn not_equal_spelling() {
        let rails =
            tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE (\"u\".\"id\" != 1 OR \"u\".\"id\" != 2)");
        let loco =
            tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" <> ? OR \"u\".\"id\" <> ?");
        let binds = [Value::I64(1), Value::I64(2)];
        let all = "not-equal-spelling+redundant-parentheses+bind-vs-literal";
        assert_eq!(
            reason_holds(all, &rails, &loco, &binds, false, S),
            Some(true)
        );
        // Only when named.
        let unnamed = "redundant-parentheses+bind-vs-literal";
        assert_eq!(
            reason_holds(unnamed, &rails, &loco, &binds, false, S),
            Some(false)
        );
        // `<>` is not `<` or `=`.
        let lt =
            tokens("SELECT \"u\".\"id\" FROM \"u\" WHERE \"u\".\"id\" < ? OR \"u\".\"id\" <> ?");
        assert_eq!(
            reason_holds(all, &rails, &lt, &binds, false, S),
            Some(false)
        );
        // Named where both sides spell it the same: does not hold.
        let same = tokens("SELECT 1 FROM \"u\" WHERE \"u\".\"id\" <> 1");
        assert_eq!(
            reason_holds("not-equal-spelling", &same, &same, &[], false, S),
            Some(false)
        );
        let a = tokens("\"u\".\"id\" != 10");
        let s = tokens("SELECT 1 FROM \"u\" WHERE \"u\".\"id\" <> 10");
        assert_eq!(
            reason_holds("not-equal-spelling", &a, &s, &[], true, S),
            Some(true)
        );
    }

    #[test]
    fn array_cast() {
        let s = Schema::arel();
        let holds = |reason: &str, r: &str, l: &str, b: &[Value]| {
            let r = tokens(r);
            reason_holds(reason, &r, &tokens(l), b, is_fragment(&r), s)
        };
        let r = "SELECT \"products\".\"id\" FROM \"products\" WHERE \"products\".\"tags\" @> '{foo,bar}'";
        let l = "SELECT \"products\".\"id\" FROM \"products\" WHERE CAST(\"products\".\"tags\" AS TEXT[]) @> CAST(? AS TEXT[])";
        let ok = [Value::Text("{\"foo\",\"bar\"}".into())];
        assert_eq!(holds("array-cast+bind-vs-literal", r, l, &ok), Some(true));
        // `<@` and `&&` too.
        let l2 = l.replace("@>", "&&");
        let r2 = r.replace("@>", "&&");
        assert_eq!(
            holds("array-cast+bind-vs-literal", &r2, &l2, &ok),
            Some(true)
        );
        // Other elements, or other order, are another array.
        let other = [Value::Text("{\"bar\",\"foo\"}".into())];
        assert_eq!(
            holds("array-cast+bind-vs-literal", r, l, &other),
            Some(false)
        );
        // It must rewrite something: nothing is cast before the operator.
        let bare = "SELECT \"products\".\"id\" FROM \"products\" WHERE \"products\".\"tags\" @> CAST(? AS TEXT[])";
        assert_eq!(
            holds("array-cast+bind-vs-literal", r, bare, &ok),
            Some(false)
        );
        // Only before the array operators: a cast column compared with `=` is not unwrapped.
        let eq = l.replace("@>", "=");
        let req = r.replace("@>", "=");
        assert_eq!(
            holds("array-cast+bind-vs-literal", &req, &eq, &ok),
            Some(false)
        );
    }

    #[test]
    fn result_type_cast() {
        let s = Schema::arel();
        let holds = |reason: &str, r: &str, l: &str, b: &[Value]| {
            let r = tokens(r);
            reason_holds(reason, &r, &tokens(l), b, is_fragment(&r), s)
        };
        let r = "SELECT SUM(\"users\".\"karma\") FROM \"users\"";
        let ok = "SELECT CAST(SUM(\"users\".\"karma\") AS BIGINT) FROM \"users\"";
        assert_eq!(holds("result-type-cast", r, ok, &[]), Some(true));
        // The type is the declared result type's: an integer sum is not a double.
        let dbl = "SELECT CAST(SUM(\"users\".\"karma\") AS DOUBLE PRECISION) FROM \"users\"";
        assert_eq!(holds("result-type-cast", r, dbl, &[]), Some(false));
        // A decimal sum is not cast at all.
        let r = "SELECT SUM(\"users\".\"income\") FROM \"users\"";
        let dec = "SELECT CAST(SUM(\"users\".\"income\") AS BIGINT) FROM \"users\"";
        assert_eq!(holds("result-type-cast", r, dec, &[]), Some(false));
        // AVG is a double; COUNT a bigint.
        let r = "SELECT AVG(\"users\".\"id\") FROM \"users\"";
        let ok = "SELECT CAST(AVG(\"users\".\"id\") AS DOUBLE PRECISION) FROM \"users\"";
        assert_eq!(holds("result-type-cast", r, ok, &[]), Some(true));
        let big = "SELECT CAST(AVG(\"users\".\"id\") AS BIGINT) FROM \"users\"";
        assert_eq!(holds("result-type-cast", r, big, &[]), Some(false));
        // The argument must match token for token, and the function too.
        let other = "SELECT CAST(AVG(\"users\".\"karma\") AS DOUBLE PRECISION) FROM \"users\"";
        assert_eq!(holds("result-type-cast", r, other, &[]), Some(false));
        let sum = "SELECT CAST(SUM(\"users\".\"id\") AS BIGINT) FROM \"users\"";
        assert_eq!(holds("result-type-cast", r, sum, &[]), Some(false));
        // Not an aggregate.
        let r = "SELECT LOWER(\"users\".\"name\") FROM \"users\"";
        let l = "SELECT CAST(LOWER(\"users\".\"name\") AS TEXT) FROM \"users\"";
        assert_eq!(holds("result-type-cast", r, l, &[]), Some(false));
        // Only when named; composes; a fragment.
        let r = "AVG(\"users\".\"id\") * 2";
        let l = "SELECT CAST(AVG(\"users\".\"id\") AS DOUBLE PRECISION) * ? FROM \"users\"";
        let both = "result-type-cast+bind-vs-literal";
        assert_eq!(holds(both, r, l, &[Value::I64(2)]), Some(true));
        assert_eq!(holds(both, r, l, &[Value::I64(3)]), Some(false));
        assert_eq!(
            holds("bind-vs-literal", r, l, &[Value::I64(2)]),
            Some(false)
        );
        let r = "SELECT COUNT(\"users\".\"id\") FROM \"users\"";
        assert_eq!(holds("result-type-cast", r, r, &[]), Some(false));
        // Star and cast together: `SELECT * ... > (SELECT AVG(..))`.
        let r = "SELECT * FROM \"bar\" WHERE \"bar\".\"score\" > (SELECT AVG(\"bar\".\"score\") FROM \"bar\")";
        let l = "SELECT \"bar\".\"id\", \"bar\".\"score\" FROM \"bar\" WHERE \"bar\".\"score\" > \
                 (SELECT CAST(AVG(\"bar\".\"score\") AS DOUBLE PRECISION) FROM \"bar\")";
        assert_eq!(
            holds("star-vs-columns+result-type-cast", r, l, &[]),
            Some(true)
        );
        assert_eq!(holds("star-vs-columns", r, l, &[]), Some(false));
    }
    #[test]
    fn outer_join_spelling() {
        let s = Schema::active_record();
        let holds = |r: &str, l: &str| {
            let r = tokens(r);
            reason_holds("outer-join-spelling", &r, &tokens(l), &[], false, s)
        };
        let r = "SELECT 1 FROM \"a\" LEFT OUTER JOIN \"b\" ON \"b\".\"id\" = \"a\".\"b_id\"";
        let l = "SELECT 1 FROM \"a\" LEFT JOIN \"b\" ON \"b\".\"id\" = \"a\".\"b_id\"";
        assert_eq!(holds(r, l), Some(true));
        // Nothing to rewrite, and a different join, are not the same join.
        assert_eq!(holds(l, l), Some(false));
        let inner = l.replace("LEFT", "INNER");
        assert_eq!(holds(r, &inner), Some(false));
    }
    #[test]
    fn count_derived_table() {
        let s = Schema::active_record();
        let holds = |r: &str, l: &str| {
            let r = tokens(r);
            reason_holds("count-derived-table", &r, &tokens(l), &[], false, s)
        };
        let r = "SELECT COUNT(*) FROM (SELECT 1 AS one FROM \"accounts\" LIMIT ?) AS subquery_for_count";
        let l = "SELECT COUNT(*) FROM (SELECT \"accounts\".\"id\" FROM \"accounts\" LIMIT ?) AS \"__counted\"";
        assert_eq!(holds(r, l), Some(true));
        // The rest of the inner select must agree: filter, limit, offset, DISTINCT.
        let other = "SELECT COUNT(*) FROM (SELECT \"accounts\".\"id\" FROM \"accounts\" LIMIT ? OFFSET ?) AS x";
        assert_eq!(holds(r, other), Some(false));
        let distinct = "SELECT COUNT(*) FROM (SELECT DISTINCT \"accounts\".\"id\" FROM \"accounts\" LIMIT ?) AS x";
        assert_eq!(holds(r, distinct), Some(false));
        // The outer select must be the same count.
        let sum = "SELECT SUM(*) FROM (SELECT 1 FROM \"accounts\" LIMIT ?) AS x";
        assert_eq!(holds(r, sum), Some(false));
        // A count over a column: the alias of the counted column may differ, the column may not.
        let r = "SELECT COUNT(count_column) FROM (SELECT \"accounts\".\"firm_id\" AS count_column FROM \"accounts\" LIMIT ?) AS subquery_for_count";
        let l = "SELECT COUNT(\"__k0\") FROM (SELECT \"accounts\".\"firm_id\" AS \"__k0\" FROM \"accounts\" LIMIT ?) AS \"__counted\"";
        assert_eq!(holds(r, l), Some(true));
        let wrong = "SELECT COUNT(\"__k0\") FROM (SELECT \"accounts\".\"id\" AS \"__k0\" FROM \"accounts\" LIMIT ?) AS \"__counted\"";
        assert_eq!(holds(r, wrong), Some(false));
        // Nothing to rewrite: the same text is not an equivalence.
        assert_eq!(holds(r, r), Some(false));
        // Not a derived-table count.
        let plain = "SELECT COUNT(*) FROM \"accounts\"";
        assert_eq!(holds(plain, plain), Some(false));
    }
}
