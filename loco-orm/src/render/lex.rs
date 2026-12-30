//! Where the values of a finished statement stand, read as the server reads the text: a placeholder in a
//! comment, a string or a quoted name is none.

use crate::error::Dialect;

/// What a piece of SQL text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `-- ..` or `/* .. */`.
    Comment,
    /// `'..'` and PostgreSQL's `E'..'` and `$tag$..$tag$`; also one that is not closed.
    Text,
    /// `".."`, and SQLite's `` `..` `` and `[..]`.
    Name,
    /// A keyword, a name or the prefix of a string.
    Word,
    /// `$1`, `?` or `?1`: the number of the bind, from 1.
    Bind(usize),
    /// SQLite's `:name`, `@name` and `$name`, which no bind of ours is for.
    Named,
    /// One character of anything else.
    Other,
}

/// The pieces of a statement, in order and without gaps.
pub struct Lexer<'a> {
    sql: &'a str,
    at: usize,
    sqlite: bool,
    /// The highest number a bind has so far: a bare `?` takes the next one.
    binds: usize,
    /// Only `?` is a bind, on both databases: the text of a raw fragment.
    marks: bool,
}

const fn starts_word(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}

const fn in_word(b: u8) -> bool {
    starts_word(b) || b.is_ascii_digit() || b == b'$'
}

impl<'a> Lexer<'a> {
    pub const fn new(sql: &'a str, dialect: Dialect) -> Self {
        Self {
            sql,
            at: 0,
            sqlite: matches!(dialect, Dialect::Sqlite),
            binds: 0,
            marks: false,
        }
    }

    /// The pieces of a raw fragment, where each `?` is a bind and nothing else is.
    pub const fn fragment(sql: &'a str, dialect: Dialect) -> Self {
        let mut lexer = Self::new(sql, dialect);
        lexer.marks = true;
        lexer
    }

    /// The pieces of a statement whose database is not known: a `$1` is PostgreSQL's.
    pub fn of_either(sql: &'a str) -> Self {
        let numbered = sql.contains('$')
            && Self::new(sql, Dialect::Postgres).any(|(kind, _)| matches!(kind, Kind::Bind(_)));
        Self::new(
            sql,
            if numbered {
                Dialect::Postgres
            } else {
                Dialect::Sqlite
            },
        )
    }

    /// What has not been read yet.
    pub fn rest(&self) -> &'a str {
        &self.sql[self.at..]
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.sql.as_bytes().get(at).copied()
    }

    /// The end of the bytes from `at` that `keep` takes.
    fn run(&self, mut at: usize, keep: impl Fn(u8) -> bool) -> usize {
        while self.byte(at).is_some_and(&keep) {
            at += 1;
        }
        at
    }

    /// Past the next `mark` from `at`, or the end.
    fn past(&self, at: usize, mark: &str) -> usize {
        let rest = self.sql.get(at..).unwrap_or_default();
        rest.find(mark)
            .map_or(self.sql.len(), |i| at + i + mark.len())
    }

    fn line_comment(&self, at: usize) -> usize {
        // SQLite does not end it at a carriage return.
        self.run(at, |b| b != b'\n' && (self.sqlite || b != b'\r'))
    }

    /// Where the comment at `at` ends; PostgreSQL's nest.
    fn block_comment(&self, mut at: usize) -> usize {
        if self.sqlite {
            return self.past(at + 2, "*/");
        }
        let mut depth = 0_usize;
        loop {
            match (self.byte(at), self.byte(at + 1)) {
                (Some(b'/'), Some(b'*')) => {
                    depth += 1;
                    at += 2;
                }
                (Some(b'*'), Some(b'/')) => {
                    depth -= 1;
                    at += 2;
                    if depth == 0 {
                        return at;
                    }
                }
                (Some(_), _) => at += 1,
                (None, _) => return at,
            }
        }
    }

    /// Past the closing `quote`, which is doubled inside; `at` is past the opening one.
    fn quoted(&self, mut at: usize, quote: u8, escapes: bool) -> usize {
        loop {
            match self.byte(at) {
                None => return self.sql.len(),
                Some(b'\\') if escapes => at += 2,
                Some(b) if b == quote => {
                    if self.byte(at + 1) != Some(quote) {
                        return at + 1;
                    }
                    at += 2;
                }
                Some(_) => at += 1,
            }
        }
    }

    /// Past an `E'..'` whose opening quote is at `at`. One that goes on in a later line has escapes there too.
    fn escaped(&self, at: usize) -> usize {
        let mut end = self.quoted(at + 1, b'\'', true);
        loop {
            let (mut next, mut lines) = (end, false);
            loop {
                match self.byte(next) {
                    Some(b @ (b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)) => {
                        lines |= matches!(b, b'\n' | b'\r');
                        next += 1;
                    }
                    Some(b'-') if self.byte(next + 1) == Some(b'-') => {
                        next = self.line_comment(next);
                    }
                    _ => break,
                }
            }
            if !lines || self.byte(next) != Some(b'\'') {
                return end;
            }
            end = self.quoted(next + 1, b'\'', true);
        }
    }

    /// The bind at `at`, a `?` or a `$`, that has digits after it.
    fn numbered(&mut self, at: usize) -> Option<(Kind, usize)> {
        if self.marks {
            return None;
        }
        let end = self.run(at + 1, |b| b.is_ascii_digit());
        let digits = self.sql.get(at + 1..end).filter(|d| !d.is_empty())?;
        // One too large to be a number is past every bind.
        let n = digits.parse().unwrap_or(usize::MAX);
        self.binds = self.binds.max(n);
        Some((Kind::Bind(n), end))
    }

    /// PostgreSQL's `$1` or `$tag$..$tag$`.
    fn dollar(&mut self, at: usize) -> (Kind, usize) {
        if let Some(bind) = self.numbered(at) {
            return bind;
        }
        let end = self.run(at + 1, |b| b != b'$' && in_word(b));
        if self.byte(end) != Some(b'$') {
            return (Kind::Other, at + 1);
        }
        let mark = self.sql.get(at..=end).unwrap_or_default();
        (Kind::Text, self.past(end + 1, mark))
    }

    /// SQLite's `:name`, `@name`, `#name` or `$name`, with the suffixes of Tcl: `$a::b(c)`.
    fn named(&self, at: usize) -> (Kind, usize) {
        let mut end = at + 1;
        loop {
            match self.byte(end) {
                Some(b) if in_word(b) => end += 1,
                Some(b':') if self.byte(end + 1) == Some(b':') => end += 2,
                Some(b'(') if end > at + 1 => {
                    let close = self.run(end, |b| b != b')' && !b.is_ascii_whitespace());
                    let closed = usize::from(self.byte(close) == Some(b')'));
                    return (Kind::Named, close + closed);
                }
                _ if end > at + 1 => return (Kind::Named, end),
                _ => return (Kind::Other, end),
            }
        }
    }

    /// What starts at `at` with the byte `b`, and where it ends.
    fn piece(&mut self, at: usize, b: u8) -> (Kind, usize) {
        let next = self.byte(at + 1);
        match b {
            b'-' if next == Some(b'-') => (Kind::Comment, self.line_comment(at)),
            b'/' if next == Some(b'*') => (Kind::Comment, self.block_comment(at)),
            b'\'' => (Kind::Text, self.quoted(at + 1, b, false)),
            b'"' => (Kind::Name, self.quoted(at + 1, b, false)),
            b'`' if self.sqlite => (Kind::Name, self.quoted(at + 1, b, false)),
            b'[' if self.sqlite => (Kind::Name, self.past(at + 1, "]")),
            b'?' if self.sqlite || self.marks => self.numbered(at).unwrap_or_else(|| {
                self.binds = self.binds.saturating_add(1);
                (Kind::Bind(self.binds), at + 1)
            }),
            b'$' if !self.sqlite => self.dollar(at),
            b'$' | b':' | b'@' | b'#' if self.marks => (Kind::Other, at + 1),
            // The driver takes the number of a `$1` too.
            b'$' => self.numbered(at).unwrap_or_else(|| self.named(at)),
            b':' | b'@' | b'#' if self.sqlite => self.named(at),
            b if starts_word(b) => {
                let end = self.run(at, in_word);
                let escapes = !self.sqlite && end == at + 1 && matches!(b, b'e' | b'E');
                if escapes && self.byte(end) == Some(b'\'') {
                    (Kind::Text, self.escaped(end))
                } else {
                    (Kind::Word, end)
                }
            }
            _ => (Kind::Other, at + 1),
        }
    }
}

impl<'a> Iterator for Lexer<'a> {
    type Item = (Kind, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        let at = self.at;
        let b = self.byte(at)?;
        let (kind, end) = self.piece(at, b);
        self.at = end.min(self.sql.len());
        // Every end is that of an ASCII byte, or of the text; an escape may point into a character.
        while !self.sql.is_char_boundary(self.at) {
            self.at += 1;
        }
        Some((kind, &self.sql[at..self.at]))
    }
}

/// `sql` without the comments, blanks and `(` it starts with.
pub fn after_comments(sql: &str, dialect: Dialect) -> &str {
    let mut lexer = Lexer::new(sql, dialect);
    let mut rest = sql;
    while let Some((kind, piece)) = lexer.next() {
        let skipped = kind == Kind::Comment
            || piece == "("
            || piece.bytes().all(|b| b.is_ascii_whitespace() || b == 0x0b);
        if !skipped {
            break;
        }
        rest = lexer.rest();
    }
    rest
}

/// The name in a quoted `piece`: `"a""b"` is `a"b`.
pub fn unquoted(piece: &str) -> String {
    let Some(quote) = piece.chars().next() else {
        return String::new();
    };
    let close = if quote == '[' { ']' } else { quote };
    let name = &piece[1..];
    let name = name.strip_suffix(close).unwrap_or(name);
    if quote == '[' {
        return name.to_owned();
    }
    let one = quote.to_string();
    name.replace(&one.repeat(2), &one)
}

/// Add a `literal` where the text in `out` ends: `5 -?` with -2 is not `5 --2`.
pub fn push_literal(out: &mut String, literal: &str) {
    let operator = |b: u8| b"+-*/<>=~!@#%^&|`?".contains(&b);
    if literal.starts_with('-') && out.bytes().next_back().is_some_and(operator) {
        out.push(' ');
    }
    out.push_str(literal);
}

/// Add a `value` to the finished text in `out`, apart from what stands before it: `5 -$1` with -2 is not
/// `5 --2`, and `E$1` is not an `E'..'`.
pub fn push_value(out: &mut String, value: &str) {
    // `!=-` is an operator of its own on PostgreSQL.
    let equals = !value.starts_with('-');
    let apart =
        |b: u8| b.is_ascii_whitespace() || matches!(b, b'(' | b',' | b'[') || (equals && b == b'=');
    if out.bytes().next_back().is_some_and(|b| !apart(b)) {
        out.push(' ');
    }
    out.push_str(value);
}

/// Add the `piece` that follows a value: a word, a number or a quote would become a part of it.
pub fn push_after_value(out: &mut String, piece: &str) {
    if piece
        .bytes()
        .next()
        .is_some_and(|b| in_word(b) || matches!(b, b'\'' | b'"' | b'.' | b'&'))
    {
        out.push(' ');
    }
    out.push_str(piece);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::inline_binds;
    use crate::types::Bind;

    fn binds(sql: &str, dialect: Dialect) -> Vec<usize> {
        let whole: String = Lexer::new(sql, dialect).map(|(_, piece)| piece).collect();
        assert_eq!(whole, sql);
        Lexer::new(sql, dialect)
            .filter_map(|(kind, _)| match kind {
                Kind::Bind(n) => Some(n),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn postgres_has_binds_only_outside_text_comments_and_names() {
        for (sql, want) in [
            ("$1 $12 $07", &[1, 12, 7][..]),
            ("-- $9\n$1 -- $9\r$2", &[1, 2]),
            ("/* $9 /* $9 */ $9 */ $1", &[1]),
            ("/*/ $9 */ $1", &[1]),
            ("/* $9", &[]),
            ("'$9' $1 '$9''$9' $2", &[1, 2]),
            (r"'\' $1 '", &[1]),
            (r"E'\' $9' $1 e'\\' $2", &[1, 2]),
            (r"some' \' $1", &[1]),
            ("E'a'\n '\\' $9' $1", &[1]),
            ("E'a' -- b\n '\\' $9' $1", &[1]),
            ("E'a' '\\' $1", &[1]),
            ("E'a'\n'b' $1", &[1]),
            ("E'a'\n -'\\'$1'", &[1]),
            ("E'a'\n -\n'\\' $1", &[1]),
            ("1 / $1", &[1]),
            ("U&'\\' $1", &[1]),
            ("\"$9\"\"$9\" $1", &[1]),
            ("$$ $9 $$ $1 $a$ $9 $$ $9 $b$ $a$ $2", &[1, 2]),
            ("$é$ $9 $é$ $1", &[1]),
            ("$a$ $9", &[]),
            ("$a$a$ $9", &[]),
            ("a$9 a$$9 é$9 _$9 $1", &[1]),
            ("a ? ?1 ?| $1", &[1]),
            ("[$1:$2] `$3", &[1, 2, 3]),
            ("$ $x $99999999999999999999", &[usize::MAX]),
        ] {
            assert_eq!(binds(sql, Dialect::Postgres), want, "{sql}");
        }
    }

    /// The pieces between the blanks, each with its kind.
    fn pieces<'a>(lexer: Lexer<'a>) -> Vec<(Kind, &'a str)> {
        lexer.filter(|(_, piece)| *piece != " ").collect()
    }

    #[test]
    fn a_name_of_sqlite_may_have_the_suffixes_of_tcl() {
        use Kind::{Name, Named, Other, Word};
        for (sql, want) in [
            (":a::b x", &[(Named, ":a::b"), (Word, "x")][..]),
            (":abc::d x", &[(Named, ":abc::d"), (Word, "x")]),
            (":a:b", &[(Named, ":a"), (Named, ":b")]),
            (":a::b(c) x", &[(Named, ":a::b(c)"), (Word, "x")]),
            (":a(b c", &[(Named, ":a(b"), (Word, "c")]),
            (":(x", &[(Other, ":"), (Other, "("), (Word, "x")]),
            ("@ x", &[(Other, "@"), (Word, "x")]),
            ("[a?][b]", &[(Name, "[a?]"), (Name, "[b]")]),
        ] {
            assert_eq!(pieces(Lexer::new(sql, Dialect::Sqlite)), want, "{sql}");
        }
    }

    #[test]
    fn a_fragment_has_no_names_of_sqlite() {
        use Kind::{Bind, Other, Word};
        assert_eq!(
            pieces(Lexer::fragment(":a(?)", Dialect::Sqlite)),
            [
                (Other, ":"),
                (Word, "a"),
                (Other, "("),
                (Bind(1), "?"),
                (Other, ")")
            ]
        );
    }

    #[test]
    fn sqlite_has_binds_only_outside_text_comments_and_names() {
        for (sql, want) in [
            ("? ? ?5 ? ?2 ?", &[1, 2, 5, 6, 2, 7][..]),
            ("-- ?\r?\n?", &[1]),
            ("/* ? /* ? */ ?", &[1]),
            ("/*/ ? */ ?", &[1]),
            (r"'?\' ? E'\' ?", &[1, 2]),
            ("`?``?` [?'] \"?\" ?", &[1]),
            ("$1 ?", &[1, 2]),
            ("$a$ ? $a$ ?", &[1, 2]),
            (":a @b #c $d::e(?) $f(?\n?", &[1]),
            ("x$1 é? ?", &[1, 2]),
        ] {
            assert_eq!(binds(sql, Dialect::Sqlite), want, "{sql}");
        }
        assert!(Lexer::new("a = :b", Dialect::Sqlite).any(|(kind, _)| kind == Kind::Named));
    }

    #[test]
    fn a_value_stays_apart_from_its_neighbours() {
        let binds = [Bind::I64(-2), Bind::Text("x".to_owned()), Bind::I64(5)];
        for (sql, want) in [
            ("5 -$1", "5 - -2"),
            ("a!=$1", "a!= -2"),
            ("a=$3", "a=5"),
            ("($1,$3)", "(-2,5)"),
            ("$1::smallint", "(-2)::smallint"),
            ("$3::smallint", "5::smallint"),
            ("$1$3", "-2 5"),
            ("$2'a'", "'x' 'a'"),
            ("'a'$2", "'a' 'x'"),
            ("U&$2", "U& 'x'"),
            ("$3AND", "5 AND"),
            ("LIMIT $3", "LIMIT 5"),
        ] {
            assert_eq!(inline_binds(sql, &binds, Dialect::Postgres).unwrap(), want);
        }
    }

    #[test]
    fn a_value_that_text_cannot_hold_stays_a_bind() {
        let nul = [Bind::Text("a\0b".to_owned())];
        assert!(inline_binds("$1", &nul, Dialect::Postgres).is_err());
        assert!(inline_binds("?", &nul, Dialect::Sqlite).is_err());
        assert!(inline_binds(":a", &[Bind::I64(1)], Dialect::Sqlite).is_err());
    }
}
