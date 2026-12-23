//! Where configuration values came from.
//!
//! A config file is rendered as text and then parsed, so once it is parsed
//! nothing tells `password: 1234` typed in the file from the same line filled
//! by `get_env`. Two things need to know: errors and `config show`, which must
//! not print such a value, and text fields, which must accept an all-digit
//! password that YAML read as a number.
//!
//! [`trace`] finds out by rendering the file again with one variable at a time
//! replaced by a marker: every value that changes came from that variable.

use std::collections::{BTreeMap, BTreeSet};

use serde_yaml::Value;

use crate::tera::{Reads, Variable};

/// Stands in for a variable's value. Plain letters and digits, so it is a YAML
/// string wherever it lands.
const MARKER: &str = "locomarker7f3a91c5";
/// The second try, for a variable that goes through a filter such as `| int`.
const NUMBER_MARKER: &str = "1700000009";

/// The keys leading to a value. A sequence index is a number.
pub type KeyPath = Vec<String>;

/// A value that came, entirely or in part, from outside the file.
#[derive(Clone, Default)]
pub struct Source {
    /// The environment variables and credentials it was built from.
    pub variables: BTreeSet<Variable>,
    /// The exact text, when the value is one variable and nothing else.
    pub text: Option<String>,
}

/// Every value of a configuration that came from an environment variable or a
/// credential.
#[derive(Clone, Default)]
pub struct Sources {
    /// An entry covers the value at its path and everything under it.
    entries: BTreeMap<KeyPath, Source>,
    /// The texts of all the variables read.
    texts: BTreeSet<String>,
}

// The texts are secrets: never print them.
impl std::fmt::Debug for Sources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sources({} values)", self.entries.len())
    }
}

impl Sources {
    /// The entries that cover `path` or lie under it.
    fn touching<'a>(&'a self, path: &'a [String]) -> impl Iterator<Item = &'a Source> {
        self.entries
            .iter()
            .filter(move |(at, _)| at.starts_with(path) || path.starts_with(at))
            .map(|(_, source)| source)
    }

    /// Whether the value at `path`, or a part of it, came from outside.
    pub fn touches(&self, path: &[String]) -> bool {
        self.touching(path).next().is_some()
    }

    /// The variables the value at `path` was built from.
    pub fn variables(&self, path: &[String]) -> BTreeSet<Variable> {
        self.touching(path)
            .flat_map(|source| source.variables.iter().cloned())
            .collect()
    }

    /// The text of the variable that is the whole value at `path`.
    pub fn text(&self, path: &[String]) -> Option<&str> {
        self.entries.get(path)?.text.as_deref()
    }

    /// The values under `path` that are one variable and nothing else.
    pub fn texts_under<'a>(
        &'a self,
        path: &'a [String],
    ) -> impl Iterator<Item = (&'a KeyPath, &'a str)> {
        self.entries
            .iter()
            .filter(move |(at, _)| at.starts_with(path))
            .filter_map(|(at, source)| Some((at, source.text.as_deref()?)))
    }

    /// The source covering exactly `path` or a parent of it.
    pub fn covering(&self, path: &[String]) -> Option<&Source> {
        (0..=path.len()).find_map(|end| self.entries.get(&path[..end]))
    }

    /// `message` without any text that came from a variable.
    pub fn redact(&self, message: &str) -> String {
        redact(message, &self.texts)
    }

    fn insert(&mut self, path: &[String], variable: &Variable, text: Option<String>) {
        let source = self.entries.entry(path.to_vec()).or_default();
        source.variables.insert(variable.clone());
        source.text = if source.variables.len() == 1 {
            text
        } else {
            None
        };
    }

    /// The sources of `base` with `local`, whose sources are `other`, merged
    /// over it (see `merge_yaml`): what `local` sets is no longer `base`'s.
    pub fn merge(mut self, local: &Value, other: Self) -> Self {
        self.entries.retain(|path, _| !replaces(local, path));
        self.entries.extend(other.entries);
        self.texts.extend(other.texts);
        self
    }
}

/// Whether merging `local` over a file replaces the file's value at `path`.
fn replaces(local: &Value, path: &[String]) -> bool {
    match (local, path.split_first()) {
        (Value::Mapping(map), Some((key, rest))) => map
            .iter()
            .find(|(k, _)| key_text(k) == *key)
            .is_some_and(|(_, value)| replaces(value, rest)),
        (Value::Mapping(_), None) => false,
        _ => true,
    }
}

/// A mapping key as text.
pub fn key_text(key: &Value) -> String {
    match key {
        Value::String(s) => s.clone(),
        other => serde_yaml::to_string(other)
            .unwrap_or_default()
            .trim_end()
            .to_string(),
    }
}

/// Replaces each of `texts` in `message`. A short one is replaced only where
/// it stands alone, so a variable set to `1` does not blank every `1`.
pub fn redact(message: &str, texts: &BTreeSet<String>) -> String {
    const SHORT: usize = 4;
    let mut texts: Vec<&String> = texts.iter().filter(|t| !t.trim().is_empty()).collect();
    texts.sort_by_key(|t| std::cmp::Reverse(t.len()));
    let mut out = message.to_string();
    for text in texts {
        // Serde quotes strings with `{:?}`, which escapes them.
        let escaped = format!("{text:?}");
        out = out.replace(&escaped, crate::credentials::MASKED);
        for needle in [text.as_str(), text.trim()] {
            if needle.chars().count() >= SHORT {
                out = out.replace(needle, crate::credentials::MASKED);
            } else {
                out = replace_alone(&out, needle);
            }
        }
        // YAML may have read only a part of it: `!tag rest`, or two lines.
        for part in text.split(|c: char| c.is_whitespace() || ",:#&*!|>'\"[]{}".contains(c)) {
            if part.chars().count() >= SHORT {
                out = replace_alone(&out, part);
            }
        }
    }
    out
}

fn replace_alone(message: &str, needle: &str) -> String {
    let mut out = String::new();
    let mut rest = message;
    while let Some(at) = rest.find(needle) {
        let (before, after) = (&rest[..at], &rest[at + needle.len()..]);
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        out.push_str(before);
        if word(before.chars().next_back()) || word(after.chars().next()) {
            out.push_str(needle);
        } else {
            out.push_str(crate::credentials::MASKED);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Finds the values of `parsed` that came from `reads`, the variables its file
/// read. `render` renders the file with the given variables replaced.
pub fn trace(parsed: &Value, reads: &Reads, render: impl Fn(&Reads) -> Option<Value>) -> Sources {
    let mut sources = Sources {
        texts: reads.values().cloned().collect(),
        ..Sources::default()
    };
    for (variable, text) in reads {
        let with = |marker: &str| render(&Reads::from([(variable.clone(), marker.to_string())]));
        match with(MARKER).or_else(|| with(NUMBER_MARKER)) {
            Some(marked) => compare(
                parsed,
                &marked,
                &mut Vec::new(),
                variable,
                text,
                &mut sources,
            ),
            // No way to tell which values it reached: count all of them.
            None => sources.insert(&[], variable, None),
        }
    }
    sources
}

/// The variables whose value keeps a file from being valid YAML, given that
/// the file does not parse as it is.
pub fn breaking(reads: &Reads, render: impl Fn(&Reads) -> Option<Value>) -> Vec<Variable> {
    let marked = |variable: &Variable| (variable.clone(), MARKER.to_string());
    let alone: Vec<Variable> = reads
        .keys()
        .filter(|variable| render(&Reads::from([marked(variable)])).is_some())
        .cloned()
        .collect();
    if alone.is_empty() && render(&reads.keys().map(marked).collect()).is_some() {
        return reads.keys().cloned().collect();
    }
    alone
}

fn compare(
    value: &Value,
    marked: &Value,
    path: &mut KeyPath,
    variable: &Variable,
    text: &str,
    out: &mut Sources,
) {
    match (value, marked) {
        (Value::Mapping(a), Value::Mapping(b)) => {
            // A key made from the variable: the mapping itself shows it.
            if b.keys().any(|k| !a.contains_key(k)) {
                let made = |k: &Value| {
                    let k = key_text(k);
                    k.contains(MARKER) || k.contains(NUMBER_MARKER)
                };
                if b.keys().any(made) {
                    out.insert(path, variable, None);
                    return;
                }
            }
            for (key, value) in a {
                path.push(key_text(key));
                match b.get(key) {
                    Some(marked) => compare(value, marked, path, variable, text, out),
                    None => out.insert(path, variable, None),
                }
                path.pop();
            }
        }
        (Value::Sequence(a), Value::Sequence(b)) if a.len() == b.len() => {
            for (index, (value, marked)) in a.iter().zip(b).enumerate() {
                path.push(index.to_string());
                compare(value, marked, path, variable, text, out);
                path.pop();
            }
        }
        (a, b) if a == b => {}
        (_, Value::String(s)) if s == MARKER => {
            out.insert(path, variable, Some(text.to_string()));
        }
        _ => out.insert(path, variable, None),
    }
}
