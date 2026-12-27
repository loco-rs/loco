//! The values a statement's own text holds, taken out of it for a log or an error: raw SQL can
//! carry a secret as a literal, where no bind says which column it belongs to.

use crate::error::fx::FxHashSet;
use crate::error::{hiding_is_on, without_secrets, Dialect, MASK};
use std::borrow::Cow;
use std::sync::{LazyLock, PoisonError, RwLock};

use super::bind_names::{KEPT, KEPT_LENGTH};

/// Types written with a size, whose number is no value: `varchar(255)`, `numeric(10, 2)`.
const SIZED: [&str; 16] = [
    "varchar",
    "char",
    "character",
    "varying",
    "bpchar",
    "nvarchar",
    "text",
    "numeric",
    "decimal",
    "float",
    "bit",
    "varbit",
    "time",
    "timestamp",
    "timestamptz",
    "vector",
];

/// Words a row count follows.
const COUNTED: [&str; 4] = ["limit", "offset", "first", "next"];

/// `sql` for a log or an error: without its literals while the values of any column are hidden
/// (`set_bind_mask`), as it is otherwise.
pub fn loggable(sql: &str, dialect: Option<Dialect>) -> Cow<'_, str> {
    if !hiding_is_on() {
        return Cow::Borrowed(sql);
    }
    match without_secrets(sql) {
        Some(clean) => Cow::Owned(without_literals(&clean, dialect).into_owned()),
        None => PLAIN.shown(sql, dialect),
    }
}

/// Whether what a message says of `sql` can be a piece of a value: one with a quote in it was
/// written into the statement, which the database then read as something else.
pub fn is_torn(sql: &str, dialect: Option<Dialect>) -> bool {
    without_secrets(sql).is_some() || Scan::of(sql, dialect).torn_at.is_some()
}

/// The statements logged lately that hold no literal, so that a statement sent again is not
/// scanned again. A dialect reads some texts its own way (`"x"`), so each has its own.
#[derive(Default)]
struct Plain([RwLock<FxHashSet<Box<str>>>; 2]);

static PLAIN: LazyLock<Plain> = LazyLock::new(Plain::default);

impl Plain {
    /// [`without_literals`], worked out once for a statement without any.
    fn shown<'a>(&self, sql: &'a str, dialect: Option<Dialect>) -> Cow<'a, str> {
        if self.holds(sql, dialect) {
            return Cow::Borrowed(sql);
        }
        let shown = without_literals(sql, dialect);
        if matches!(shown, Cow::Borrowed(_)) {
            self.keep(sql, dialect);
        }
        shown
    }

    fn of(&self, sql: &str, dialect: Option<Dialect>) -> Option<&RwLock<FxHashSet<Box<str>>>> {
        let at = match dialect? {
            Dialect::Postgres => 0,
            Dialect::Sqlite => 1,
            #[allow(unreachable_patterns, reason = "`Dialect` is non-exhaustive")]
            _ => return None,
        };
        (sql.len() <= KEPT_LENGTH).then(|| &self.0[at])
    }

    fn holds(&self, sql: &str, dialect: Option<Dialect>) -> bool {
        self.of(sql, dialect).is_some_and(|kept| {
            kept.read()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(sql)
        })
    }

    fn keep(&self, sql: &str, dialect: Option<Dialect>) {
        if let Some(kept) = self.of(sql, dialect) {
            let mut kept = kept.write().unwrap_or_else(PoisonError::into_inner);
            if kept.len() >= KEPT {
                kept.clear();
            }
            kept.insert(sql.into());
        }
    }
}

/// `sql` with every string and number written in it as `[FILTERED]`. What says how the statement
/// is made stays: names, binds, comments, a row limit, the size of a type, a bare `0` or `1`. `None`
/// is a dialect nobody knows.
///
/// A quote that is not closed, or a string that runs into a word, says that a value with a quote in it
/// was written into the statement. Nobody can tell then where a literal ends, so the text stops at the
/// first one.
pub fn without_literals(sql: &str, dialect: Option<Dialect>) -> Cow<'_, str> {
    let mut scan = Scan::of(sql, dialect);
    if let Some(at) = scan.torn_at {
        let mut shown = without_literals(&sql[..at], dialect).into_owned();
        shown.extend(["'", MASK, "'"]);
        return Cow::Owned(shown);
    }
    if scan.copied == 0 {
        return Cow::Borrowed(sql);
    }
    scan.out.push_str(&sql[scan.copied..]);
    Cow::Owned(scan.out)
}

/// The literals [`without_literals`] hides, as a message of the database quotes them.
pub fn values(sql: &str, dialect: Option<Dialect>) -> Vec<String> {
    let mut found = Vec::new();
    for raw in Scan::of(sql, dialect).hidden {
        let Some(open) = raw.find(['\'', '"', '$']) else {
            found.push(raw.to_owned());
            continue;
        };
        let quote = if raw[open..].starts_with('$') {
            raw[open + 1..]
                .find('$')
                .map_or("$", |end| &raw[open..=open + 1 + end])
        } else {
            &raw[open..=open]
        };
        let inner = &raw[open + quote.len()..];
        let inner = inner.strip_suffix(quote).unwrap_or(inner);
        found.push(inner.replace(&quote.repeat(2), quote));
    }
    found
}

/// What an open parenthesis holds.
#[derive(Clone, Copy, PartialEq)]
enum List {
    /// `IN (`, `VALUES (`.
    Values,
    /// `varchar(`.
    Size,
    Other,
}

struct Scan<'a> {
    sql: &'a str,
    sqlite: bool,
    at: usize,
    copied: usize,
    out: String,
    /// What was hidden, as the text writes it.
    hidden: Vec<&'a str>,
    /// The word just before `at`; empty after anything else.
    word: &'a str,
    /// What comes next is compared or stored, so SQLite reads `"x"` as a string when no column
    /// has that name.
    value_next: bool,
    lists: Vec<List>,
    /// SQLite: the quoted names seen where only a name can stand.
    names: Vec<&'a str>,
    /// Where the first text that can be a value starts.
    first_text: Option<usize>,
    /// Where the statement can no longer be trusted, once one of its texts does not end as one.
    torn_at: Option<usize>,
}

const fn in_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

/// Whether `word` is one of `words`, in any case.
fn one_of(word: &str, words: &[&str]) -> bool {
    words.iter().any(|one| one.eq_ignore_ascii_case(word))
}

impl<'a> Scan<'a> {
    fn of(sql: &'a str, dialect: Option<Dialect>) -> Self {
        let mut scan = Self {
            sql,
            sqlite: dialect == Some(Dialect::Sqlite),
            at: 0,
            copied: 0,
            out: String::new(),
            hidden: Vec::new(),
            word: "",
            value_next: false,
            lists: Vec::new(),
            names: Vec::new(),
            first_text: None,
            torn_at: None,
        };
        scan.run();
        scan
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.sql.as_bytes().get(at).copied()
    }

    /// Where `needle` ends, looking from `from`.
    fn after(&self, from: usize, needle: &str) -> Option<usize> {
        let found = self.sql.get(from..)?.find(needle)?;
        Some(from + found + needle.len())
    }

    /// [`after`](Self::after); the end of the text when `needle` is not there.
    fn past(&self, from: usize, needle: &str) -> usize {
        self.after(from, needle).unwrap_or(self.sql.len())
    }

    /// The end of the text quoted by `quote`, opened before `from`; `None` when nothing closes it. A
    /// doubled quote does not.
    fn quoted(&self, mut from: usize, quote: u8, escapes: bool) -> Option<usize> {
        while let Some(byte) = self.byte(from) {
            if escapes && byte == b'\\' {
                from += 2;
            } else if byte != quote {
                from += 1;
            } else if self.byte(from + 1) == Some(quote) {
                from += 2;
            } else {
                return Some(from + 1);
            }
        }
        None
    }

    fn hide(&mut self, from: usize, to: usize, shown: &str) {
        self.out.push_str(&self.sql[self.copied..from]);
        self.out.push_str(shown);
        self.hidden.push(&self.sql[from..to]);
        self.copied = to;
        self.at = to;
    }

    /// A quoted text that starts at `from` and ends at `end` has been read; `value` when it stands
    /// where a value does. Returns where to go on.
    fn text_read(&mut self, from: usize, end: Option<usize>, value: bool) -> usize {
        if value && self.first_text.is_none() {
            self.first_text = Some(from);
        }
        let torn = end.is_none_or(|end| {
            self.byte(end)
                .is_some_and(|byte| in_word(byte) || byte == b'\\')
        });
        if torn && self.torn_at.is_none() {
            self.torn_at = Some(self.first_text.unwrap_or(from));
        }
        end.unwrap_or(self.sql.len())
    }

    fn hide_text(&mut self, from: usize, end: Option<usize>) {
        let to = self.text_read(from, end, true);
        self.hide(from, to, &format!("'{MASK}'"));
    }

    fn run(&mut self) {
        while let Some(byte) = self.byte(self.at) {
            let next = self.byte(self.at + 1);
            match byte {
                b' ' | b'\t' | b'\r' | b'\n' => {
                    self.at += 1;
                    continue;
                }
                b'-' if next == Some(b'-') => {
                    self.at = self.past(self.at, "\n");
                    continue;
                }
                b'/' if next == Some(b'*') => {
                    self.at = self.comment();
                    continue;
                }
                byte if byte.is_ascii_digit() => {
                    self.number();
                    self.word = "";
                    continue;
                }
                byte if in_word(byte) => {
                    self.name_or_prefixed();
                    continue;
                }
                b'\'' => {
                    let end = self.quoted(self.at + 1, b'\'', false);
                    self.hide_text(self.at, end);
                }
                b'"' => self.double_quoted(),
                b'`' if self.sqlite => {
                    let end = self.quoted(self.at + 1, b'`', false);
                    self.at = self.text_read(self.at, end, false);
                }
                b'[' if self.sqlite => self.at = self.past(self.at, "]"),
                b'$' | b'?' => self.bind_or_dollar_quoted(),
                b':' | b'@' if self.sqlite => self.bind_or_dollar_quoted(),
                b'(' => {
                    self.lists.push(if one_of(self.word, &["in", "values"]) {
                        List::Values
                    } else if one_of(self.word, &SIZED) {
                        List::Size
                    } else {
                        List::Other
                    });
                    self.at += 1;
                }
                b')' => {
                    self.at += 1;
                    if self.lists.pop() == Some(List::Values) {
                        self.word = ")";
                        self.value_next = false;
                        continue;
                    }
                }
                // `VALUES (..), (..)`
                b',' if self.word == ")" => {
                    self.at += 1;
                    self.word = "values";
                    continue;
                }
                b'=' | b'<' | b'>' | b'|' | b'~' => {
                    self.at += 1;
                    self.word = "";
                    self.value_next = true;
                    continue;
                }
                _ => self.at += 1,
            }
            self.word = "";
            self.value_next = false;
        }
    }

    /// Where the comment at `at` ends; PostgreSQL's nest.
    fn comment(&self) -> usize {
        let mut depth = 0_usize;
        let mut at = self.at;
        while let Some(byte) = self.byte(at) {
            match (byte, self.byte(at + 1)) {
                (b'/', Some(b'*')) if depth == 0 || !self.sqlite => {
                    depth += 1;
                    at += 2;
                }
                (b'*', Some(b'/')) => {
                    depth -= 1;
                    at += 2;
                    if depth == 0 {
                        return at;
                    }
                }
                _ => at += 1,
            }
        }
        self.sql.len()
    }

    fn number(&mut self) {
        let start = self.at;
        let mut end = start;
        while let Some(byte) = self.byte(end) {
            let exponent = matches!(byte, b'+' | b'-')
                && matches!(self.byte(end - 1), Some(b'e' | b'E'))
                && !self.sql[start..end].starts_with("0x")
                && self.byte(end + 1).is_some_and(|b| b.is_ascii_digit());
            if !(in_word(byte) || byte == b'.' || exponent) {
                break;
            }
            end += 1;
        }
        let shown = matches!(&self.sql[start..end], "0" | "1")
            || one_of(self.word, &COUNTED)
            || self.lists.last() == Some(&List::Size);
        if shown {
            self.at = end;
        } else {
            self.hide(start, end, MASK);
        }
        self.value_next = false;
    }

    /// A word, or a string with a prefix: `E'..'`, `X'..'`, `N'..'`, `U&'..'`.
    fn name_or_prefixed(&mut self) {
        let start = self.at;
        let mut end = start;
        while self.byte(end).is_some_and(|b| in_word(b) || b == b'$') {
            end += 1;
        }
        let word = &self.sql[start..end];
        let quote = if one_of(word, &["u"]) && self.byte(end) == Some(b'&') {
            end + 1
        } else {
            end
        };
        if self.byte(quote) == Some(b'\'') && one_of(word, &["e", "x", "b", "n", "u"]) {
            let to = self.quoted(quote + 1, b'\'', one_of(word, &["e"]) && !self.sqlite);
            self.hide_text(start, to);
            self.word = "";
            self.value_next = false;
            return;
        }
        self.at = end;
        self.value_next = one_of(word, &["like", "ilike", "glob", "between"]);
        self.word = word;
    }

    /// `"x"`: a name, except where SQLite would take it for a string.
    fn double_quoted(&mut self) {
        let start = self.at;
        let closed = self.quoted(start + 1, b'"', false);
        let end = closed.unwrap_or(self.sql.len());
        let name = &self.sql[start..end];
        let value = self.sqlite
            && (self.value_next || self.lists.last() == Some(&List::Values))
            && self.byte(end) != Some(b'.')
            && !self.sql[..start].ends_with('.')
            && !self.names.contains(&name);
        if value {
            self.hide_text(start, closed);
        } else {
            let compared = self.value_next && self.byte(end) != Some(b'.');
            self.text_read(start, closed, compared);
            if self.sqlite {
                self.names.push(name);
            }
            self.at = end;
        }
    }

    /// `$1`, `?2`, `:name`, or PostgreSQL's `$tag$ .. $tag$`.
    fn bind_or_dollar_quoted(&mut self) {
        let start = self.at;
        let mut end = start + 1;
        while self.byte(end).is_some_and(in_word) {
            end += 1;
        }
        let digits = self.byte(start + 1).is_some_and(|b| b.is_ascii_digit());
        if !self.sqlite && self.byte(start) == Some(b'$') && self.byte(end) == Some(b'$') && !digits
        {
            let to = self.after(end + 1, &self.sql[start..=end]);
            self.hide_text(start, to);
        } else {
            self.at = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pg(sql: &str) -> String {
        without_literals(sql, Some(Dialect::Postgres)).into_owned()
    }

    fn sqlite(sql: &str) -> String {
        without_literals(sql, Some(Dialect::Sqlite)).into_owned()
    }

    #[test]
    fn a_statement_whose_quotes_do_not_match_ends_at_its_first_literal() {
        let shown = "SELECT nope FROM patients WHERE id = [FILTERED] AND password = '[FILTERED]'";
        for value in [
            "HEAD\"\\'\u{e9}+ ..TAIL",
            "HEAD'TAIL",
            "HEAD'\u{e9}TAIL",
            "HEAD'\nTAIL",
            "HEAD'",
            "'TAIL",
            "'''",
            "HEAD''' TAIL",
            "HEAD'9TAIL'HEAD",
            "HEAD' TAIL' HEAD' TAIL",
        ] {
            for rest in ["", " AND name = 'x' LIMIT 5"] {
                let sql = format!(
                    "SELECT nope FROM patients WHERE id = 42 AND password = '{value}'{rest}"
                );
                assert_eq!(pg(&sql), shown, "{sql}");
                assert_eq!(sqlite(&sql), shown, "{sql}");
            }
        }
        // `{:?}` writes a value with a double quote around it.
        let sql = "SELECT \"id\" FROM t WHERE a = \"HEAD\\\"' TAIL\"";
        for shown in [pg(sql), sqlite(sql)] {
            assert_eq!(shown, "SELECT \"id\" FROM t WHERE a = '[FILTERED]'");
        }
        // Quotes that do match, though written closely.
        for sql in ["SELECT ''", "SELECT 'it''s', E'a\\'b', 'x'::text||'y'"] {
            assert!(!is_torn(sql, Some(Dialect::Postgres)), "{sql}");
        }
    }

    #[test]
    fn a_statement_known_as_plain_on_one_database_is_scanned_on_the_other() {
        let plain = Plain::default();
        let sql = r#"SELECT 1 FROM t WHERE a = "x""#;
        for _ in 0..2 {
            assert_eq!(plain.shown(sql, Some(Dialect::Postgres)), sql);
            assert_eq!(
                plain.shown(sql, Some(Dialect::Sqlite)),
                without_literals(sql, Some(Dialect::Sqlite))
            );
        }
        assert!(plain.holds(sql, Some(Dialect::Postgres)));
        assert!(!plain.holds(sql, Some(Dialect::Sqlite)));
        for n in 0..=KEPT {
            plain.shown(&format!("SELECT a{n}"), Some(Dialect::Sqlite));
        }
        assert_eq!(plain.0[1].read().unwrap().len(), 1);
    }

    #[test]
    fn literals_are_hidden_on_both_databases() {
        for (sql, want) in [
            (
                "SELECT * FROM users WHERE password_digest = 'it''s' AND nope = 'x'",
                "SELECT * FROM users WHERE password_digest = '[FILTERED]' AND nope = '[FILTERED]'",
            ),
            (
                "UPDATE t SET pin=4321, rate = -1.5e-3 WHERE a IN (12, 'b', ?)",
                "UPDATE t SET pin=[FILTERED], rate = -[FILTERED] WHERE a IN ([FILTERED], '[FILTERED]', ?)",
            ),
            (
                "SELECT X'616263', 0x1F, 'closed'",
                "SELECT '[FILTERED]', [FILTERED], '[FILTERED]'",
            ),
            // `'616263', 0x1F, ` may be one value with a quote in it.
            ("SELECT X'616263', 0x1F, 'open", "SELECT '[FILTERED]'"),
            (
                "SELECT 1 /* it's 'fine' */, 'a' -- don't\n, 'b'",
                "SELECT 1 /* it's 'fine' */, '[FILTERED]' -- don't\n, '[FILTERED]'",
            ),
            (
                "SELECT 'é✓' AS \"it's\", 'z'",
                "SELECT '[FILTERED]' AS \"it's\", '[FILTERED]'",
            ),
        ] {
            assert_eq!(pg(sql), want);
            assert_eq!(sqlite(sql), want);
        }
    }

    #[test]
    fn what_holds_no_value_stays() {
        for sql in [
            r#"SELECT "books".* FROM "books" WHERE "books"."id" = $1 LIMIT 11 OFFSET 20"#,
            r#"SELECT 1 AS one FROM "t2" WHERE "a_9" = ?1 LIMIT 1"#,
            r#"UPDATE "p" SET "n" = COALESCE("n", 0) + 1 WHERE "p"."id" = ?"#,
            "CREATE TABLE t (a varchar(255), b numeric(10, 2), c character varying(40))",
            "SELECT CAST(a AS varchar(20)) FROM t FETCH FIRST 5 ROWS ONLY",
            "SAVEPOINT active_record_12",
            "",
        ] {
            assert!(
                matches!(
                    without_literals(sql, Some(Dialect::Postgres)),
                    Cow::Borrowed(same) if same == sql
                ),
                "{sql}"
            );
            assert_eq!(sqlite(sql), sql);
        }
    }

    /// Every statement logged is scanned, so one without a literal copies nothing.
    #[test]
    fn a_statement_without_literals_copies_nothing() {
        let sql = r#"SELECT "p"."id", "p"."title" FROM "p" WHERE "p"."id" = $1 AND "p"."n" > 0"#;
        let scan = Scan::of(sql, Some(Dialect::Postgres));
        assert_eq!(scan.out.capacity(), 0);
        assert_eq!(scan.hidden.capacity(), 0);
        assert_eq!(scan.lists.capacity(), 0);
        assert_eq!(scan.names.capacity(), 0);
    }

    #[test]
    fn words_count_in_any_case() {
        assert_eq!(
            sqlite(r#"SELECT Cast(a AS VarChar(20)) FROM t WHERE b Like "x" AND c In (7) Limit 5"#),
            "SELECT Cast(a AS VarChar(20)) FROM t WHERE b Like '[FILTERED]' AND c In ([FILTERED]) Limit 5"
        );
    }

    #[test]
    fn postgres_writes_strings_in_more_ways() {
        assert_eq!(
            pg(r"SELECT E'a\'b', 'c\', U&'\0061', $$it's$$, $t$ $$x$$ $t$, $1, tags ? 'k'"),
            "SELECT '[FILTERED]', '[FILTERED]', '[FILTERED]', '[FILTERED]', '[FILTERED]', $1, \
             tags ? '[FILTERED]'"
        );
        assert_eq!(
            pg("SELECT /* a /* b */ it's */ 'x'"),
            "SELECT /* a /* b */ it's */ '[FILTERED]'"
        );
        assert_eq!(
            pg("SELECT a::varchar(20), b[1]"),
            "SELECT a::varchar(20), b[1]"
        );
        assert_eq!(pg("SELECT $a$ open"), "SELECT '[FILTERED]'");
        assert_eq!(pg("SELECT a$b, 'x'"), "SELECT a$b, '[FILTERED]'");
    }

    #[test]
    fn a_hidden_literal_is_known_by_its_value() {
        assert_eq!(
            values("SELECT 'it''s', 42, $a$x$y$a$, E'b', 'open", None),
            ["it's", "42", "x$y", "b", "open"]
        );
    }

    #[test]
    fn sqlite_reads_a_double_quoted_value_as_a_string() {
        assert_eq!(
            sqlite(r#"SELECT * FROM users WHERE pass = "hunter2" AND n IN ("a", "b")"#),
            "SELECT * FROM users WHERE pass = '[FILTERED]' AND n IN ('[FILTERED]', '[FILTERED]')"
        );
        assert_eq!(
            sqlite(r#"INSERT INTO "t" ("a", "b") VALUES ("x", 2), ("y", ?)"#),
            r#"INSERT INTO "t" ("a", "b") VALUES ('[FILTERED]', [FILTERED]), ('[FILTERED]', ?)"#
        );
        let names = r#"SELECT 1 FROM "a" JOIN "b" ON "b"."a_id" = "a"."id" WHERE [it's] = $x"#;
        assert_eq!(sqlite(names), names);
        let column = r#"UPDATE "p" SET "n" = "n" + 1"#;
        assert_eq!(sqlite(column), column);
        assert_eq!(pg(r#"SELECT 1 WHERE a = "b""#), r#"SELECT 1 WHERE a = "b""#);
    }

    #[test]
    fn a_log_shows_the_literals_until_something_is_hidden() {
        let sql = "SELECT 'x', 25";
        assert_eq!(loggable(sql, Some(Dialect::Sqlite)), sql);
        crate::error::TEST_MASK.set(Some(std::sync::Arc::new(|name| name == "token")));
        for dialect in [Some(Dialect::Sqlite), Some(Dialect::Postgres), None] {
            assert_eq!(loggable(sql, dialect), "SELECT '[FILTERED]', [FILTERED]");
            assert_eq!(loggable("SELECT 1", dialect), "SELECT 1");
        }
    }

    #[test]
    fn several_plain_statements_are_known_at_once() {
        let plain = Plain::default();
        for sql in ["SELECT a", "SELECT b"] {
            plain.shown(sql, Some(Dialect::Sqlite));
        }
        assert!(plain.holds("SELECT a", Some(Dialect::Sqlite)));
        assert!(plain.holds("SELECT b", Some(Dialect::Sqlite)));
    }

    #[test]
    fn a_number_ends_where_the_database_ends_it() {
        for (sql, want) in [
            (
                "SELECT 12+34, 12-a",
                "SELECT [FILTERED]+[FILTERED], [FILTERED]-a",
            ),
            ("SELECT 12e+34, 12E-34", "SELECT [FILTERED], [FILTERED]"),
            ("SELECT 0x1e+56", "SELECT [FILTERED]+[FILTERED]"),
            ("SELECT 12e+a", "SELECT [FILTERED]+a"),
            (
                "SELECT 80 / 25, 'x'",
                "SELECT [FILTERED] / [FILTERED], '[FILTERED]'",
            ),
        ] {
            assert_eq!(pg(sql), want);
            assert_eq!(sqlite(sql), want);
        }
    }

    #[test]
    fn each_database_has_quotes_and_comments_of_its_own() {
        assert_eq!(sqlite("SELECT `it's`, 'x'"), "SELECT `it's`, '[FILTERED]'");
        assert_eq!(sqlite("SELECT `a``'`, 'x'"), "SELECT `a``'`, '[FILTERED]'");
        assert_eq!(pg("SELECT a ` 'x', b"), "SELECT a ` '[FILTERED]', b");
        assert_eq!(
            sqlite("SELECT [25], [it's], 'x'"),
            "SELECT [25], [it's], '[FILTERED]'"
        );
        assert_eq!(
            pg("SELECT a[25], 'x'"),
            "SELECT a[[FILTERED]], '[FILTERED]'"
        );
        assert_eq!(
            sqlite("SELECT :12, @34, $56, ?78"),
            "SELECT :12, @34, $56, ?78"
        );
        assert_eq!(
            sqlite("SELECT /* a /* b */ 'x'"),
            "SELECT /* a /* b */ '[FILTERED]'"
        );
        assert_eq!(pg("SELECT /* 'a"), "SELECT /* 'a");
        assert_eq!(
            pg(r"SELECT X'a\', 'b'"),
            "SELECT '[FILTERED]', '[FILTERED]'"
        );
        assert_eq!(
            sqlite(r"SELECT E'a\', 'b'"),
            "SELECT '[FILTERED]', '[FILTERED]'"
        );
        assert_eq!(pg("SELECT b&'x'"), "SELECT b&'[FILTERED]'");
        assert_eq!(
            sqlite(r#"SELECT 1, ("b") FROM t"#),
            r#"SELECT 1, ("b") FROM t"#
        );
    }

    #[test]
    fn a_dollar_quote_ends_at_its_own_mark() {
        assert_eq!(pg("SELECT $$x$$, b"), "SELECT '[FILTERED]', b");
        assert_eq!(pg("SELECT $$$$, b"), "SELECT '[FILTERED]', b");
        assert_eq!(pg("SELECT $ab$ $a$ $$ $ab$, b"), "SELECT '[FILTERED]', b");
        // A bind, and a quote that is not closed.
        assert_eq!(pg("SELECT $1$ab$, b"), "SELECT $1'[FILTERED]'");
        assert_eq!(sqlite("SELECT $a$, b, $a$"), "SELECT $a$, b, $a$");
    }
}
