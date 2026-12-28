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
//! That costs a render and a parse for each variable, so it waits until
//! somebody asks; most runs of an app never do.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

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
    /// The files, a later one merged over those before it.
    files: Vec<File>,
    /// What [`Self::entries`] found.
    entries: OnceLock<Entries>,
    /// The texts of all the variables read.
    texts: BTreeSet<String>,
}

/// An entry covers the value at its path and everything under it.
type Entries = BTreeMap<KeyPath, Source>;

/// A config file as it was read: enough to render it again, whatever has
/// happened to the environment since.
#[derive(Clone)]
pub struct File {
    /// Before rendering.
    pub content: String,
    /// The variables it read. One that is not here was not set.
    pub reads: Reads,
}

impl File {
    /// Its values, with `replace` in place of what those variables held.
    fn values(&self, replace: Reads) -> Option<Value> {
        let mut reads = self.reads.clone();
        reads.extend(replace);
        let text = super::template::render_again(&self.content, reads).ok()?;
        serde_yaml::from_str(&text).ok()
    }
}

// The texts are secrets: never print them.
impl std::fmt::Debug for Sources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sources({} variables)", self.texts.len())
    }
}

impl Sources {
    /// The sources of the values in one file.
    pub fn of(file: File) -> Self {
        Self {
            texts: file.reads.values().cloned().collect(),
            files: vec![file],
            entries: OnceLock::new(),
        }
    }

    /// The sources of these files with those of `over` merged over them (see
    /// `merge_yaml`).
    pub fn merge(mut self, over: Self) -> Self {
        self.files.extend(over.files);
        self.texts.extend(over.texts);
        self.entries = OnceLock::new();
        self
    }

    /// Whether [`Self::entries`] has rendered the files again.
    #[cfg(test)]
    pub fn traced(&self) -> bool {
        self.entries.get().is_some()
    }

    fn entries(&self) -> &Entries {
        self.entries.get_or_init(|| {
            let mut entries = Entries::new();
            for file in &self.files {
                let values = file.values(Reads::new());
                // What this file sets is no longer an earlier one's.
                if let Some(values) = &values {
                    entries.retain(|path, _| !replaces(values, path));
                }
                entries.extend(trace(values.as_ref(), file));
            }
            entries
        })
    }

    /// Whether a file reads the environment variable `name`, which is set.
    pub fn read(&self, name: &str) -> bool {
        let mut reads = self.files.iter().flat_map(|file| file.reads.keys());
        reads.any(|variable| matches!(variable, Variable::Env(read) if read == name))
    }

    /// Whether a variable holds text that YAML takes for a comment.
    pub fn any_comment(&self) -> bool {
        self.texts.iter().any(|text| is_comment(text))
    }

    /// The entries that cover `path` or lie under it.
    fn touching<'a>(&'a self, path: &'a [String]) -> impl Iterator<Item = &'a Source> {
        self.entries()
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
        self.entries().get(path)?.text.as_deref()
    }

    /// The values under `path` that are one variable and nothing else.
    pub fn texts_under<'a>(
        &'a self,
        path: &'a [String],
    ) -> impl Iterator<Item = (&'a KeyPath, &'a str)> {
        self.entries()
            .iter()
            .filter(move |(at, _)| at.starts_with(path))
            .filter_map(|(at, source)| Some((at, source.text.as_deref()?)))
    }

    /// The source covering exactly `path` or a parent of it.
    pub fn covering(&self, path: &[String]) -> Option<&Source> {
        (0..=path.len()).find_map(|end| self.entries().get(&path[..end]))
    }

    /// `message` without any text that came from a variable.
    pub fn redact(&self, message: &str) -> String {
        redact(message, &self.texts)
    }
}

/// Whether YAML reads `text`, written without quotes, as a comment.
pub fn is_comment(text: &str) -> bool {
    text.trim_start().starts_with('#')
}

fn insert(entries: &mut Entries, path: &[String], variable: &Variable, text: Option<String>) {
    let source = entries.entry(path.to_vec()).or_default();
    source.variables.insert(variable.clone());
    source.text = if source.variables.len() == 1 {
        text
    } else {
        None
    };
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

/// Finds the values of `file`, which are `parsed`, that came from a variable.
fn trace(parsed: Option<&Value>, file: &File) -> Entries {
    let mut entries = Entries::new();
    for (variable, text) in &file.reads {
        let with =
            |marker: &str| file.values(Reads::from([(variable.clone(), marker.to_string())]));
        match (parsed, with(MARKER).or_else(|| with(NUMBER_MARKER))) {
            (Some(parsed), Some(marked)) => compare(
                parsed,
                &marked,
                &mut Vec::new(),
                variable,
                text,
                &mut entries,
            ),
            // No way to tell which values it reached: count all of them.
            _ => insert(&mut entries, &[], variable, None),
        }
    }
    entries
}

/// The variables whose value keeps `file` from being valid YAML, given that it
/// does not parse as it is.
pub fn breaking(file: &File) -> Vec<Variable> {
    let reads = &file.reads;
    let marked = |variable: &Variable| (variable.clone(), MARKER.to_string());
    let alone: Vec<Variable> = reads
        .keys()
        .filter(|variable| file.values(Reads::from([marked(variable)])).is_some())
        .cloned()
        .collect();
    if alone.is_empty() && file.values(reads.keys().map(marked).collect()).is_some() {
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
    out: &mut Entries,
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
                    insert(out, path, variable, None);
                    return;
                }
            }
            for (key, value) in a {
                path.push(key_text(key));
                match b.get(key) {
                    Some(marked) => compare(value, marked, path, variable, text, out),
                    None => insert(out, path, variable, None),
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
            insert(out, path, variable, Some(text.to_string()));
        }
        _ => insert(out, path, variable, None),
    }
}
