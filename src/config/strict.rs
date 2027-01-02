//! Decodes a parsed configuration, refusing keys that nothing reads.
//!
//! Serde ignores an unknown field unless its struct opts out, and its errors
//! name neither the place nor stay clear of the value. This deserializer walks
//! a [`Value`] the way `serde_yaml` does, and adds three things: it compares
//! every mapping with the fields of the struct reading it, it knows the path
//! of an error, and it reads a text field filled by a variable from the
//! variable, so a password of digits stays text.

use std::{cell::RefCell, collections::BTreeSet, fmt::Display};

use serde::{
    de::{
        self, value::StrDeserializer, DeserializeOwned, DeserializeSeed, Deserializer, EnumAccess,
        IntoDeserializer, MapAccess, SeqAccess, Unexpected, VariantAccess, Visitor,
    },
    forward_to_deserialize_any,
};
use serde_yaml::Value;

use super::sources::{is_comment, key_text, KeyPath, Sources};

/// A key that nothing reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownKey {
    /// Where it is, the key included.
    pub path: KeyPath,
    /// The keys that are read there.
    pub valid: Vec<&'static str>,
    /// Whether it holds a list.
    pub list: bool,
}

/// Why a configuration does not decode, ready to print: it holds no value that
/// came from a variable or sits under a key named like a secret.
#[derive(Debug)]
pub struct Problem(pub String);

impl Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Decodes `value`, which is at `base` in the configuration. With
/// `refuse_unknown`, a key no struct reads is an error.
pub fn decode<T: DeserializeOwned>(
    value: &Value,
    base: &[String],
    sources: &Sources,
    refuse_unknown: bool,
) -> Result<T, Problem> {
    let mut attempt = Attempt {
        value,
        base,
        sources,
        refuse_unknown,
    };
    attempt.run(BTreeSet::new()).map_err(|failure| {
        if failure.unknown.is_empty() {
            Problem(failure.error.describe(sources))
        } else {
            Problem(unknown_keys_message(&failure.unknown, sources))
        }
    })
}

struct Attempt<'a> {
    value: &'a Value,
    base: &'a [String],
    sources: &'a Sources,
    refuse_unknown: bool,
}

struct Failure {
    error: DecodeError,
    unknown: Vec<UnknownKey>,
}

impl Attempt<'_> {
    /// Decodes with the values at `as_text` read as the text of their variable.
    ///
    /// Behind a tagged enum (`queue`, `cache`, `storage`) serde buffers the
    /// mapping before it knows the fields, so a text field asks for its text
    /// too late. The error tells which value it was; that one is then read as
    /// text from the start.
    fn run<T: DeserializeOwned>(&mut self, as_text: BTreeSet<KeyPath>) -> Result<T, Failure> {
        let ctx = Context {
            sources: self.sources,
            as_text,
            unknown: RefCell::default(),
        };
        let node = Node {
            value: self.value,
            path: self.base.to_vec(),
            ctx: &ctx,
        };
        let result = T::deserialize(node);
        let mut unknown = if self.refuse_unknown {
            ctx.unknown.into_inner()
        } else {
            Vec::new()
        };
        let error = match result {
            Ok(decoded) if unknown.is_empty() => return Ok(decoded),
            Ok(_) => DecodeError::from(Kind::Custom(String::new())),
            Err(error) => error,
        };
        if !unknown.is_empty() {
            return Err(Failure { error, unknown });
        }
        if let Kind::UnknownField { field, valid } = &error.kind {
            // Raised by `deny_unknown_fields` on a buffered mapping.
            let start = error.path.clone().unwrap_or_default();
            let mut path = start.clone();
            if let Some(found) = find_key(self.at(&start), field) {
                path.extend(found);
            } else {
                path.push(field.clone());
            }
            unknown.push(UnknownKey {
                list: matches!(self.at(&path).map(untag), Some(Value::Sequence(_))),
                path,
                valid: valid.to_vec(),
            });
            return Err(Failure { error, unknown });
        }
        if let Kind::Missing(field) = &error.kind
            && self.refuse_unknown
        {
            let unknown = self.instead_of(error.path.as_deref().unwrap_or_default(), field);
            if !unknown.is_empty() {
                return Err(Failure { error, unknown });
            }
        }
        if let Kind::Type { got, expected } = &error.kind
            && expected.contains("string")
            && ctx.as_text.len() < 16
        {
            let start = error.path.clone().unwrap_or_default();
            let candidates: Vec<KeyPath> = self
                .sources
                .texts_under(&start)
                .filter(|(at, text)| {
                    !text.is_empty()
                        && !ctx.as_text.contains(*at)
                        && self.at(at).is_some_and(|v| {
                            !matches!(v, Value::String(_)) && unexpected(v).to_string() == *got
                        })
                })
                .map(|(at, _)| at.clone())
                .collect();
            for candidate in candidates {
                let mut as_text = ctx.as_text.clone();
                as_text.insert(candidate);
                match self.run(as_text) {
                    Ok(decoded) => return Ok(decoded),
                    // Past this value, something else is wrong.
                    Err(next) if !next.unknown.is_empty() || !next.error.is_type() => {
                        return Err(next)
                    }
                    Err(_) => {}
                }
            }
        }
        Err(Failure { error, unknown })
    }

    /// The keys in the mapping at `path` that somebody wrote for the missing
    /// `field`: serde stops at a missing `from:` or `kind:` before it looks at
    /// the other keys.
    fn instead_of(&self, path: &[String], field: &'static str) -> Vec<UnknownKey> {
        let Some(Value::Mapping(map)) = self.at(path).map(untag) else {
            return Vec::new();
        };
        let location =
            field == "from" && path.starts_with(&["auth", "jwt", "location"].map(Into::into));
        let valid = if location {
            vec![field, "name"]
        } else {
            vec![field]
        };
        map.iter()
            .map(|(key, value)| (key_text(key), value))
            .filter(|(key, _)| !valid.contains(&key.as_str()))
            .filter(|(key, _)| location || !nearest(key, &valid, false).is_empty())
            .map(|(key, value)| UnknownKey {
                path: [path, &[key]].concat(),
                valid: valid.clone(),
                list: value.is_sequence(),
            })
            .collect()
    }

    fn at(&self, path: &[String]) -> Option<&Value> {
        let mut value = self.value;
        for key in path.get(self.base.len()..)? {
            value = child(untag(value), key)?;
        }
        Some(value)
    }
}

fn child<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Mapping(map) => map.iter().find(|(k, _)| key_text(k) == key).map(|(_, v)| v),
        Value::Sequence(items) => items.get(key.parse::<usize>().ok()?),
        _ => None,
    }
}

/// The path from `value` down to the nearest mapping with `key`.
fn find_key(value: Option<&Value>, key: &str) -> Option<KeyPath> {
    let mut level = vec![(Vec::new(), untag(value?))];
    while !level.is_empty() {
        let mut next = Vec::new();
        for (path, value) in level {
            let children: Vec<(String, &Value)> = match value {
                Value::Mapping(map) => map.iter().map(|(k, v)| (key_text(k), v)).collect(),
                Value::Sequence(items) => items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (i.to_string(), v))
                    .collect(),
                _ => continue,
            };
            for (name, value) in children {
                let mut path: KeyPath = path.clone();
                path.push(name.clone());
                if name == key {
                    return Some(path);
                }
                next.push((path, untag(value)));
            }
        }
        level = next;
    }
    None
}

/// The keys next to `tag` in the mapping at `path`, or in each mapping of the
/// list there, when the tag names a variant that takes none.
pub fn extra_keys(
    root: &Value,
    path: &[String],
    tag: &'static str,
    bare: impl Fn(&str) -> bool,
) -> Vec<UnknownKey> {
    let Some(value) = path
        .iter()
        .try_fold(root, |value, key| child(untag(value), key))
        .map(untag)
    else {
        return Vec::new();
    };
    let places: Vec<(KeyPath, &Value)> = match value {
        Value::Sequence(items) => items
            .iter()
            .enumerate()
            .map(|(i, item)| ([path, &[i.to_string()]].concat(), item))
            .collect(),
        value => vec![(path.to_vec(), value)],
    };
    let mut extra = Vec::new();
    for (place, value) in places {
        let (Value::Mapping(map), Some(Value::String(kind))) = (value, child(value, tag)) else {
            continue;
        };
        if bare(kind) {
            extra.extend(
                map.iter()
                    .map(|(key, value)| (key_text(key), value))
                    .filter(|(key, _)| key != tag)
                    .map(|(key, value)| UnknownKey {
                        path: [place.as_slice(), &[key]].concat(),
                        valid: vec![tag],
                        list: value.is_sequence(),
                    }),
            );
        }
    }
    extra
}

// ---- messages ----

/// The keys as they are written in the docs: `server.middlewares.cors`.
pub fn dotted(path: &[String]) -> String {
    path.join(".")
}

/// The line for an unknown key that has a valid name near it, or none.
fn valid_names(unknown: &UnknownKey) -> String {
    let path = dotted(&unknown.path);
    let key = unknown.path.last().map(String::as_str).unwrap_or_default();
    let mut valid = unknown.valid.clone();
    valid.sort_unstable();
    let quoted = |names: &[&str], between: &str| {
        let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
        names.join(between)
    };
    let list = quoted(&valid, ", ");
    let near = nearest(key, &valid, unknown.list);
    if !near.is_empty() {
        let near = quoted(&near, " or ");
        format!("unknown key `{path}`: did you mean {near}? Valid keys: {list}")
    } else if valid.is_empty() {
        format!("unknown key `{path}`: no key is read here")
    } else {
        format!("unknown key `{path}`: valid keys are {list}")
    }
}

/// One line per unknown key: where it is, the nearest valid name, and what to
/// do about a key an earlier version read.
pub fn unknown_keys_message(unknown: &[UnknownKey], sources: &Sources) -> String {
    let lines: Vec<String> = unknown
        .iter()
        .map(|unknown| {
            let line = advice(unknown).map_or_else(
                || valid_names(unknown),
                |advice| format!("unknown key `{}`: {advice}", dotted(&unknown.path)),
            );
            // A key can be made from a variable too.
            if sources.touches(&unknown.path) {
                sources.redact(&line)
            } else {
                line
            }
        })
        .collect();
    lines.join("\n  ")
}

/// What to do about a key that is not a typo: one that an earlier version
/// read, one that this build leaves out, or a header that looks like another.
fn advice(unknown: &UnknownKey) -> Option<String> {
    let path: Vec<&str> = unknown.path.iter().map(String::as_str).collect();
    let text = match path.as_slice() {
        ["server", "middlewares", "secure_headers", "overrides", _] => {
            let known = unknown.valid.first()?;
            return Some(format!(
                "did you mean `{known}`? If it is a header of your own, set `{known}` as well"
            ));
        }
        ["server", "middlewares", "remote_ip", "trusted_proxies"] => {
            "it was removed in 1.0. Loco now trusts one source for the client address: delete the \
             key and set `server.middlewares.remote_ip.source`, for example \
             `RightmostXForwardedFor` behind one proxy or `CfConnectingIp` behind Cloudflare"
        }
        ["server", "middlewares", "limit_payload", "enable"] => {
            "nothing ever read it, and the limit is always on. Delete the key; to turn the limit \
             off, set `server.middlewares.limit_payload.body_limit: disable`"
        }
        ["database"] => {
            "this app is built without a database. Delete the block, or enable the `sqlite` or \
             `postgres` feature of `loco-rs`"
        }
        ["redis"] => "it is now `queue:` with `kind: Redis`",
        ["credentials"] => {
            "credentials are not written in this file. Run `cargo loco credentials edit` and read \
             one with `<%= credential(name=\"..\") %>`"
        }
        [.., "<<"] => "YAML merge keys are not supported. Write the keys out",
        _ => return None,
    };
    Some(text.to_string())
}

/// Keys an app names itself that are a misspelling of a `known` one, each with
/// the name it is close to. Stricter than [`nearest`]: the app may well mean
/// what it wrote.
pub fn misspelled<'a>(
    place: &[&str],
    keys: impl Iterator<Item = &'a String>,
    known: &[&'static str],
) -> Vec<UnknownKey> {
    let normal = |s: &str| s.to_lowercase().replace('_', "-");
    let mut found = Vec::new();
    for key in keys {
        if known.iter().any(|name| name.eq_ignore_ascii_case(key)) {
            continue;
        }
        let near = known.iter().find(|name| {
            let allowed = match name.len() {
                0..=4 => 0,
                5..=7 => 1,
                _ => 2,
            };
            distance(&normal(key), &normal(name)) <= allowed
        });
        if let Some(name) = near {
            let place = place.iter().map(ToString::to_string);
            found.push(UnknownKey {
                path: place.chain([key.clone()]).collect(),
                valid: vec![name],
                list: false,
            });
        }
    }
    found
}

/// The name in `valid` that `key` is most likely a misspelling of: several when
/// they are equally near. Of `host` and `hosts`, a `list` means the plural.
fn nearest<'a>(key: &str, valid: &[&'a str], list: bool) -> Vec<&'a str> {
    let normal = |s: &str| s.to_lowercase().replace('-', "_");
    let key = normal(key);
    let near: Vec<(usize, &str)> = valid
        .iter()
        .map(|name| (distance(&key, &normal(name)), *name))
        .filter(|(d, name)| *d <= key.len().max(name.len()).div_ceil(3))
        .collect();
    let best = near.iter().map(|(d, _)| *d).min();
    let mut names: Vec<&str> = near
        .iter()
        .filter(|(d, _)| Some(*d) == best)
        .map(|(_, name)| *name)
        .collect();
    if list && names.iter().any(|name| name.ends_with('s')) {
        names.retain(|name| name.ends_with('s'));
    }
    names
}

/// How many insertions, deletions, replacements and swaps of neighbours turn
/// `a` into `b`.
pub fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut table = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in table.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in table[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let replace = table[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = replace.min(table[i - 1][j] + 1).min(table[i][j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(table[i - 2][j - 2] + 1);
            }
            table[i][j] = best;
        }
    }
    table[a.len()][b.len()]
}

// ---- errors ----

#[derive(Debug)]
enum Kind {
    Type {
        got: String,
        expected: String,
    },
    Value {
        got: String,
        expected: String,
    },
    Variant {
        got: String,
        valid: &'static [&'static str],
    },
    UnknownField {
        field: String,
        valid: &'static [&'static str],
    },
    Missing(&'static str),
    /// A text field whose variable is set to nothing.
    Empty,
    Custom(String),
}

#[derive(Debug)]
struct DecodeError {
    kind: Kind,
    /// Set by the innermost value that was being read.
    path: Option<KeyPath>,
}

impl From<Kind> for DecodeError {
    fn from(kind: Kind) -> Self {
        Self { kind, path: None }
    }
}

impl DecodeError {
    fn at(mut self, path: &[String]) -> Self {
        self.path.get_or_insert_with(|| path.to_vec());
        self
    }

    const fn is_type(&self) -> bool {
        matches!(self.kind, Kind::Type { .. })
    }

    /// The message, with the value left out when it came from a variable or is
    /// named like a secret.
    fn describe(&self, sources: &Sources) -> String {
        let path = self.path.clone().unwrap_or_default();
        let from_variable = sources.touches(&path);
        // A secret under a key of another type: `max_age: sk_live_..`.
        let masked = |got: &str| {
            crate::credentials::mask_generated(&crate::credentials::mask_passwords(got))
        };
        let hide = from_variable || path.iter().any(|key| crate::credentials::secret_key(key));
        // `integer `12`` without the value: `integer`.
        let shown = |got: &str| {
            if hide {
                got.split(['`', '"'])
                    .next()
                    .unwrap_or_default()
                    .trim_end()
                    .to_string()
            } else {
                masked(got)
            }
        };
        let mut message = match &self.kind {
            Kind::Type { got, expected } => {
                // A text where a section belongs is often an address with its password.
                let got = if got.starts_with("string") && !is_scalar(expected) {
                    "string"
                } else {
                    got
                };
                let mut text = format!("invalid type: {}, expected {expected}", shown(got));
                if expected.contains("string") && !from_variable {
                    text.push_str(" (put quotes around the value)");
                }
                text
            }
            Kind::Value { got, expected } => {
                format!("invalid value: {}, expected {expected}", shown(got))
            }
            Kind::Variant { got, valid } => {
                let valid = valid
                    .iter()
                    .map(|name| format!("`{name}`"))
                    .collect::<Vec<_>>()
                    .join(", ");
                if hide {
                    format!("unknown variant, expected one of {valid}")
                } else {
                    let feature = feature_for(&path, got)
                        .map(|f| format!(" (`{got}` needs the `{f}` feature of `loco-rs`)"))
                        .unwrap_or_default();
                    format!(
                        "unknown variant `{}`, expected one of {valid}{feature}",
                        masked(got)
                    )
                }
            }
            Kind::UnknownField { field, .. } => format!("unknown key `{field}`"),
            Kind::Missing(field) => format!("missing field `{field}`"),
            Kind::Empty => "a value is needed".to_string(),
            Kind::Custom(message) if from_variable => sources.redact(message),
            Kind::Custom(_) if hide => "invalid value".to_string(),
            Kind::Custom(message) => masked(message),
        };
        if from_variable && !matches!(self.kind, Kind::Missing(_)) {
            let names = sources
                .variables(&path)
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let verb = if matches!(self.kind, Kind::Empty) {
                "is empty"
            } else {
                "is not shown"
            };
            message = format!("{message}; the value of {names} {verb}");
        }
        if path.is_empty() {
            message
        } else {
            format!("{}: {message}", dotted(&path))
        }
    }
}

/// Whether serde's `expected` names a plain value, not a section or a list.
fn is_scalar(expected: &str) -> bool {
    let number = expected
        .strip_prefix(['i', 'u', 'f'])
        .is_some_and(|size| size == "size" || size.parse::<u8>().is_ok());
    number || ["a boolean", "a string", "a borrowed string", "a character"].contains(&expected)
}

/// The cargo feature that adds the variant `name` at `path`, when this build
/// does not have it.
fn feature_for(path: &[String], name: &str) -> Option<&'static str> {
    let section = path.first()?.as_str();
    match (section, name) {
        ("cache", "Redis") => Some("redis"),
        ("storage", "Aws") => Some("storage-s3"),
        ("storage", "Gcp") => Some("storage-gcs"),
        ("storage", "Azure") => Some("storage-azure"),
        ("queue", "Postgres") => Some("postgres"),
        ("queue", "Sqlite") => Some("sqlite"),
        ("cache", "Database") => Some("sqlite` or `postgres"),
        _ => None,
    }
}

impl Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.describe(&Sources::default()))
    }
}

impl std::error::Error for DecodeError {}

impl de::Error for DecodeError {
    fn custom<T: Display>(msg: T) -> Self {
        Kind::Custom(msg.to_string()).into()
    }

    fn invalid_type(unexp: Unexpected<'_>, exp: &dyn de::Expected) -> Self {
        Kind::Type {
            got: unexp.to_string(),
            expected: exp.to_string(),
        }
        .into()
    }

    fn invalid_value(unexp: Unexpected<'_>, exp: &dyn de::Expected) -> Self {
        Kind::Value {
            got: unexp.to_string(),
            expected: exp.to_string(),
        }
        .into()
    }

    fn unknown_variant(variant: &str, expected: &'static [&'static str]) -> Self {
        Kind::Variant {
            got: variant.to_string(),
            valid: expected,
        }
        .into()
    }

    fn unknown_field(field: &str, expected: &'static [&'static str]) -> Self {
        Kind::UnknownField {
            field: field.to_string(),
            valid: expected,
        }
        .into()
    }

    fn missing_field(field: &'static str) -> Self {
        Kind::Missing(field).into()
    }
}

// ---- deserializer ----

struct Context<'a> {
    sources: &'a Sources,
    as_text: BTreeSet<KeyPath>,
    unknown: RefCell<Vec<UnknownKey>>,
}

/// A value, where it is, and what to do with it.
#[derive(Clone)]
struct Node<'a> {
    value: &'a Value,
    path: KeyPath,
    ctx: &'a Context<'a>,
}

fn untag(value: &Value) -> &Value {
    let mut value = value;
    while let Value::Tagged(tagged) = value {
        value = &tagged.value;
    }
    value
}

fn unexpected(value: &Value) -> Unexpected<'_> {
    match value {
        Value::Null => Unexpected::Unit,
        Value::Bool(b) => Unexpected::Bool(*b),
        Value::Number(n) => n
            .as_u64()
            .map(Unexpected::Unsigned)
            .or_else(|| n.as_i64().map(Unexpected::Signed))
            .unwrap_or_else(|| Unexpected::Float(n.as_f64().unwrap_or_default())),
        Value::String(s) => Unexpected::Str(s),
        Value::Sequence(_) => Unexpected::Seq,
        Value::Mapping(_) => Unexpected::Map,
        Value::Tagged(_) => Unexpected::Enum,
    }
}

impl<'a> Node<'a> {
    fn child(&self, key: String, value: &'a Value) -> Self {
        let mut path = self.path.clone();
        path.push(key);
        Self {
            value,
            path,
            ctx: self.ctx,
        }
    }

    /// The variable's text, when this value must be read as text whatever the
    /// field asks for.
    fn forced_text(&self) -> Option<&'a str> {
        // `password: #abc`, a comment to YAML, would silently be no password.
        let comment = self.value.is_null() && self.ctx.sources.any_comment();
        let forced = self.ctx.as_text.contains(&self.path);
        // Asked last: it renders the files again.
        if !comment && !forced {
            return None;
        }
        let text = self.ctx.sources.text(&self.path)?;
        (forced || is_comment(text)).then_some(text)
    }

    fn invalid(&self, exp: &dyn de::Expected) -> DecodeError {
        de::Error::invalid_type(unexpected(untag(self.value)), exp)
    }

    /// Reads the value as text: a string, or whatever its variable holds.
    fn text(&self, exp: &dyn de::Expected) -> Result<&'a str, DecodeError> {
        if let Value::String(s) = untag(self.value) {
            return Ok(s);
        }
        match self.ctx.sources.text(&self.path) {
            Some("") => Err(DecodeError::from(Kind::Empty)),
            Some(text) => Ok(text),
            None => Err(self.invalid(exp)),
        }
    }

    fn visit_map<'de, V: Visitor<'de>>(
        &self,
        visitor: V,
        fields: Option<&'static [&'static str]>,
    ) -> Result<V::Value, DecodeError> {
        match untag(self.value) {
            Value::Mapping(map) => {
                let mut entries = Vec::with_capacity(map.len());
                for (key, value) in map {
                    let known = |f: &'static [&'static str]| matches!(key, Value::String(k) if f.contains(&k.as_str()));
                    let node = self.child(key_text(key), value);
                    if let Some(valid) = fields.filter(|f| !known(f)) {
                        self.ctx.unknown.borrow_mut().push(UnknownKey {
                            path: node.path,
                            valid: valid.to_vec(),
                            list: matches!(untag(value), Value::Sequence(_)),
                        });
                    } else {
                        entries.push((key, node));
                    }
                }
                visitor.visit_map(Entries {
                    rest: entries.into_iter(),
                    value: None,
                    parent: self.clone(),
                })
            }
            Value::Null => visitor.visit_map(Entries {
                rest: Vec::new().into_iter(),
                value: None,
                parent: self.clone(),
            }),
            _ => Err(self.invalid(&visitor)),
        }
    }

    fn visit_seq<'de, V: Visitor<'de>>(&self, visitor: V) -> Result<V::Value, DecodeError> {
        let items: &[Value] = match untag(self.value) {
            Value::Sequence(items) => items,
            Value::Null => &[],
            _ => return Err(self.invalid(&visitor)),
        };
        visitor.visit_seq(Items {
            items: items.iter().enumerate(),
            parent: self.clone(),
        })
    }

    fn visit_number<'de, V: Visitor<'de>>(&self, visitor: V) -> Result<V::Value, DecodeError> {
        let Value::Number(n) = untag(self.value) else {
            return Err(self.invalid(&visitor));
        };
        if let Some(n) = n.as_u64() {
            visitor.visit_u64(n)
        } else if let Some(n) = n.as_i64() {
            visitor.visit_i64(n)
        } else {
            visitor.visit_f64(n.as_f64().unwrap_or_default())
        }
    }
}

/// Runs a visitor and puts this node's path on an error that has none.
macro_rules! located {
    ($self:ident, $body:expr) => {{
        let path = $self.path.clone();
        $body.map_err(|err: DecodeError| err.at(&path))
    }};
}

macro_rules! numbers {
    ($($method:ident)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
            located!(self, self.visit_number(visitor))
        }
    )*};
}

macro_rules! texts {
    ($($method:ident)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
            located!(self, self.text(&visitor).and_then(|s| visitor.visit_str(s)))
        }
    )*};
}

impl<'de> Deserializer<'de> for Node<'_> {
    type Error = DecodeError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        located!(
            self,
            match self.value {
                _ if self.forced_text().is_some() => {
                    visitor.visit_str(self.forced_text().unwrap_or_default())
                }
                Value::Null => visitor.visit_unit(),
                Value::Bool(b) => visitor.visit_bool(*b),
                Value::Number(_) => self.visit_number(visitor),
                Value::String(s) => visitor.visit_str(s),
                Value::Sequence(_) => self.visit_seq(visitor),
                Value::Mapping(_) => self.visit_map(visitor, None),
                Value::Tagged(_) => visitor.visit_enum(Variant(self)),
            }
        )
    }

    numbers! {
        deserialize_i8 deserialize_i16 deserialize_i32 deserialize_i64 deserialize_i128
        deserialize_u8 deserialize_u16 deserialize_u32 deserialize_u64 deserialize_u128
        deserialize_f32 deserialize_f64
    }

    texts! {
        deserialize_char deserialize_str deserialize_string deserialize_identifier
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        located!(
            self,
            match untag(self.value) {
                Value::Bool(b) => visitor.visit_bool(*b),
                _ => Err(self.invalid(&visitor)),
            }
        )
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        self.deserialize_any(visitor)
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        self.deserialize_any(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        located!(
            self,
            if self.value.is_null() && self.forced_text().is_none() {
                visitor.visit_none()
            } else {
                visitor.visit_some(self)
            }
        )
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        located!(
            self,
            match untag(self.value) {
                Value::Null => visitor.visit_unit(),
                _ => Err(self.invalid(&visitor)),
            }
        )
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        located!(self, visitor.visit_newtype_struct(self))
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        located!(self, self.visit_seq(visitor))
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        located!(self, self.visit_map(visitor, None))
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        located!(self, self.visit_map(visitor, Some(fields)))
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        located!(
            self,
            if matches!(self.value, Value::Tagged(_)) {
                visitor.visit_enum(Variant(self))
            } else {
                self.text(&visitor)
                    .and_then(|s| visitor.visit_enum(s.into_deserializer()))
            }
        )
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        visitor.visit_unit()
    }
}

struct Entries<'a> {
    rest: std::vec::IntoIter<(&'a Value, Node<'a>)>,
    value: Option<Node<'a>>,
    parent: Node<'a>,
}

impl<'de> MapAccess<'de> for Entries<'_> {
    type Error = DecodeError;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, DecodeError> {
        let Some((key, value)) = self.rest.next() else {
            return Ok(None);
        };
        self.value = Some(value);
        let key = Key(Node {
            value: key,
            ..self.parent.clone()
        });
        seed.deserialize(key).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> Result<V::Value, DecodeError> {
        let node = self
            .value
            .take()
            .ok_or_else(|| <DecodeError as de::Error>::custom("a value was read before its key"))?;
        seed.deserialize(node)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.rest.len())
    }
}

/// A mapping key. It has its parent's path, and is never read from a variable.
struct Key<'a>(Node<'a>);

impl<'de> Deserializer<'de> for Key<'_> {
    type Error = DecodeError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DecodeError> {
        let node = self.0;
        located!(
            node,
            match untag(node.value) {
                Value::Bool(b) => visitor.visit_bool(*b),
                Value::Number(_) => node.visit_number(visitor),
                Value::String(s) => visitor.visit_str(s),
                _ => Err(node.invalid(&visitor)),
            }
        )
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        let node = self.0;
        located!(
            node,
            match untag(node.value) {
                Value::String(s) => visitor.visit_enum(s.as_str().into_deserializer()),
                _ => Err(node.invalid(&visitor)),
            }
        )
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option
        unit unit_struct seq tuple tuple_struct map struct identifier ignored_any
    }
}

struct Items<'a> {
    items: std::iter::Enumerate<std::slice::Iter<'a, Value>>,
    parent: Node<'a>,
}

impl<'de> SeqAccess<'de> for Items<'_> {
    type Error = DecodeError;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, DecodeError> {
        self.items
            .next()
            .map(|(index, value)| seed.deserialize(self.parent.child(index.to_string(), value)))
            .transpose()
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len())
    }
}

/// `!Name value`
struct Variant<'a>(Node<'a>);

impl<'de, 'a> EnumAccess<'de> for Variant<'a> {
    type Error = DecodeError;
    type Variant = Node<'a>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, Node<'a>), DecodeError> {
        let Value::Tagged(tagged) = self.0.value else {
            return Err(de::Error::custom("expected a tagged value"));
        };
        let tag = tagged.tag.to_string();
        let name: StrDeserializer<'_, DecodeError> =
            tag.trim_start_matches('!').into_deserializer();
        let variant = seed.deserialize(name)?;
        Ok((
            variant,
            Node {
                value: &tagged.value,
                ..self.0
            },
        ))
    }
}

impl<'de> VariantAccess<'de> for Node<'_> {
    type Error = DecodeError;

    fn unit_variant(self) -> Result<(), DecodeError> {
        de::Deserialize::deserialize(self)
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(
        self,
        seed: T,
    ) -> Result<T::Value, DecodeError> {
        seed.deserialize(self)
    }

    fn tuple_variant<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        self.deserialize_seq(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DecodeError> {
        self.deserialize_struct("", fields, visitor)
    }
}
