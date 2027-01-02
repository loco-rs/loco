//! The one place that turns a name or a value into SQL text.
//!
//! Everything that writes a caller's string into a statement goes through one of these. A test
//! (`tests/suite_c`, `sql_text_is_quoted_in_one_place`) reads the source and fails on quotes,
//! comments and dollar quotes written by hand elsewhere.
//!
//! | the string is | use |
//! |---|---|
//! | one name (column, index, constraint) | [`ident`] (`SinkExt::ident` in a renderer) |
//! | a table name, maybe with its schema | [`table`] |
//! | several names | [`ident_list`] |
//! | a text value | [`text`] |
//! | a comment | [`block_comment`] |
//! | the body of a `DO` block | [`dollar_block`] |
//! | a word the grammar takes unquoted | [`method`], [`check_name_path`], [`keywords_quoted`] |

use super::dialect::Sqlite;
use super::sql::{Sink as _, SinkExt as _, SqlBuf};
use crate::error::{Error, Result};

/// A quoted identifier: `"na""me"`.
#[must_use]
pub fn ident(name: &str) -> String {
    let mut out = SqlBuf::<Sqlite>::default();
    out.ident(name);
    out.as_sql().to_owned()
}

/// A table name, quoted per part: `schema.t` is `"schema"."t"`; parts already quoted are kept
/// as one part (`schema."t.u"` is `"schema"."t.u"`, `"a.b"` is `"a.b"`); see
/// [`split_table_name`](super::ddl::split_table_name).
#[must_use]
pub fn table(name: &str) -> String {
    let mut out = SqlBuf::<Sqlite>::default();
    match super::ddl::split_table_name(name) {
        (Some(schema), table) => {
            out.ident(&schema);
            out.push_char('.');
            out.ident(&table);
        }
        (None, table) => out.ident(&table),
    }
    out.as_sql().to_owned()
}

/// Quoted identifiers, separated by `, `.
pub fn ident_list<S: AsRef<str>>(names: &[S]) -> String {
    names
        .iter()
        .map(|name| ident(name.as_ref()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The name of a server setting, quoted per part: `"app"."user"`. The server ignores its case.
#[must_use]
pub fn setting(name: &str) -> String {
    name.split('.').map(ident).collect::<Vec<_>>().join(".")
}

/// A string literal: `'it''s'`. A backslash is an ordinary character (`SQLite`, and PostgreSQL
/// with `standard_conforming_strings`, which every connection turns on).
#[must_use]
pub fn text(value: &str) -> String {
    format!("'{}'", escaped(value))
}

/// The inside of a string literal: every `'` doubled.
#[must_use]
pub fn escaped(value: &str) -> String {
    value.replace('\'', "''")
}

/// `/*note*/`, the note made safe with `comment_text`. PostgreSQL nests comments, so a note that ends
/// in `/` is kept apart from the `*/` that follows (`/*` would open another one).
#[must_use]
pub fn block_comment(note: &str) -> String {
    let note = super::select::comment_text(note);
    let gap = if note.ends_with('/') { " " } else { "" };
    format!("/*{note}{gap}*/")
}

/// `$$body$$`, or `$loco$body$loco$` when the body would end the `$$` early.
#[must_use]
pub fn dollar_block(body: &str) -> String {
    let mut tag = "$$".to_owned();
    let mut n = 0;
    // The closing tag must be the first one the server meets, also when the body ends in `$`.
    while format!("{body}{tag}").find(&tag) != Some(body.len()) {
        tag = if n == 0 {
            "$loco$".to_owned()
        } else {
            format!("$loco{n}$")
        };
        n += 1;
    }
    format!("{tag}{body}{tag}")
}

/// A name `SQLite` keeps as written in a constraint (`CONSTRAINT price_check CHECK ..`, the text
/// Rails writes): bare when it can stand bare, else quoted.
#[must_use]
pub fn sqlite_constraint(name: &str) -> String {
    if is_word(name) && !is_one_of(name, SQLITE_RESERVED) {
        name.to_owned()
    } else {
        ident(name)
    }
}

/// A column name written alone: bare when both databases read the bare word as that column, else
/// quoted (`Title`, which PostgreSQL would fold, `order`, `user`, `first name`).
#[must_use]
pub fn bare_column(name: &str) -> String {
    let plain = is_word(name) && !name.bytes().any(|b| b.is_ascii_uppercase());
    if plain && !is_one_of(name, SQLITE_RESERVED) && !is_one_of(name, POSTGRES_RESERVED) {
        name.to_owned()
    } else {
        ident(name)
    }
}

/// `[A-Za-z_][A-Za-z0-9_]*`.
#[must_use]
pub fn is_word(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.first().is_some_and(|b| !b.is_ascii_digit())
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

/// An index method of PostgreSQL, one word; `what` names it in the message.
pub fn method(what: &str, text: &str) -> Result<String> {
    let inner = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    if is_word(text) || inner.is_some_and(|t| !t.is_empty() && !t.contains(['"', '\0'])) {
        return Ok(keywords_quoted(text));
    }
    Err(refused(what, text, "a plain name"))
}

/// The name `text` starts with, as in [`check_name_path`], for PostgreSQL: a word it would not read
/// as a name (`order`) in quotes. The rest stays as written, so `BTREE` is still `btree`.
#[must_use]
pub fn keywords_quoted(text: &str) -> String {
    let end = name_path_end(text).unwrap_or(0);
    // Every second part is inside quotes, where a doubled quote makes an empty part.
    let parts: Vec<String> = text[..end]
        .split('"')
        .enumerate()
        .map(|(n, part)| {
            if n % 2 == 1 {
                return part.to_owned();
            }
            let words: Vec<String> = part
                .split('.')
                .map(|word| {
                    if is_one_of(word, POSTGRES_RESERVED) {
                        ident(&word.to_ascii_lowercase())
                    } else {
                        word.to_owned()
                    }
                })
                .collect();
            words.join(".")
        })
        .collect();
    format!("{}{}", parts.join("\""), &text[end..])
}

/// An error unless `text` is a name, maybe with its schema: plain or quoted words between dots.
pub fn check_name_path(what: &str, text: &str) -> Result<()> {
    if name_path_end(text) == Some(text.len()) {
        return Ok(());
    }
    Err(refused(
        what,
        text,
        "a name, with its schema if it needs one",
    ))
}

/// An error unless `text` is an operator class: a name as in [`check_name_path`], then maybe its
/// parameters, `gist_trgm_ops(siglen = 32)`.
pub fn check_opclass(text: &str) -> Result<()> {
    let ok = name_path_end(text).is_some_and(|end| {
        let rest = text[end..].trim();
        // These words are the order of the index, not a class.
        if is_one_of(&text[..end], "asc desc nulls") {
            return false;
        }
        rest.is_empty()
            || rest
                .strip_prefix('(')
                .and_then(|r| r.strip_suffix(')'))
                .is_some_and(|list| {
                    list.split(',').all(|pair| {
                        pair.split_once('=').is_some_and(|(key, value)| {
                            let value = value.trim();
                            is_word(key.trim())
                                && !value.is_empty()
                                && value
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
                        })
                    })
                })
    });
    if ok {
        return Ok(());
    }
    Err(refused("operator class", text, "an operator class name"))
}

/// An error unless `text` is a sort order: `ASC` or `DESC`, `NULLS FIRST` or `NULLS LAST`, or one
/// of each.
pub fn check_sort_order(text: &str) -> Result<()> {
    let upper = text.to_ascii_uppercase();
    let words: Vec<&str> = upper.split_ascii_whitespace().collect();
    let rest = match words.as_slice() {
        ["ASC" | "DESC", rest @ ..] => rest,
        all => all,
    };
    if !words.is_empty() && matches!(rest, [] | ["NULLS", "FIRST" | "LAST"]) {
        return Ok(());
    }
    Err(refused(
        "index order",
        text,
        "ASC, DESC, NULLS FIRST or NULLS LAST",
    ))
}

fn refused(what: &str, text: &str, wanted: &str) -> Error {
    Error::Configuration(format!("{what} `{text}` must be {wanted}"))
}

/// Where the dotted name at the start of `text` ends; `None` when there is none.
fn name_path_end(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = 0;
    loop {
        if bytes.get(at) == Some(&b'"') {
            let start = at + 1;
            at = start;
            loop {
                match (bytes.get(at)?, bytes.get(at + 1)) {
                    (b'"', Some(b'"')) => at += 2,
                    (b'"', _) => break,
                    (0, _) => return None,
                    _ => at += 1,
                }
            }
            if at == start {
                return None;
            }
            at += 1;
        } else {
            let len = bytes[at..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                .count();
            if !is_word(&text[at..at + len]) {
                return None;
            }
            at += len;
        }
        if bytes.get(at) != Some(&b'.') {
            return Some(at);
        }
        at += 1;
    }
}

fn is_one_of(word: &str, list: &str) -> bool {
    list.split_ascii_whitespace()
        .any(|w| w.eq_ignore_ascii_case(word))
}

/// The words `SQLite` does not read as a name.
const SQLITE_RESERVED: &str = "add all alter and as autoincrement between case check collate \
    commit constraint create default deferrable delete distinct drop else escape except exists \
    foreign from group having in index insert intersect into is isnull join limit not nothing \
    notnull null on or order primary raise references returning select set table then to transaction \
    union unique update using values when where";

/// The words PostgreSQL does not read as a column name, or reads as something else (`user`).
const POSTGRES_RESERVED: &str = "all analyse analyze and any array as asc asymmetric \
    authorization between bigint binary bit boolean both case cast char character check coalesce \
    collate collation column concurrently constraint create cross current_catalog current_date \
    current_role current_schema current_time current_timestamp current_user dec decimal default \
    deferrable desc distinct do else end except exists extract false fetch float for foreign \
    freeze from full grant greatest group grouping having ilike in initially inner inout int \
    integer intersect interval into is isnull join json json_array json_arrayagg json_exists \
    json_object json_objectagg json_query json_scalar json_serialize json_table json_value \
    lateral leading least left like limit localtime localtimestamp merge_action national natural \
    nchar none normalize not notnull null nullif numeric offset on only or order out outer \
    overlaps overlay placing position precision primary real references returning right row \
    select session_user setof similar smallint some substring symmetric system_user table \
    tablesample then time timestamp to trailing treat trim true union unique user using values \
    varchar variadic verbose when where window with xmlattributes xmlconcat xmlelement xmlexists \
    xmlforest xmlnamespaces xmlparse xmlpi xmlroot xmlserialize xmltable";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_values() {
        assert_eq!(ident("a\"b"), "\"a\"\"b\"");
        assert_eq!(table("s.t"), "\"s\".\"t\"");
        assert_eq!(table("\"s.t\""), "\"s.t\"");
        assert_eq!(ident_list(&["a", "b\""]), "\"a\", \"b\"\"\"");
        assert_eq!(text("it's"), "'it''s'");
        assert_eq!(setting("app.user"), "\"app\".\"user\"");
    }

    #[test]
    fn a_keyword_is_quoted_where_a_name_is_written_bare() {
        for (text, want) in [
            ("btree", "btree"),
            ("BTREE", "BTREE"),
            ("order", "\"order\""),
            ("ORDER", "\"order\""),
            ("user.order", "\"user\".\"order\""),
            ("\"order\"", "\"order\""),
            ("\"a.order\".group", "\"a.order\".\"group\""),
            ("\"a\"\"order\"", "\"a\"\"order\""),
            ("order(siglen = 32)", "\"order\"(siglen = 32)"),
        ] {
            assert_eq!(keywords_quoted(text), want);
        }
        assert_eq!(method("m", "order").unwrap(), "\"order\"");
        assert_eq!(method("m", "\"My m\"").unwrap(), "\"My m\"");
        for text in ["", "\"\"", "a b", "a.b", "\"a\"b\"", "gin (x"] {
            assert!(method("m", text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_name_has_no_zero_byte() {
        assert!(check_name_path("name", "\"a b\"").is_ok());
        assert!(check_name_path("name", "\"a\0b\"").is_err());
    }

    #[test]
    fn a_comment_ends_where_it_should() {
        assert_eq!(block_comment("app:Blog"), "/*app:Blog*/");
        assert_eq!(block_comment("path:/posts/"), "/*path:/posts/ */");
        assert_eq!(block_comment("a*/ b"), "/*a* / b*/");
        assert_eq!(block_comment("a*\0/ b"), "/*a* / b*/");
    }

    #[test]
    fn a_dollar_block_holds_any_body() {
        assert_eq!(dollar_block("\nx\n"), "$$\nx\n$$");
        assert_eq!(dollar_block("a$$b"), "$loco$a$$b$loco$");
        assert_eq!(dollar_block("$$ $loco$"), "$loco1$$$ $loco$$loco1$");
        assert_eq!(dollar_block("a$"), "$loco$a$$loco$");
    }

    #[test]
    fn a_bare_name_is_quoted_when_it_must_be() {
        for (name, want) in [
            ("price_check", "price_check"),
            ("PriceCheck", "PriceCheck"),
            ("order", "\"order\""),
            ("price-positive", "\"price-positive\""),
            ("1st", "\"1st\""),
            ("", "\"\""),
        ] {
            assert_eq!(sqlite_constraint(name), want);
        }
        for (name, want) in [
            ("title", "title"),
            ("Title", "\"Title\""),
            ("user", "\"user\""),
            ("raise", "\"raise\""),
            ("a, b", "\"a, b\""),
        ] {
            assert_eq!(bare_column(name), want);
        }
    }

    #[test]
    fn words_the_grammar_takes_bare() {
        assert!(method("x", "gin").is_ok());
        assert!(method("x", "gin (a)").is_err());
        for ok in ["f", "float8mi", "s.f", "\"S\".\"a\"\"b\""] {
            assert!(check_name_path("x", ok).is_ok(), "{ok}");
        }
        for bad in ["", ".f", "f.", "a b", "f()", "\"\"", "\"f", "f;", "1f", "é"] {
            assert!(check_name_path("x", bad).is_err(), "{bad}");
        }
        for ok in ["text_pattern_ops", "s.ops", "gist_trgm_ops(siglen = 32)"] {
            assert!(check_opclass(ok).is_ok(), "{ok}");
        }
        for bad in [
            "a, b",
            "ops)",
            "ops(x)",
            "ops(a=1) x",
            "ops(a=')')",
            "desc",
            "ASC",
        ] {
            assert!(check_opclass(bad).is_err(), "{bad}");
        }
        for ok in ["desc", "DESC NULLS LAST", "nulls first"] {
            assert!(check_sort_order(ok).is_ok(), "{ok}");
        }
        for bad in ["", "desc, x", "nulls", "asc desc"] {
            assert!(check_sort_order(bad).is_err(), "{bad}");
        }
    }
}
