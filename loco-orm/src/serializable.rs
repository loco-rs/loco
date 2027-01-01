//! `serializable_hash`: a typed view over a model's serde output (Rails `serializable_hash`,
//! `to_json(only:, except:, include:)`).
//!
//! A model has no `to_json` of its own: the app derives `serde::Serialize`. When a
//! response needs fewer columns, or the loaded relations pruned the way Rails' options do, wrap
//! the value in a [`Serializable`] and name columns and relations by their typed constants:
//!
//! ```no_run
//! # use loco_orm::prelude::*;
//! # use loco_orm::{Serializable, Spec};
//! # #[derive(serde::Serialize)]
//! # #[model(table_name = "authors")]
//! # #[has_many(posts: Post, foreign_key = author_id)]
//! # pub struct Author { pub id: Id<Author>, pub name: String }
//! # #[derive(serde::Serialize)]
//! # #[model(table_name = "posts")]
//! # pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
//! # async fn run<E: Executor>(db: &E) -> Result<()> {
//! let author = Author::query().includes(Author::posts).find(Id::new(1)).on(db).await?;
//! let body = Serializable::<_, Author>::of(&author)
//!     .only(Author::name)
//!     .include(Author::posts, Spec::new().only(Post::title))
//!     .to_json()?;
//! # let _ = body; Ok(())
//! # }
//! # fn main() {}
//! ```
//!
//! Rails semantics are kept: `only` beats `except`; an STI subtype's inheritance column is left
//! out unless asked for; an included relation is filtered by its own [`Spec`], never by the
//! parent's, and a relation that is loaded but not included is left out. The output keeps the key
//! order of the serde output (the columns, then one key per included relation), which
//! `serde_json::Value` cannot, so the text is filtered structurally.

use std::marker::PhantomData;
use std::sync::Arc;

/// `#[serde(serialize_with = "loco_orm::serializable::timestamp")]`: a `Timestamp` the way Rails'
/// `as_json` writes a time, ISO 8601 UTC with three fraction digits (`2026-03-01T12:00:00.000Z`,
/// `ActiveSupport::JSON::Encoding.time_precision`).
pub fn timestamp<S: serde::Serializer>(
    value: &crate::types::Timestamp,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

/// `#[serde(serialize_with = "loco_orm::serializable::decimal_opt")]`: a decimal the way Rails'
/// `as_json` writes a `BigDecimal`, a string without trailing zeros but with at least one fraction
/// digit (`12.50` is `"12.5"`, `100.00` is `"100.0"`).
pub fn decimal<S: serde::Serializer>(
    value: &crate::types::Decimal,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    let mut text = value.normalize().to_string();
    if !text.contains('.') {
        text.push_str(".0");
    }
    serializer.serialize_str(&text)
}

/// [`decimal`] for an optional column (`None` is `null`).
pub fn decimal_opt<S: serde::Serializer>(
    value: &Option<crate::types::Decimal>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    match value {
        Some(d) => decimal(d, serializer),
        None => serializer.serialize_none(),
    }
}

/// [`timestamp`] for an optional column (`None` is `null`).
pub fn timestamp_opt<S: serde::Serializer>(
    value: &Option<crate::types::Timestamp>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    match value {
        Some(t) => timestamp(t, serializer),
        None => serializer.serialize_none(),
    }
}

use serde::Serialize;

use crate::error::{Error, Result};
use crate::load::Relation;
use crate::model::{Column, Model};

/// The options of one level: which columns stay, and what each included relation keeps.
#[derive(Debug, Clone)]
pub struct Spec<M: Model> {
    no_columns: bool,
    only: Vec<&'static str>,
    except: Vec<&'static str>,
    include: Vec<(&'static str, Spec2)>,
    methods: Vec<(String, MethodFn)>,
    _model: PhantomData<fn() -> M>,
}

/// A `methods:` entry of a nested level: reads the level's unfiltered object back into its model
/// and answers the JSON text of the computed value.
#[derive(Clone)]
struct MethodFn(Arc<dyn Fn(&str) -> Option<String> + Send + Sync>);

impl std::fmt::Debug for MethodFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MethodFn")
    }
}

/// A [`Spec`] without its model, the form a nested level is stored in.
#[derive(Debug, Clone, Default)]
struct Spec2 {
    no_columns: bool,
    only: Vec<&'static str>,
    except: Vec<&'static str>,
    include: Vec<(&'static str, Self)>,
    methods: Vec<(String, MethodFn)>,
    /// The inheritance column of the level's model, left out by default.
    hidden: Option<&'static str>,
    /// The names of the model's relations. A loaded one is written only when it is included.
    relations: Vec<&'static str>,
    /// The model's columns in table order: the key order of the object (Rails `attribute_names`).
    columns: Vec<&'static str>,
}

impl<M: Model> Default for Spec<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Model> Spec<M> {
    /// Every column, no relation.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            no_columns: false,
            only: Vec::new(),
            except: Vec::new(),
            include: Vec::new(),
            methods: Vec::new(),
            _model: PhantomData,
        }
    }

    /// A computed key on this level (Rails `include: { rel: { methods: [:name] } }`): `compute`
    /// runs on each record of the level, which is read back from its serialized object (so the
    /// model needs `serde::Deserialize` as well as `Serialize`), and its serialized result is
    /// written under `name`, after the columns and before the included relations. `only` and
    /// `except` do not filter it.
    #[must_use]
    pub fn method<V: Serialize>(
        mut self,
        name: &str,
        compute: impl Fn(&M) -> V + Send + Sync + 'static,
    ) -> Self
    where
        M: serde::de::DeserializeOwned,
    {
        self.methods.push((
            format!("\"{name}\""),
            MethodFn(Arc::new(move |text| {
                let record: M = serde_json::from_str(text).ok()?;
                serde_json::to_string(&compute(&record)).ok()
            })),
        ));
        self
    }

    /// Keep this column (`only: [..]`; call once per column). Beats `except`.
    #[must_use]
    pub fn only<C: Column<Model = M>>(mut self, _column: C) -> Self {
        self.only.push(C::NAME);
        self
    }

    /// Keep no column at all (`only: []`): the computed keys and the included relations are what is
    /// left. A column named by `only` is still kept.
    #[must_use]
    pub const fn no_columns(mut self) -> Self {
        self.no_columns = true;
        self
    }

    /// Leave this column out (`except: [..]`).
    #[must_use]
    pub fn except<C: Column<Model = M>>(mut self, _column: C) -> Self {
        self.except.push(C::NAME);
        self
    }

    /// Include a loaded relation, filtered by its own spec (`include: { rel: { only: .. } }`).
    #[must_use]
    pub fn include<R: Relation<Source = M>>(mut self, _relation: R, spec: Spec<R::Target>) -> Self {
        self.include.push((R::NAME, spec.erase()));
        self
    }

    fn erase(self) -> Spec2 {
        Spec2 {
            no_columns: self.no_columns,
            only: self.only,
            except: self.except,
            include: self.include,
            methods: self.methods,
            hidden: M::__sti_default().map(|(column, _)| column),
            relations: M::__relation_infos().iter().map(|r| r.name).collect(),
            columns: M::COLUMNS.iter().map(|c| c.name).collect(),
        }
    }
}

/// `model_name.element`: the underscored class name without its module.
fn element_name(name: &str) -> String {
    let base = name.rsplit("::").next().unwrap_or(name);
    let mut out = String::with_capacity(base.len() + 4);
    for (i, c) in base.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A model (or a model loaded with its relations) rendered with [`Spec`] options.
#[derive(Debug)]
pub struct Serializable<'a, T, M: Model> {
    value: &'a T,
    spec: Spec<M>,
    root: Option<&'a str>,
    /// `include_root_in_json`: the root is the model's `model_name.element`.
    include_root: bool,
    /// `methods:` results, written after the columns and before the included relations.
    methods: Vec<(String, Node)>,
}

#[allow(clippy::mismatching_type_param_order, reason = "same model both ways")]
impl<'a, M: Model + Serialize> Serializable<'a, M, M> {
    /// Wrap a model; every column, no relation.
    #[must_use]
    pub const fn new(value: &'a M) -> Self {
        Self::of(value)
    }
}

impl<'a, T: Serialize, M: Model> Serializable<'a, T, M> {
    /// Wrap a value loaded with its relations (`Author::find(1).includes(Author::posts)`), or a model,
    /// of the model `M`. Name `M` with `Serializable::<_, M>::of(..)`.
    #[must_use]
    pub const fn of(value: &'a T) -> Self {
        Self {
            value,
            spec: Spec::new(),
            root: None,
            include_root: false,
            methods: Vec::new(),
        }
    }

    /// Keep this column (`only`).
    #[must_use]
    pub fn only<C: Column<Model = M>>(mut self, column: C) -> Self {
        self.spec = self.spec.only(column);
        self
    }

    /// Keep no column at all (`only: []`), see [`Spec::no_columns`].
    #[must_use]
    pub fn no_columns(mut self) -> Self {
        self.spec = self.spec.no_columns();
        self
    }

    /// Leave this column out (`except`).
    #[must_use]
    pub fn except<C: Column<Model = M>>(mut self, column: C) -> Self {
        self.spec = self.spec.except(column);
        self
    }

    /// Include a loaded relation with its own spec.
    #[must_use]
    pub fn include<R: Relation<Source = M>>(mut self, relation: R, spec: Spec<R::Target>) -> Self {
        self.spec = self.spec.include(relation, spec);
        self
    }

    /// A computed key on the top level of a value loaded with relations (Rails
    /// `to_json(include: :posts, methods: [:name])`): the model is read back from its serialized object, so it needs
    /// `serde::Deserialize` as well as `Serialize`. `only` and `except` do not filter it.
    #[must_use]
    pub fn computed<V: Serialize>(
        mut self,
        name: &str,
        compute: impl Fn(&M) -> V + Send + Sync + 'static,
    ) -> Self
    where
        M: serde::de::DeserializeOwned,
    {
        self.spec = self.spec.method(name, compute);
        self
    }

    /// Wrap the object under a root key, `{"author": {..}}` (Rails `include_root_in_json`, whose
    /// key is the underscored class name; the app names it, as a model's Rust name may differ).
    #[must_use]
    pub const fn root(mut self, name: &'a str) -> Self {
        self.root = Some(name);
        self
    }

    /// Rails `ActiveRecord::Base.include_root_in_json = true`: the root key is the model's
    /// `model_name.element`, its underscored name without the module (`Admin::NamespacedContact`
    /// is `namespaced_contact`).
    #[must_use]
    pub const fn include_root(mut self) -> Self {
        self.include_root = true;
        self
    }

    /// The attributes, computed keys and included relations left by the options, under their names
    /// and in Rails' order, without the root (Rails `serializable_hash`).
    ///
    /// # Errors
    /// [`Error::Configuration`] when the value cannot be serialized to JSON.
    pub fn serializable_hash(&self) -> Result<serde_json::Map<String, serde_json::Value>> {
        let Node::Object(entries) = self.node()? else {
            return Err(bad_json::<M>());
        };
        entries
            .into_iter()
            .map(|(key, node)| {
                let key = serde_json::from_str(&key).map_err(decode_error::<M>)?;
                Ok((key, node.value().map_err(decode_error::<M>)?))
            })
            .collect()
    }

    /// What [`to_json`](Self::to_json) writes, as a value, under the root when there is one (Rails
    /// `as_json`).
    ///
    /// # Errors
    /// [`Error::Configuration`] when the value cannot be serialized to JSON.
    pub fn as_json(&self) -> Result<serde_json::Value> {
        serde_json::from_str(&self.to_json()?).map_err(decode_error::<M>)
    }

    /// The object without its root, filtered by the options.
    fn node(&self) -> Result<Node> {
        let text = serde_json::to_string(self.value).map_err(decode_error::<M>)?;
        let mut node = parse(&text).ok_or_else(|| bad_json::<M>())?;
        filter(&mut node, &self.spec.clone().erase());
        self.insert_methods(&mut node);
        Ok(node)
    }

    /// The root key, when there is one.
    fn root_name(&self) -> Option<std::borrow::Cow<'a, str>> {
        self.root
            .map(Into::into)
            .or_else(|| self.include_root.then(|| element_name(M::NAME).into()))
    }

    /// The JSON text: the columns left by the options, then the `method` values, then one key
    /// per included relation.
    ///
    /// # Errors
    /// [`Error::Configuration`] when the value cannot be serialized to JSON (a serde error,
    /// such as a map with non-string keys).
    pub fn to_json(&self) -> Result<String> {
        let node = self.node()?;
        let mut out = String::new();
        if let Some(name) = self.root_name() {
            out.push('{');
            out.push_str(&serde_json::to_string(&name).map_err(decode_error::<M>)?);
            out.push(':');
            node.write(&mut out);
            out.push('}');
        } else {
            node.write(&mut out);
        }
        Ok(out)
    }
}

/// The options apply wherever the wrapper is written, so a hand-written `Serialize` can hand a
/// filtered view of itself on (Rails overriding `as_json` and calling `super` with options).
impl<T: Serialize, M: Model> Serialize for Serializable<'_, T, M> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::{Error as _, SerializeMap};
        let node = self.node().map_err(S::Error::custom)?;
        if let Some(name) = self.root_name() {
            let mut map = serializer.serialize_map(Some(1))?;
            map.serialize_entry(&name, &node)?;
            return map.end();
        }
        node.serialize(serializer)
    }
}

/// The record a JSON object describes (Rails `Contact.new.from_json(json, include_root)`). With
/// `include_root` the object is the first value of the outer one, whatever its key. An `Option`
/// field the text does not name is `None`.
///
/// # Errors
/// [`Error::Decode`] when the text is not JSON, not an object, or does not fit the model.
pub fn from_json<M: Model + serde::de::DeserializeOwned>(
    text: &str,
    include_root: bool,
) -> Result<M> {
    let refuse = |why: String| Error::Decode {
        model: M::NAME,
        column: String::new(),
        message: format!("could not be read from JSON: {why}"),
    };
    let decode = |e: serde_json::Error| refuse(e.to_string());
    if !include_root {
        return serde_json::from_str(text).map_err(decode);
    }
    // The record's own text is kept as written, so a number loses no digits.
    let record = match parse(text) {
        Some(Node::Object(mut entries)) if !entries.is_empty() => entries.swap_remove(0).1,
        _ => {
            return Err(refuse("expected an object with a root key".into()));
        }
    };
    let mut inner = String::new();
    record.write(&mut inner);
    serde_json::from_str(&inner).map_err(decode)
}

/// A list of models rendered with one spec (`ActiveSupport::JSON.encode(authors, only: ..)`);
/// `root` wraps each element under that key.
///
/// # Errors
/// [`Error::Configuration`] when an element cannot be serialized to JSON.
pub fn to_json_list<T: Serialize, M: Model>(
    values: &[T],
    spec: &Spec<M>,
    root: Option<&str>,
) -> Result<String> {
    let mut out = String::from("[");
    for (i, value) in values.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let mut one = Serializable::<T, M>::of(value).with_spec(spec.clone());
        one.root = root;
        out.push_str(&one.to_json()?);
    }
    out.push(']');
    Ok(out)
}

#[allow(clippy::mismatching_type_param_order, reason = "same model both ways")]
impl<M: Model + Serialize> Serializable<'_, M, M> {
    /// Add a computed key (Rails `methods: [:name]`): `compute` runs on the model now and its
    /// serialized result is written under `name`, after the columns and before the included
    /// relations. `only` and `except` do not filter it, as in Rails. Not available on a value
    /// loaded with relations (the model is not reachable from it) and not on a list.
    ///
    /// # Errors
    /// [`Error::Configuration`] when the result cannot be serialized to JSON.
    pub fn method<V: Serialize>(
        mut self,
        name: &str,
        compute: impl FnOnce(&M) -> V,
    ) -> Result<Self> {
        let text = serde_json::to_string(&compute(self.value)).map_err(decode_error::<M>)?;
        let node = parse(&text).ok_or_else(|| bad_json::<M>())?;
        self.methods.push((format!("\"{name}\""), node));
        Ok(self)
    }
}

impl<T: Serialize, M: Model> Serializable<'_, T, M> {
    fn insert_methods(&self, node: &mut Node) {
        let Node::Object(entries) = node else { return };
        let spec = self.spec.clone().erase();
        let at = entries
            .iter()
            .position(|(key, _)| {
                spec.include
                    .iter()
                    .any(|(rel, _)| *rel == key.trim_matches('"'))
            })
            .unwrap_or(entries.len());
        for (offset, (key, value)) in self.methods.iter().enumerate() {
            entries.insert(at + offset, (key.clone(), value.clone()));
        }
    }

    fn with_spec(mut self, spec: Spec<M>) -> Self {
        self.spec = spec;
        self
    }
}

// `map_err` hands the error over by value.
#[allow(clippy::needless_pass_by_value)]
fn decode_error<M: Model>(e: serde_json::Error) -> Error {
    Error::Configuration(format!("{} could not be serialized: {e}", M::NAME))
}

fn bad_json<M: Model>() -> Error {
    Error::Configuration(format!(
        "{} serialized to something that is not JSON",
        M::NAME
    ))
}

/// A JSON value with its object keys in the order they were written.
#[derive(Clone, Debug)]
enum Node {
    Object(Vec<(String, Self)>),
    Array(Vec<Self>),
    /// A string, number, `true`, `false` or `null`, kept as its text.
    Scalar(String),
}

impl Serialize for Node {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::Error as _;
        match self {
            Self::Object(entries) => {
                let mut fields = Vec::with_capacity(entries.len());
                for (key, value) in entries {
                    let key: String = serde_json::from_str(key).map_err(S::Error::custom)?;
                    fields.push((key, value));
                }
                serializer.collect_map(fields)
            }
            Self::Array(items) => serializer.collect_seq(items),
            Self::Scalar(_) => self
                .value()
                .map_err(S::Error::custom)?
                .serialize(serializer),
        }
    }
}

impl Node {
    fn value(&self) -> serde_json::Result<serde_json::Value> {
        let mut text = String::new();
        self.write(&mut text);
        serde_json::from_str(&text)
    }

    fn write(&self, out: &mut String) {
        match self {
            Self::Scalar(s) => out.push_str(s),
            Self::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Self::Object(entries) => {
                out.push('{');
                for (i, (key, value)) in entries.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(key);
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

/// Apply one level's options to a node: an object is filtered, an array is filtered row by row.
/// A key's text is quoted (`"name"`), as serde wrote it.
fn filter(node: &mut Node, spec: &Spec2) {
    match node {
        Node::Array(items) => {
            for item in items {
                filter(item, spec);
            }
        }
        Node::Object(entries) => {
            let computed: Vec<(String, Node)> = if spec.methods.is_empty() {
                Vec::new()
            } else {
                let mut text = String::new();
                Node::Object(entries.clone()).write(&mut text);
                spec.methods
                    .iter()
                    .filter_map(|(name, f)| Some((name.clone(), parse(&(f.0)(&text)?)?)))
                    .collect()
            };
            let columns_kept = |key: &str| {
                let name = key.trim_matches('"');
                if spec.only.is_empty() {
                    !spec.no_columns
                        && !spec.except.contains(&name)
                        && spec.hidden != Some(name)
                        && (!spec.relations.contains(&name) || spec.columns.contains(&name))
                } else {
                    spec.only.contains(&name)
                }
            };
            entries.retain(|(key, _)| {
                let unquoted = key.trim_matches('"');
                spec.include.iter().any(|(rel, _)| *rel == unquoted) || columns_kept(key)
            });
            for (key, value) in entries.iter_mut() {
                let unquoted = key.trim_matches('"');
                if let Some((_, nested)) = spec.include.iter().find(|(rel, _)| *rel == unquoted) {
                    filter(value, nested);
                }
            }
            // `serializable_add_includes` skips an association that reads `nil` (activemodel
            // serialization.rb:194): an included relation with no record has no key at all.
            // An empty collection is not nil and stays `[]`.
            entries.retain(|(key, value)| {
                let unquoted = key.trim_matches('"');
                let included = spec.include.iter().any(|(rel, _)| *rel == unquoted);
                !(included && matches!(value, Node::Scalar(s) if s == "null"))
            });
            // Rails lists the keys in `only` order when `only` is given, else in the table's column
            // order (`attribute_names`), whatever order the struct declares its fields in. An
            // included relation keeps its place after the columns.
            let rank = |key: &str| -> usize {
                let name = key.trim_matches('"');
                // Included relations come last, in the order `include:` named them.
                if let Some(at) = spec.include.iter().position(|(rel, _)| *rel == name) {
                    return usize::MAX / 2 + at;
                }
                let order: &[&str] = if spec.only.is_empty() {
                    &spec.columns
                } else {
                    &spec.only
                };
                order
                    .iter()
                    .position(|c| *c == name)
                    .unwrap_or(usize::MAX / 4)
            };
            entries.sort_by_key(|(key, _)| rank(key));
            insert_at_includes(entries, &spec.include, computed);
        }
        Node::Scalar(_) => {}
    }
}

/// Write computed keys after the columns and before the first included relation.
fn insert_at_includes(
    entries: &mut Vec<(String, Node)>,
    include: &[(&'static str, Spec2)],
    computed: Vec<(String, Node)>,
) {
    let at = entries
        .iter()
        .position(|(key, _)| include.iter().any(|(rel, _)| *rel == key.trim_matches('"')))
        .unwrap_or(entries.len());
    for (offset, item) in computed.into_iter().enumerate() {
        entries.insert(at + offset, item);
    }
}

fn parse(text: &str) -> Option<Node> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let node = parse_value(bytes, &mut at)?;
    (at == bytes.len()).then_some(node)
}

const fn skip_ws(b: &[u8], at: &mut usize) {
    while *at < b.len() && b[*at].is_ascii_whitespace() {
        *at += 1;
    }
}

fn parse_value(b: &[u8], at: &mut usize) -> Option<Node> {
    skip_ws(b, at);
    match *b.get(*at)? {
        b'{' => {
            *at += 1;
            let mut entries = Vec::new();
            skip_ws(b, at);
            if b.get(*at) == Some(&b'}') {
                *at += 1;
                return Some(Node::Object(entries));
            }
            loop {
                skip_ws(b, at);
                let key = scan_string(b, at)?;
                skip_ws(b, at);
                if b.get(*at) != Some(&b':') {
                    return None;
                }
                *at += 1;
                let value = parse_value(b, at)?;
                entries.push((key, value));
                skip_ws(b, at);
                match b.get(*at)? {
                    b',' => *at += 1,
                    b'}' => {
                        *at += 1;
                        return Some(Node::Object(entries));
                    }
                    _ => return None,
                }
            }
        }
        b'[' => {
            *at += 1;
            let mut items = Vec::new();
            skip_ws(b, at);
            if b.get(*at) == Some(&b']') {
                *at += 1;
                return Some(Node::Array(items));
            }
            loop {
                items.push(parse_value(b, at)?);
                skip_ws(b, at);
                match b.get(*at)? {
                    b',' => *at += 1,
                    b']' => {
                        *at += 1;
                        return Some(Node::Array(items));
                    }
                    _ => return None,
                }
            }
        }
        b'"' => scan_string(b, at).map(Node::Scalar),
        _ => {
            let start = *at;
            while *at < b.len()
                && !matches!(b[*at], b',' | b'}' | b']')
                && !b[*at].is_ascii_whitespace()
            {
                *at += 1;
            }
            (*at > start)
                .then(|| Node::Scalar(String::from_utf8_lossy(&b[start..*at]).into_owned()))
        }
    }
}

/// A JSON string, quotes and escapes included, as written.
fn scan_string(b: &[u8], at: &mut usize) -> Option<String> {
    if b.get(*at) != Some(&b'"') {
        return None;
    }
    let start = *at;
    *at += 1;
    while let Some(&c) = b.get(*at) {
        match c {
            b'\\' => *at += 2,
            b'"' => {
                *at += 1;
                return Some(String::from_utf8_lossy(&b[start..*at]).into_owned());
            }
            _ => *at += 1,
        }
    }
    None
}

/// How a loaded record serializes: the record's own fields, then one field per loaded
/// relation under its name. Generic over the model, so a `#[model]` only adds the impls for
/// its own relation heads.
pub(crate) mod ser {
    use serde::ser::SerializeMap;
    use serde::{Serialize, Serializer};

    use crate::load::{
        CountName, Include, JoinedNested, Load, LoadSet, LooseMark, Relation, Seeded, StrictMark,
        WithCount,
    };
    use crate::model::Model;

    /// One loaded thing as a field of the serialized record (a relation by its name); a value an
    /// `inverse_of` seeded is not written.
    #[doc(hidden)]
    pub trait SerHead<M: Model>: Load<M> {
        #[doc(hidden)]
        fn __ser<S: SerializeMap>(
            value: &<Self as Load<M>>::Value,
            map: &mut S,
        ) -> Result<(), S::Error>;
    }

    impl<M: Model, I: Relation<Source = M>> SerHead<M> for Seeded<I> {
        fn __ser<S: SerializeMap>(_: &<Self as Load<M>>::Value, _: &mut S) -> Result<(), S::Error> {
            Ok(())
        }
    }

    /// A relation is a field named after it.
    impl<R: Relation, N: LoadSet<R::Target>> SerHead<R::Source> for Include<R, N>
    where
        <Self as Load<R::Source>>::Value: Serialize,
    {
        #[inline]
        fn __ser<S: SerializeMap>(
            value: &<Self as Load<R::Source>>::Value,
            map: &mut S,
        ) -> Result<(), S::Error> {
            map.serialize_entry(R::NAME, value)
        }
    }

    /// A count is a field named by its alias, or `<relation>_count` unless a column of that name
    /// is there already.
    impl<R: Relation, A: CountName> SerHead<R::Source> for WithCount<R, A> {
        #[inline]
        fn __ser<S: SerializeMap>(value: &i64, map: &mut S) -> Result<(), S::Error> {
            match A::key(R::COUNT_KEY) {
                Some(key) => map.serialize_entry(key, value),
                None => Ok(()),
            }
        }
    }

    /// A relation joined into a parent's `eager_load` is written like an include of it.
    impl<M: Model, I: SerHead<M>> SerHead<M> for JoinedNested<I>
    where
        Self: Load<M, Value = <I as Load<M>>::Value>,
    {
        fn __ser<S: SerializeMap>(
            value: &<Self as Load<M>>::Value,
            map: &mut S,
        ) -> Result<(), S::Error> {
            <I as SerHead<M>>::__ser(value, map)
        }
    }

    impl<M: Model> SerHead<M> for StrictMark {
        fn __ser<S: SerializeMap>(
            (): &<Self as Load<M>>::Value,
            _: &mut S,
        ) -> Result<(), S::Error> {
            Ok(())
        }
    }

    impl<M: Model> SerHead<M> for LooseMark {
        fn __ser<S: SerializeMap>(
            (): &<Self as Load<M>>::Value,
            _: &mut S,
        ) -> Result<(), S::Error> {
            Ok(())
        }
    }

    /// Every loaded thing of a load list, as fields.
    #[doc(hidden)]
    pub trait SerSet<M: Model>: LoadSet<M> {
        #[doc(hidden)]
        fn __ser<S: SerializeMap>(
            values: &<Self as LoadSet<M>>::Values,
            map: &mut S,
        ) -> Result<(), S::Error>;
    }

    impl<M: Model> SerSet<M> for () {
        fn __ser<S: SerializeMap>((): &(), _: &mut S) -> Result<(), S::Error> {
            Ok(())
        }
    }

    impl<M: Model, H: SerHead<M>, T: SerSet<M>> SerSet<M> for (H, T) {
        fn __ser<S: SerializeMap>(
            values: &<Self as LoadSet<M>>::Values,
            map: &mut S,
        ) -> Result<(), S::Error> {
            <H as SerHead<M>>::__ser(&values.0, map)?;
            <T as SerSet<M>>::__ser(&values.1, map)
        }
    }

    struct Relations<'a, M: Model, L: SerSet<M>>(&'a <L as LoadSet<M>>::Values);

    impl<M: Model, L: SerSet<M>> Serialize for Relations<'_, M, L> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let mut map = serializer.serialize_map(None)?;
            <L as SerSet<M>>::__ser(self.0, &mut map)?;
            map.end()
        }
    }

    #[derive(Serialize)]
    struct Flat<'a, M, R> {
        #[serde(flatten)]
        model: &'a M,
        #[serde(flatten)]
        relations: R,
    }

    /// A load list whose record serializes with it: the record's fields, then one field per loaded
    /// relation by its name. Holds only when the record itself is `Serialize`.
    #[doc(hidden)]
    pub trait SerLoaded<M: Model>: LoadSet<M> {
        #[doc(hidden)]
        fn __serialize<S: Serializer>(
            model: &M,
            values: &<Self as LoadSet<M>>::Values,
            serializer: S,
        ) -> Result<S::Ok, S::Error>;
    }

    impl<M: Model + Serialize, L: SerSet<M>> SerLoaded<M> for L {
        fn __serialize<S: Serializer>(
            model: &M,
            values: &<Self as LoadSet<M>>::Values,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            Flat {
                model,
                relations: Relations::<M, L>(values),
            }
            .serialize(serializer)
        }
    }
}
