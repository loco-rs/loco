//! PostgreSQL array text: `{a,"b c",NULL}`. Rails' `OID::Array#serialize` / `#deserialize` with a
//! delimiter (`","` for every type but `box`, `";"` for it).
//!
//! An element is [`ArrayValue::Null`], a [`ArrayValue::Text`] string or a nested
//! [`ArrayValue::Array`]. Text is quoted when it is empty, is `NULL` (any case), or holds the
//! delimiter, a brace, a double quote, a backslash or whitespace; the quote and the backslash
//! are escaped with a backslash.

use crate::error::{Error, Result};

/// One element of a PostgreSQL array in text form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArrayValue {
    /// `NULL`.
    Null,
    /// A string element.
    Text(String),
    /// A nested array (a further dimension).
    Array(Vec<Self>),
}

/// An array literal's delimiter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArrayText {
    delimiter: char,
}

impl Default for ArrayText {
    fn default() -> Self {
        Self { delimiter: ',' }
    }
}

impl ArrayText {
    /// An array literal that separates its elements with `delimiter`.
    #[must_use]
    pub const fn with_delimiter(delimiter: char) -> Self {
        Self { delimiter }
    }

    /// The text of `items` as an array literal (Rails `OID::Array#serialize`).
    #[must_use]
    pub fn serialize(&self, items: &[ArrayValue]) -> String {
        let mut out = String::from("{");
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                out.push(self.delimiter);
            }
            match item {
                ArrayValue::Null => out.push_str("NULL"),
                ArrayValue::Text(s) => self.quote(s, &mut out),
                ArrayValue::Array(inner) => out.push_str(&self.serialize(inner)),
            }
        }
        out.push('}');
        out
    }

    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "signature kept as is; passing by value would change an item other code calls, outside a lint-only pass"
    )]
    fn quote(&self, s: &str, out: &mut String) {
        let plain = !s.is_empty()
            && !s.eq_ignore_ascii_case("null")
            && !s.chars().any(|c| {
                c == self.delimiter || matches!(c, '{' | '}' | '"' | '\\') || c.is_whitespace()
            });
        if plain {
            out.push_str(s);
            return;
        }
        out.push('"');
        for c in s.chars() {
            if matches!(c, '"' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
    }

    /// What assigning the string `text` to an array attribute stores (Rails `OID::Array#cast`): the
    /// elements of the literal, or no elements when `text` is not an array literal.
    #[must_use]
    pub fn cast(&self, text: &str) -> Vec<ArrayValue> {
        self.deserialize(text).unwrap_or_default()
    }

    /// The elements of the array literal `text` (Rails `OID::Array#deserialize`).
    ///
    /// # Errors
    /// `Error::Configuration` when `text` is not an array literal.
    pub fn deserialize(&self, text: &str) -> Result<Vec<ArrayValue>> {
        let chars: Vec<char> = text.trim().chars().collect();
        let mut at = 0;
        let out = self.parse(&chars, &mut at)?;
        if at != chars.len() {
            return Err(Error::Configuration(format!(
                "`{text}` has text after the array literal"
            )));
        }
        Ok(out)
    }

    /// A double-quoted element, with `\\` escapes; `at` starts on the opening quote and ends after the closing one.
    fn parse_quoted(chars: &[char], at: &mut usize, bad: &dyn Fn(&str) -> Error) -> Result<String> {
        *at += 1;
        let mut s = String::new();
        loop {
            match chars.get(*at) {
                Some('\\') => {
                    *at += 1;
                    s.push(*chars.get(*at).ok_or_else(|| bad("unfinished escape"))?);
                }
                Some('"') => break,
                Some(c) => s.push(*c),
                None => return Err(bad("unterminated quote")),
            }
            *at += 1;
        }
        *at += 1;
        Ok(s)
    }

    /// An unquoted element, up to the delimiter or `}`; a bare `NULL` is no value.
    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "signature kept as is; passing by value would change an item other code calls, outside a lint-only pass"
    )]
    fn parse_bare(&self, chars: &[char], at: &mut usize) -> ArrayValue {
        let start = *at;
        while let Some(c) = chars.get(*at) {
            if *c == self.delimiter || *c == '}' {
                break;
            }
            *at += 1;
        }
        let s: String = chars[start..*at].iter().collect();
        let s = s.trim().to_owned();
        if s.eq_ignore_ascii_case("null") {
            ArrayValue::Null
        } else {
            ArrayValue::Text(s)
        }
    }

    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "signature kept as is; passing by value would change an item other code calls, outside a lint-only pass"
    )]
    fn parse(&self, chars: &[char], at: &mut usize) -> Result<Vec<ArrayValue>> {
        let bad = |m: &str| Error::Configuration(format!("malformed array literal: {m}"));
        if chars.get(*at) != Some(&'{') {
            return Err(bad("it must start with `{`"));
        }
        *at += 1;
        let mut items = Vec::new();
        if chars.get(*at) == Some(&'}') {
            *at += 1;
            return Ok(items);
        }
        loop {
            match chars.get(*at) {
                Some('{') => items.push(ArrayValue::Array(self.parse(chars, at)?)),
                Some('"') => items.push(ArrayValue::Text(Self::parse_quoted(chars, at, &bad)?)),
                Some(_) => items.push(self.parse_bare(chars, at)),
                None => return Err(bad("unterminated array")),
            }
            match chars.get(*at) {
                Some('}') => {
                    *at += 1;
                    return Ok(items);
                }
                Some(c) if *c == self.delimiter => *at += 1,
                _ => return Err(bad("expected the delimiter or `}`")),
            }
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed unwrap is the failing test"
)]
mod tests {
    use super::*;

    fn text(s: &str) -> ArrayValue {
        ArrayValue::Text(s.to_owned())
    }

    #[test]
    fn round_trips_and_quotes_as_postgresql() {
        let comma = ArrayText::default();
        let items = vec![text("hello,"), text("world;")];
        assert_eq!(comma.serialize(&items), r#"{"hello,",world;}"#);
        let semi = ArrayText::with_delimiter(';');
        assert_eq!(semi.serialize(&items), r#"{hello,;"world;"}"#);
        for (array, literal) in [
            (&comma, r#"{"hello,",world;}"#),
            (&semi, r#"{hello,;"world;"}"#),
        ] {
            assert_eq!(array.deserialize(literal).unwrap(), items);
        }
        assert_eq!(
            comma.deserialize("{1,2,3}").unwrap(),
            vec![text("1"), text("2"), text("3")]
        );
        assert_eq!(comma.deserialize("{}").unwrap(), vec![]);
        assert_eq!(comma.deserialize("{NULL}").unwrap(), vec![ArrayValue::Null]);
        let nested = vec![ArrayValue::Array(vec![text("nový"), text("ファイル")])];
        assert_eq!(
            comma.deserialize(&comma.serialize(&nested)).unwrap(),
            nested
        );
        assert!(comma.deserialize("{a").is_err());
    }
}
