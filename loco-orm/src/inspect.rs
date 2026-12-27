//! Rails' `inspect` text of a record (`ActiveRecord::Core#inspect`, `attribute_for_inspect`):
//! `#<Topic id: 1, title: "The First Topic", last_read: "2004-04-15", important: nil>`.
//!
//! Values are written as Ruby writes them: `String#inspect` escapes, `nil`, `BigDecimal` as
//! `0.3415e2`, a time as `"2003-07-16 14:28:11.223300000 +0000"` (`to_fs(:inspect)`), a date as
//! `"2004-04-15"`. A string longer than 50 characters is cut to 50 and `...` (`format_for_inspect`);
//! a column a `filter_attributes` entry matches reads `[FILTERED]`.

use std::any::TypeId;
use std::fmt::Write as _;
use std::marker::PhantomData;
use std::sync::{Arc, RwLock};

use crate::error::Result;
use crate::exec::Executor;
use crate::facts::{facts, Facts};
use crate::filter::AttrFilter;
use crate::migrate::reflect::{DbColumn, Reflect};
use crate::model::{Column, Model};
use crate::types::{Bind, LogicalType};
use crate::write::dirty::ColumnRef;

/// The escape Ruby's `String#inspect` writes for a character that has a short one.
const fn simple_escape(c: char) -> Option<&'static str> {
    Some(match c {
        '"' => "\\\"",
        '\\' => "\\\\",
        '\n' => "\\n",
        '\t' => "\\t",
        '\r' => "\\r",
        '\u{1b}' => "\\e",
        '\u{7}' => "\\a",
        '\u{8}' => "\\b",
        '\u{c}' => "\\f",
        '\u{b}' => "\\v",
        _ => return None,
    })
}

/// Ruby's `String#inspect` of `text`.
#[must_use]
pub fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '#' if matches!(chars.peek(), Some('{' | '$' | '@')) => out.push_str("\\#"),
            '\u{7f}' => out.push_str("\\x7F"),
            c if simple_escape(c).is_some() => out.push_str(simple_escape(c).unwrap_or_default()),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Ruby's `Float#inspect`.
#[must_use]
pub fn float(v: f64) -> String {
    if v.is_nan() {
        return "NaN".to_owned();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let a = v.abs();
    if a == 0.0 || (1e-4..1e16).contains(&a) {
        let s = format!("{v}");
        return if s.contains('.') { s } else { format!("{s}.0") };
    }
    let s = format!("{v:e}");
    let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
    let mantissa = if mantissa.contains('.') {
        mantissa.to_owned()
    } else {
        format!("{mantissa}.0")
    };
    let exp: i32 = exp.parse().unwrap_or(0);
    format!(
        "{mantissa}e{}{:02}",
        if exp < 0 { '-' } else { '+' },
        exp.abs()
    )
}

/// Ruby's `BigDecimal#inspect` of a decimal written as text (`34.15` is `0.3415e2`).
#[must_use]
pub(crate) fn big_decimal(text: &str) -> String {
    let (neg, body) = text.strip_prefix('-').map_or((false, text), |b| (true, b));
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let digits: String = format!("{int}{frac}");
    let lead = digits.len() - digits.trim_start_matches('0').len();
    let significant = digits.trim_start_matches('0').trim_end_matches('0');
    if significant.is_empty() {
        return if neg { "-0.0" } else { "0.0" }.to_owned();
    }
    let exp = i64::try_from(int.len()).unwrap_or(0) - i64::try_from(lead).unwrap_or(0);
    format!("{}0.{significant}e{exp}", if neg { "-" } else { "" })
}

fn bytes(b: &[u8]) -> String {
    let mut out = String::from("\"");
    for &x in b {
        match x {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            b'\r' => out.push_str("\\r"),
            0x20..=0x7e => out.push(char::from(x)),
            _ => {
                let _ = write!(out, "\\x{x:02X}");
            }
        }
    }
    out.push('"');
    out
}

fn json(v: &serde_json::Value) -> String {
    use serde_json::Value;
    match v {
        Value::Null => "nil".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => string(s),
        Value::Array(a) => format!("[{}]", a.iter().map(json).collect::<Vec<_>>().join(", ")),
        Value::Object(o) if o.is_empty() => "{}".to_owned(),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{} => {}", string(k), json(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// A boolean or number as Ruby prints it.
fn number_literal(bind: &Bind) -> String {
    match bind {
        Bind::Bool(b) => b.to_string(),
        Bind::I16(n) => n.to_string(),
        Bind::I32(n) => n.to_string(),
        Bind::I64(n) => n.to_string(),
        Bind::F32(f) => float(f.to_string().parse().unwrap_or_else(|_| f64::from(*f))),
        Bind::F64(f) => float(*f),
        other => format!("{other:?}"),
    }
}

/// A date or time as the quoted `to_fs(:inspect)` text.
fn time_literal(bind: &Bind) -> String {
    match bind {
        Bind::Timestamp(t) => format!("\"{}\"", t.format("%Y-%m-%d %H:%M:%S%.9f +0000")),
        Bind::NaiveDateTime(t) => format!("\"{}\"", t.format("%Y-%m-%d %H:%M:%S%.9f +0000")),
        Bind::Date(d) => format!("\"{}\"", d.format("%Y-%m-%d")),
        Bind::Time(t) => format!("\"2000-01-01 {} +0000\"", t.format("%H:%M:%S%.9f")),
        other => format!("{other:?}"),
    }
}

/// `value.inspect` as Ruby writes the attribute: dates and times are the quoted `to_fs(:inspect)`
/// text.
#[must_use]
pub fn literal(bind: &Bind) -> String {
    match bind {
        Bind::Null(_) => "nil".to_owned(),
        Bind::Bool(_)
        | Bind::I16(_)
        | Bind::I32(_)
        | Bind::I64(_)
        | Bind::F32(_)
        | Bind::F64(_) => number_literal(bind),
        Bind::Text(t) => string(t),
        Bind::Bytes(b) => bytes(b),
        Bind::Timestamp(_) | Bind::NaiveDateTime(_) | Bind::Date(_) | Bind::Time(_) => {
            time_literal(bind)
        }
        Bind::Uuid(u) => string(&u.to_string()),
        Bind::Decimal(d) => big_decimal(&d.to_string()),
        Bind::Numeric(n) => big_decimal(n),
        Bind::Json(v) => json(v),
        Bind::Array(_, items) => {
            format!(
                "[{}]",
                items.iter().map(literal).collect::<Vec<_>>().join(", ")
            )
        }
        Bind::Pg(_, held) => string(held.message()),
        Bind::Enum(_, label) => string(label),
        other => format!("{other:?}"),
    }
}

/// Rails' `format_for_inspect`: a string longer than 50 characters is cut to 50 and `...`; a
/// NULL is `nil`; a filtered column is `[FILTERED]`.
#[must_use]
pub fn attribute<M: Model>(field: &str, bind: &Bind) -> String {
    attribute_of(&Shown::of::<M>(), field, bind)
}

/// What the text of a record needs of its model.
struct Shown {
    facts: &'static Facts,
    filters: Option<&'static [AttrFilter]>,
}

impl Shown {
    #[inline(always)]
    fn of<M: Model>() -> Self {
        Self {
            facts: facts::<M>(),
            filters: M::__filters(),
        }
    }
}

fn attribute_of(model: &Shown, field: &str, bind: &Bind) -> String {
    if matches!(bind, Bind::Null(_)) {
        return "nil".to_owned();
    }
    if crate::filter::hides(model.facts, model.filters, field) {
        return "[FILTERED]".to_owned();
    }
    let decoded = model
        .facts
        .columns
        .iter()
        .find(|c| c.field == field)
        .and_then(|c| c.inspect)
        .and_then(|f| (f.0)(bind));
    let bind = decoded.as_ref().unwrap_or(bind);
    if matches!(bind, Bind::Null(_)) {
        return "nil".to_owned();
    }
    match bind {
        Bind::Text(t) if t.chars().count() > 50 => {
            let cut: String = t.chars().take(50).collect();
            string(&format!("{cut}..."))
        }
        other => literal(other),
    }
}

/// Rails' `inspect` of a record: `#<Topic id: 1, title: "..">`, the columns
/// [`Model::attributes_for_inspect`] lists (every column in table order by default).
#[must_use]
pub fn record<M: Model>(binds: &[Bind]) -> String {
    text::<M>(&lines::<M>(binds, &[], listed::<M>().as_deref(), None))
}

// ---- attributes_for_inspect (Rails `Model.attributes_for_inspect`) ---------------------

type Listed = Vec<(TypeId, Arc<[&'static str]>)>;
static LISTED: RwLock<Listed> = RwLock::new(Vec::new());

/// The column names `M`'s `attributes_for_inspect` lists, `None` for `:all`.
#[doc(hidden)]
#[must_use]
#[inline(always)]
pub fn listed<M: Model>() -> Option<Arc<[&'static str]>> {
    listed_of(facts::<M>().type_id)
}

fn listed_of(model: TypeId) -> Option<Arc<[&'static str]>> {
    LISTED
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(t, _)| *t == model)
        .map(|(_, names)| names.clone())
}

fn store(model: TypeId, names: Option<Arc<[&'static str]>>) -> Option<Arc<[&'static str]>> {
    let mut all = LISTED
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let at = all.iter().position(|(t, _)| *t == model);
    let previous = at.map(|i| all.remove(i).1);
    if let Some(names) = names {
        all.push((model, names));
    }
    previous
}

/// The guard [`Model::set_attributes_for_inspect`] returns: dropping it restores the list that
/// was set before.
#[must_use = "dropping the guard restores the previous list; call `keep` to leave it set"]
pub struct InspectList<M: Model> {
    #[allow(clippy::option_option, reason = "outer: not given; inner: value")]
    previous: Option<Option<Arc<[&'static str]>>>,
    _model: PhantomData<fn() -> M>,
}

impl<M: Model> InspectList<M> {
    pub(crate) fn set(names: Option<Vec<&'static str>>) -> Self {
        let previous = store(facts::<M>().type_id, names.map(Into::into));
        Self {
            previous: Some(previous),
            _model: PhantomData,
        }
    }

    /// Leave the list set for the rest of the process.
    pub fn keep(mut self) {
        self.previous = None;
    }
}

impl<M: Model> Drop for InspectList<M> {
    fn drop(&mut self) {
        if let Some(previous) = self.previous.take() {
            store(facts::<M>().type_id, previous);
        }
    }
}

/// A column, or a tuple of columns, of `M`: what [`Model::set_attributes_for_inspect`] takes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a list of columns of `{M}`",
    label = "`set_attributes_for_inspect` takes one column, or a tuple of columns, of `{M}`"
)]
#[doc(hidden)]
pub trait InspectColumns<M: Model> {
    #[doc(hidden)]
    fn __names(&self) -> Vec<&'static str>;
}

impl<M: Model, C: Column<Model = M>> InspectColumns<M> for C {
    fn __names(&self) -> Vec<&'static str> {
        vec![C::NAME]
    }
}

macro_rules! inspect_tuples {
    ($(($($c:ident),+)),+ $(,)?) => {$(
        impl<M: Model, $($c: Column<Model = M>),+> InspectColumns<M> for ($($c,)+) {
            fn __names(&self) -> Vec<&'static str> {
                vec![$($c::NAME),+]
            }
        }
    )+};
}
inspect_tuples!(
    (A),
    (A, B),
    (A, B, C),
    (A, B, C, D),
    (A, B, C, D, E),
    (A, B, C, D, E, F),
    (A, B, C, D, E, F, G),
    (A, B, C, D, E, F, G, H)
);

// ---- the overridable parts (Rails overriding `attribute_for_inspect` / `inspect`) -------------

/// What a model changes in its `inspect` text. `#[model(inspect)]` says the application writes
/// `impl Inspect for Model`; every other model uses the defaults.
///
/// ```
/// # use loco_orm::prelude::*; use loco_orm::ColumnRef; fn main() {}
/// #[model(table_name = "topics", inspect)]
/// pub struct Topic { pub id: Id<Topic>, pub title: Option<String> }
///
/// impl Inspect for Topic {
///     // Rails: `def attribute_for_inspect(name) = name == "title" ? title.upcase.inspect : super`
///     fn inspect_attribute(&self, column: ColumnRef<Self>, shown: String) -> String {
///         if column.is(Topic::title) {
///             loco_orm::inspect::string(&self.title.clone().unwrap_or_default().to_uppercase())
///         } else {
///             shown
///         }
///     }
/// }
/// ```
///
/// `Debug` writes the same text. A record that is not saved yet, or was read with some of its columns, is
/// asked as well: its missing values are NULL, and a required column without a value reads as empty (`""`, `0`,
/// `false`). Where a required column has no such value (an enum), the text shows each value as
/// `[FILTERED]`: the model may mean to hide it.
pub trait Inspect: Model {
    /// The text `inspect`, `full_inspect` and `pretty_print` show for `column` (Rails
    /// `attribute_for_inspect`); `shown` is the default text.
    fn inspect_attribute(&self, column: ColumnRef<Self>, shown: String) -> String {
        let _ = column;
        shown
    }

    /// A text that replaces the whole of `inspect` (Rails overriding `inspect`); `pretty_print`
    /// then prints it as it is. `None` keeps the default.
    fn inspect_override(&self) -> Option<String> {
        None
    }
}

/// One `name: value` pair per attribute listed (`only`, else every column then every `#[transient]`
/// attribute in `extra`), skipping a name the record does not hold (Rails `_has_attribute?`).
#[doc(hidden)]
#[inline(always)]
#[must_use]
pub fn lines<M: Model>(
    binds: &[Bind],
    extra: &[(&'static str, Bind)],
    only: Option<&[&'static str]>,
    record: Option<&dyn OwnText>,
) -> Vec<(&'static str, String)> {
    lines_of(&Shown::of::<M>(), binds, extra, only, record)
}

/// The text a record's own `attribute_for_inspect` makes of a value.
pub trait OwnText {
    fn own_text(&self, column: &'static str, shown: String) -> String;
}

impl<M: Model> OwnText for M {
    fn own_text(&self, column: &'static str, shown: String) -> String {
        self.__inspect_attribute(ColumnRef::named(column), shown)
    }
}

/// What is asked for the text of a set of values that is not a whole record.
pub(crate) enum StandIn<M> {
    /// The model keeps the default texts.
    Default,
    /// The values as a record of the model.
    Record(M),
    /// The values do not make a record, so what the model hides is not known.
    Unknown,
}

/// `[FILTERED]` for each value but NULL.
struct Masked;

impl OwnText for Masked {
    fn own_text(&self, _column: &'static str, shown: String) -> String {
        if shown == "nil" {
            shown
        } else {
            "[FILTERED]".to_owned()
        }
    }
}

impl<M: Model> StandIn<M> {
    /// The record the values `get` answers by column name make.
    pub(crate) fn of(get: &dyn Fn(&str) -> Option<Bind>) -> Self {
        if !M::OWN_INSPECT {
            return Self::Default;
        }
        let read = M::__from_named(&|name| {
            let info = crate::model::column_info(M::COLUMNS, name)?;
            match get(name) {
                Some(Bind::Null(_)) | None if !info.nullable => {
                    Some(blank(info.logical).unwrap_or(Bind::Null(info.logical)))
                }
                None => Some(Bind::Null(info.logical)),
                held => held,
            }
        });
        read.map_or(Self::Unknown, Self::Record)
    }

    pub(crate) fn whole(&self) -> Option<String> {
        match self {
            Self::Record(record) => record.__inspect_override(),
            _ => None,
        }
    }

    pub(crate) fn own(&self) -> Option<&dyn OwnText> {
        match self {
            Self::Default => None,
            Self::Record(record) => Some(record),
            Self::Unknown => Some(&Masked),
        }
    }
}

/// The empty value of a type, where it has one.
fn blank(logical: LogicalType) -> Option<Bind> {
    Some(match logical {
        LogicalType::Bool => Bind::Bool(false),
        LogicalType::SmallInt => Bind::I16(0),
        LogicalType::Integer => Bind::I32(0),
        LogicalType::BigInt => Bind::I64(0),
        LogicalType::Real => Bind::F32(0.0),
        LogicalType::Double => Bind::F64(0.0),
        LogicalType::Decimal => Bind::Decimal(crate::types::Decimal::ZERO),
        LogicalType::Text => Bind::Text(String::new()),
        LogicalType::Bytes => Bind::Bytes(Vec::new()),
        LogicalType::Timestamp => Bind::Timestamp(crate::types::Timestamp::default()),
        LogicalType::NaiveDateTime => Bind::NaiveDateTime(crate::types::NaiveDateTime::default()),
        LogicalType::Date => Bind::Date(crate::types::Date::default()),
        LogicalType::Time => Bind::Time(crate::types::Time::default()),
        LogicalType::Uuid => Bind::Uuid(crate::types::Uuid::nil()),
        LogicalType::Json => Bind::Json(serde_json::Value::Null),
        LogicalType::Array(element) => Bind::Array(element, Vec::new()),
        LogicalType::Pg(_) | LogicalType::Enum(_) => return None,
    })
}

/// The `Debug` text of values under their column names: `filter_attributes` applies, and a model with its own
/// [`Inspect`] shows no value here, as it cannot be asked.
pub(crate) fn debug_value<M: Model>(column: &str, bind: &Bind) -> String {
    let name = column.strip_prefix('~').unwrap_or(column);
    let field = crate::model::column_info(M::COLUMNS, name).map_or(name, |c| c.field);
    let hidden = M::OWN_INSPECT || crate::filter::hides(facts::<M>(), M::__filters(), field);
    if hidden && !matches!(bind, Bind::Null(_)) {
        return "[FILTERED]".to_owned();
    }
    format!("{bind:?}")
}

/// Column values by name, as `Debug` shows them: see [`debug_value`].
pub(crate) struct DebugValues<'a, M>(
    pub(crate) &'a [(&'static str, Bind)],
    pub(crate) PhantomData<fn() -> M>,
);

impl<M: Model> std::fmt::Debug for DebugValues<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let shown = |(name, bind): &(&'static str, Bind)| (*name, debug_value::<M>(name, bind));
        f.debug_map()
            .entries(
                self.0
                    .iter()
                    .map(shown)
                    .map(|(n, v)| (Raw(n.to_owned()), Raw(v))),
            )
            .finish()
    }
}

/// A text `Debug` writes without quotes.
struct Raw(String);

impl std::fmt::Debug for Raw {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

thread_local! {
    /// The records whose own text is being made for their `Debug`.
    static ASKED: std::cell::RefCell<Vec<(TypeId, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The `Debug` of a `#[model(inspect)]` record: its own `inspect` text. `None` while that text is being made, so
/// an `inspect_override` may itself write the record with `{:?}`.
#[doc(hidden)]
pub fn own_debug<M: Model>(
    record: &M,
    f: &mut std::fmt::Formatter<'_>,
) -> Option<std::fmt::Result> {
    struct Asked;
    impl Drop for Asked {
        fn drop(&mut self) {
            ASKED.with_borrow_mut(Vec::pop);
        }
    }
    let this = (TypeId::of::<M>(), std::ptr::from_ref(record) as usize);
    if ASKED.with_borrow(|asked| asked.contains(&this)) {
        return None;
    }
    ASKED.with_borrow_mut(|asked| asked.push(this));
    let asked = Asked;
    let text = record
        .__inspect_override()
        .unwrap_or_else(|| record.full_inspect());
    drop(asked);
    Some(f.write_str(&text))
}

fn lines_of(
    model: &Shown,
    binds: &[Bind],
    extra: &[(&'static str, Bind)],
    only: Option<&[&'static str]>,
    record: Option<&dyn OwnText>,
) -> Vec<(&'static str, String)> {
    let columns = model.facts.columns;
    let one = |name: &str| -> Option<(&'static str, String)> {
        let (name, shown) = if let Some(at) = crate::model::column_index(columns, name) {
            let c = &columns[at];
            let shown = binds
                .get(at)
                .map_or_else(|| "nil".to_owned(), |b| attribute_of(model, c.field, b));
            (c.name, shown)
        } else {
            let (n, b) = extra.iter().find(|(n, _)| *n == name)?;
            (*n, attribute_of(model, n, b))
        };
        let shown = match record {
            Some(record) => record.own_text(name, shown),
            None => shown,
        };
        Some((name, shown))
    };
    match only {
        None => columns
            .iter()
            .take(binds.len())
            .map(|c| c.name)
            .chain(extra.iter().map(|(n, _)| *n))
            .filter_map(one)
            .collect(),
        Some(names) => names.iter().filter_map(|n| one(n)).collect(),
    }
}

/// `#<Topic id: 1, title: "..">`.
#[doc(hidden)]
#[must_use]
#[inline(always)]
pub fn text<M: Model>(lines: &[(&'static str, String)]) -> String {
    text_of(M::NAME, lines)
}

fn text_of(model: &str, lines: &[(&'static str, String)]) -> String {
    let list: Vec<String> = lines.iter().map(|(n, v)| format!("{n}: {v}")).collect();
    format!("#<{model} {}>", list.join(", "))
}

/// Ruby's `PP.pp(record)` output (`pretty_print`, width 79): `#<Topic:0x… id: 1>` on one line when
/// it fits, else one attribute per line, each indented by one space; a value too long for its
/// line moves to the next one, indented by two.
#[doc(hidden)]
#[must_use]
#[inline(always)]
pub fn pretty<M: Model>(address: usize, lines: &[(&'static str, String)]) -> String {
    let mut out = pretty_at::<M>(address, lines, 0);
    out.push('\n');
    out
}

const WIDTH: usize = 79;

/// [`pretty`] starting at column `indent` (an element of a list), without the final newline.
#[doc(hidden)]
#[must_use]
#[inline(always)]
pub fn pretty_at<M: Model>(
    address: usize,
    lines: &[(&'static str, String)],
    indent: usize,
) -> String {
    pretty_of(M::NAME, address, lines, indent)
}

fn pretty_of(
    model: &str,
    address: usize,
    lines: &[(&'static str, String)],
    indent: usize,
) -> String {
    let head = format!("#<{model}:0x{address:016x}");
    let flat = lines.iter().fold(String::new(), |mut flat, (n, v)| {
        let _ = std::fmt::Write::write_fmt(&mut flat, format_args!(" {n}: {v},"));
        flat
    });
    let flat = format!("{head}{}>", flat.strip_suffix(',').unwrap_or(&flat));
    if indent + flat.chars().count() <= WIDTH {
        return flat;
    }
    let pad = " ".repeat(indent);
    let mut out = head;
    for (i, (name, value)) in lines.iter().enumerate() {
        let tail = if i + 1 == lines.len() { ">" } else { "," };
        let line = format!(" {name}: {value}{tail}");
        if indent + line.chars().count() <= WIDTH {
            let _ = write!(out, "\n{pad}{line}");
        } else {
            let _ = write!(out, "\n{pad} {name}:\n{pad}  {value}{tail}");
        }
    }
    if lines.is_empty() {
        out.push('>');
    }
    out
}

/// An element of a relation's inspect: a record, or Rails' `"..."` for the rows past ten.
#[doc(hidden)]
pub enum Entry {
    Record(String),
    More,
}

/// The rows a relation's `inspect` / `pretty_print` reads: `min(limit, 11)` (Rails'
/// `take([limit_value, 11].compact.min)`).
#[doc(hidden)]
#[must_use]
pub fn take_for_inspect(limit: Option<u64>) -> u64 {
    limit.map_or(11, |l| l.min(11))
}

/// Rails' `Relation#inspect` of the rows read: `#<ActiveRecord::Relation [#<Post id: 1, ..>, ...]>`,
/// the eleventh row written as `...`.
#[doc(hidden)]
#[must_use]
pub fn relation_text(mut entries: Vec<String>) -> String {
    if entries.len() == 11 {
        "...".clone_into(&mut entries[10]);
    }
    format!("#<ActiveRecord::Relation [{}]>", entries.join(", "))
}

/// Rails' `Relation#pretty_print` of the rows read (`PP.pp(entries)`): each element's pretty
/// text, the eleventh row written as `"..."`, and a newline at the end.
#[doc(hidden)]
#[must_use]
pub fn relation_pretty(mut entries: Vec<Entry>) -> String {
    if entries.len() == 11 {
        entries[10] = Entry::More;
    }
    let items: Vec<String> = entries
        .into_iter()
        .map(|e| match e {
            Entry::Record(text) => text,
            Entry::More => "\"...\"".to_owned(),
        })
        .collect();
    let flat = format!("[{}]", items.join(", "));
    let out = if !flat.contains('\n') && flat.chars().count() <= WIDTH {
        flat
    } else {
        format!("[{}]", items.join(",\n "))
    };
    format!("{out}\n")
}

/// The loaded records of a relation, as Rails' `inspect` of a loaded relation writes them (no
/// query).
#[must_use]
pub fn relation<M: Model>(records: &[M]) -> String {
    relation_text(records.iter().take(11).map(Model::inspect).collect())
}

/// The loaded records of a relation, as Ruby's `PP.pp` of a loaded relation writes them (no query).
#[must_use]
pub fn relation_pretty_print<M: Model>(records: &[M]) -> String {
    relation_pretty(
        records
            .iter()
            .take(11)
            .map(|r| Entry::Record(r.__pretty_at(1)))
            .collect(),
    )
}

// ---- Model.inspect (the class) -----------------------------------------------------------------

/// Rails' `type.type` of a live column: `integer`, `string`, `text`, `datetime`, ...
fn type_symbol(column: &DbColumn) -> String {
    use crate::migrate::reflect::DbColumnType as T;
    match column.ty {
        T::SmallInt | T::Integer | T::BigInt => "integer".to_owned(),
        T::Real | T::Double => "float".to_owned(),
        T::Numeric => "decimal".to_owned(),
        T::Varchar => "string".to_owned(),
        T::LongText => "text".to_owned(),
        T::Boolean => "boolean".to_owned(),
        T::Day => "date".to_owned(),
        T::TimeOfDay => "time".to_owned(),
        T::Moment => "datetime".to_owned(),
        T::MomentTz => "timestamptz".to_owned(),
        T::Blob => "binary".to_owned(),
        T::Guid => "uuid".to_owned(),
        T::JsonPlain => "json".to_owned(),
        T::JsonBinary => "jsonb".to_owned(),
        T::Other => column
            .sql_type
            .split(['(', ' '])
            .next()
            .unwrap_or_default()
            .to_lowercase(),
    }
}

/// Rails' `Model.inspect`: `Topic(id: integer, title: string, ..)` from the live table, or
/// `Topic(Table doesn't exist)`.
pub(crate) async fn class<M: Model, E: Executor>(db: &E) -> Result<String> {
    let schema = db.schema();
    let exists = match schema.data_source_exists(M::TABLE).await {
        Ok(exists) => exists,
        // A database that cannot be reached (Rails `Bird.inspect` on a model whose connection is invalid).
        Err(e)
            if matches!(
                e.label(),
                "connection_lost" | "connection_not_established" | "no_database"
            ) =>
        {
            return Ok(format!(
                "{name} (call '{name}.load_schema' to load schema informations)",
                name = M::NAME
            ));
        }
        Err(e) => return Err(e),
    };
    if !exists {
        return Ok(format!("{}(Table doesn't exist)", M::NAME));
    }
    let columns = schema.columns(M::TABLE).await?;
    let list: Vec<String> = columns
        .iter()
        .map(|c| format!("{}: {}", c.name, type_symbol(c)))
        .collect();
    Ok(format!("{}({})", M::NAME, list.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruby_literals() {
        assert_eq!(
            string("a\nb \"q\" #{x} \u{1}"),
            "\"a\\nb \\\"q\\\" \\#{x} \\u0001\""
        );
        assert_eq!(float(1.0), "1.0");
        assert_eq!(float(1.5), "1.5");
        assert_eq!(float(1e20), "1.0e+20");
        assert_eq!(float(0.00001), "1.0e-05");
        assert_eq!(big_decimal("34.15"), "0.3415e2");
        assert_eq!(big_decimal("0.05"), "0.5e-1");
        assert_eq!(big_decimal("-100"), "-0.1e3");
        assert_eq!(big_decimal("0.00"), "0.0");
    }
}
