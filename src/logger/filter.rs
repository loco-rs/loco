//! Keeps secrets out of the log: Rails' `config.filter_parameters`, applied
//! to every log line.
//!
//! A value is replaced with `[FILTERED]` when its name contains one of the
//! filter's parts, ignoring case: `password=..` and `?token=..` in a message
//! or a URL, a `tracing` field named `api_key`, `"secret": ".."` in a JSON
//! body and `password: ".."` in a `Debug` dump. The parts are
//! `logger.filter_parameters` in the config, [`DEFAULT_PARAMETERS`] when it
//! is not set, plus the name of every `#[encrypts]` column.
//!
//! [`init_layer`](super::init_layer) builds filtering layers, so a layer an
//! app adds in [`Hooks::init_logger`](crate::app::Hooks::init_logger) is
//! filtered too when it is built with it, or writes through [`Filtered`].

use std::{
    borrow::Cow,
    cell::RefCell,
    fmt,
    io::{self, Write},
    ops::Range,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, OnceLock, RwLock,
    },
};

use tracing::field::{Field, Visit};
use tracing_subscriber::{
    field::{RecordFields, VisitOutput},
    fmt::{
        format::{DefaultVisitor, Writer},
        FormatFields, MakeWriter,
    },
};

/// What a filtered value shows as.
pub const FILTERED: &str = "[FILTERED]";

/// The parts of a name that filter its value when `logger.filter_parameters`
/// is not set: the list a new Rails app has, `card_number` and `apikey`.
pub const DEFAULT_PARAMETERS: [&str; 14] = [
    "passw",
    "email",
    "secret",
    "token",
    "_key",
    "crypt",
    "salt",
    "certificate",
    "otp",
    "ssn",
    "cvv",
    "cvc",
    "card_number",
    "apikey",
];

/// Which names have their values filtered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterFilter {
    /// In lower case, none empty.
    parts: Vec<String>,
    /// For each byte, the parts it can be the first and the second byte of, a
    /// bit each: most places in a name are ruled out by one look.
    starts: [[u16; 2]; 256],
    /// Whether a field of the request log's own line has a filtered name.
    in_a_record: bool,
}

impl Default for ParameterFilter {
    fn default() -> Self {
        Self::new(DEFAULT_PARAMETERS)
    }
}

impl ParameterFilter {
    /// Filters every name that contains one of `parts`, ignoring case.
    pub fn new<S: AsRef<str>>(parts: impl IntoIterator<Item = S>) -> Self {
        let mut filter = Self {
            parts: Vec::new(),
            starts: [[0; 2]; 256],
            in_a_record: false,
        };
        for part in parts {
            filter.push(part.as_ref());
        }
        filter
    }

    fn push(&mut self, part: &str) {
        let part = part.trim().to_ascii_lowercase();
        let Some(&first) = part.as_bytes().first() else {
            return;
        };
        let bit = bit_of(self.parts.len());
        let mut mark = |byte: u8, at: usize| {
            self.starts[usize::from(byte)][at] |= bit;
            self.starts[usize::from(byte.to_ascii_uppercase())][at] |= bit;
        };
        mark(first, 0);
        match part.as_bytes().get(1) {
            Some(&second) => mark(second, 1),
            None => (0..=u8::MAX).for_each(|any| mark(any, 1)),
        }
        self.in_a_record |= crate::instrumentation::RECORD_FIELDS
            .iter()
            .any(|field| field.contains(&part));
        self.parts.push(part);
    }

    pub(crate) const fn hides_a_record_field(&self) -> bool {
        self.in_a_record
    }

    /// [`matches`](Self::matches) for the name of a header, in lower case:
    /// `x-api-key` is `x_api_key`.
    pub(crate) fn matches_header(&self, name: &str) -> bool {
        if !name.contains('-') {
            return self.matches(name);
        }
        let mut short = [0; 64];
        let Some(copy) = short.get_mut(..name.len()) else {
            return self.matches(&name.replace('-', "_"));
        };
        for (to, from) in copy.iter_mut().zip(name.bytes()) {
            *to = if from == b'-' { b'_' } else { from };
        }
        self.find(copy, 0, |_| true).is_some()
    }

    /// This filter without `part`.
    #[must_use]
    pub fn without(&self, part: &str) -> Self {
        Self::new(self.parts.iter().filter(|p| *p != part))
    }

    /// Whether the value of `name` is filtered.
    #[must_use]
    pub fn matches(&self, name: &str) -> bool {
        self.find(name.as_bytes(), 0, |_| true).is_some()
    }

    /// [`matches`](Self::matches), as if `part` were not one of the parts.
    #[cfg(feature = "auth")]
    pub(crate) fn matches_without(&self, name: &str, part: &str) -> bool {
        self.find(name.as_bytes(), 0, |found| found != part)
            .is_some()
    }

    /// Where the first part that `wanted` takes starts in `text`, from `from`.
    /// Every byte of every log line goes through here: nothing is allocated,
    /// and a part is compared only where its first two bytes are.
    fn find(&self, text: &[u8], from: usize, wanted: impl Fn(&str) -> bool) -> Option<usize> {
        let starts_at = |at: usize, bits: u16| {
            self.parts.iter().enumerate().any(|(index, part)| {
                bits & bit_of(index) != 0
                    && text[at..]
                        .get(..part.len())
                        .is_some_and(|here| here.eq_ignore_ascii_case(part.as_bytes()))
                    && wanted(part)
            })
        };
        let last = text.len().checked_sub(1).filter(|last| *last >= from)?;
        let mut first = self.starts[usize::from(text[from])][0];
        for (at, next) in (from..).zip(&text[from + 1..]) {
            let next = self.starts[usize::from(*next)];
            let bits = first & next[1];
            if bits != 0 && starts_at(at, bits) {
                return Some(at);
            }
            first = next[0];
        }
        (first != 0 && starts_at(last, first)).then_some(last)
    }

    /// `line` with the value of every filtered name in it replaced.
    #[must_use]
    pub fn line<'a>(&self, line: &'a str) -> Cow<'a, str> {
        self.scan(line, false)
    }

    /// [`line`](Self::line); with `listed`, a bare `name: some words` is a
    /// field too, up to the next one, as the `pretty` format writes them.
    pub(crate) fn scan<'a>(&self, line: &'a str, listed: bool) -> Cow<'a, str> {
        let bytes = line.as_bytes();
        let mut out = String::new();
        let mut copied = 0;
        let mut at = 0;
        // A part that holds a byte no name in a line has is in none of them.
        let in_a_name = |part: &str| part.bytes().all(is_name);
        while let Some(found) = self.find(bytes, at, in_a_name) {
            let start = at
                + bytes[at..found]
                    .iter()
                    .rposition(|byte| !is_name(*byte))
                    .map_or(0, |before| before + 1);
            let (name_end, encoded) = name_end(bytes, found);
            at = name_end;
            if let Some(mark) = encoded {
                let (from, to) = (mark.end, encoded_end(bytes, &mark));
                // Two filters may see one line: what stands in is no value.
                if line[from..].starts_with(FILTERED) {
                    at = from + FILTERED.len();
                } else if mark.byte == b'=' && from < to {
                    out.push_str(&line[copied..from]);
                    out.push_str(FILTERED);
                    copied = to;
                    at = to;
                }
                continue;
            }
            // `loco_rs::auth::token_store: ..` is a path, not a name.
            if start >= 2 && &bytes[start - 2..start] == b"::" {
                continue;
            }
            let Some(value) = value_after(bytes, start, at, listed) else {
                continue;
            };
            if out.is_empty() {
                out.reserve(line.len() + FILTERED.len());
            }
            let marks = &line[value.marks];
            for text in [&line[copied..value.start], marks, FILTERED, marks] {
                out.push_str(text);
            }
            copied = value.end;
            at = value.end;
        }
        if copied == 0 {
            return Cow::Borrowed(line);
        }
        out.push_str(&line[copied..]);
        Cow::Owned(out)
    }
}

/// The bit of the part at `index`. More than sixteen parts share them.
const fn bit_of(index: usize) -> u16 {
    1 << (index % 16)
}

/// A byte of a parameter's name. `%` keeps an encoded `user%5Bpassword%5D`
/// one name.
const fn is_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'%')
}

/// A `=`, `&` or `?` that is percent-encoded, as in a URL inside a URL:
/// `/session/new?return_to=/notes%3Ftoken%3D..`.
struct Encoded {
    byte: u8,
    /// How often it is encoded again: 1 for `%253D`.
    depth: usize,
    /// Where it ends.
    end: usize,
}

fn encoded_mark(line: &[u8], at: usize) -> Option<Encoded> {
    let mut i = at + 1;
    let mut depth = 0;
    while line.get(i..i + 2) == Some(b"25") {
        i += 2;
        depth += 1;
    }
    let byte = match line.get(i..i + 2)? {
        b"3D" | b"3d" => b'=',
        b"3F" | b"3f" => b'?',
        b"26" => b'&',
        _ => return None,
    };
    let end = i + 2;
    (line[at] == b'%').then_some(Encoded { byte, depth, end })
}

/// Where the name that holds `from` ends: after an encoded mark when there is one.
fn name_end(line: &[u8], from: usize) -> (usize, Option<Encoded>) {
    let mut at = from;
    while at < line.len() && is_name(line[at]) {
        if let Some(mark) = encoded_mark(line, at) {
            return (mark.end, Some(mark));
        }
        at += 1;
    }
    (at, None)
}

/// Where the value after an encoded `=` ends: at the next `&` of its URL, or of one around it.
fn encoded_end(line: &[u8], equals: &Encoded) -> usize {
    let end = bare_end(line, equals.end);
    (equals.end..end)
        .find(|at| {
            encoded_mark(line, *at)
                .is_some_and(|mark| mark.byte == b'&' && mark.depth <= equals.depth)
        })
        .unwrap_or(end)
}

/// Where the value of a name is, and what stands in for it.
struct Found {
    start: usize,
    end: usize,
    /// Where the line has the quotes that go around the stand-in, if any do.
    marks: Range<usize>,
}

/// The value written after the name at `start..end`, if one is.
fn value_after(line: &[u8], start: usize, end: usize, listed: bool) -> Option<Found> {
    #[cfg(test)]
    tests::LOOKED_FOR.with(|count| count.set(count.get() + 1));
    // `"name"`, or `\"name\"` inside a string that holds JSON.
    let opening = &line[..start];
    let quote = opening.ends_with(b"\"").then(|| {
        1 + opening[..start - 1]
            .iter()
            .rev()
            .take_while(|b| **b == b'\\')
            .count()
    });
    // A quote that does not close after the name opens a string holding it
    // (`Some("token=..")`), so the name is a bare one.
    let quote = quote.filter(|len| line.get(end..end + len) == Some(&line[start - len..start]));
    let mut at = end;
    if let Some(len) = quote {
        at += len;
    } else {
        // `user[password]=..`
        while line.get(at) == Some(&b']') {
            at += 1;
        }
    }
    at = skip_ansi(line, at);
    let equals = match line.get(at)? {
        b'=' => {
            at += 1;
            // `=>` of a Rust map, and `==` of an expression.
            if matches!(line.get(at), Some(b'>' | b'=')) {
                return None;
            }
            true
        }
        b':' => {
            at += 1;
            false
        }
        _ => return None,
    };
    at = skip_ansi(line, at);
    if !equals {
        let spaced = at;
        while line.get(at) == Some(&b' ') {
            at += 1;
        }
        // `https://..`, `12:30`: a colon separates a bare name only with a space.
        if quote.is_none() && at == spaced {
            return None;
        }
    }
    let next = *line.get(at)?;
    let value_end = if next == b'"' || next == b'\\' {
        string_end(line, at)
    } else if matches!(next, b'[' | b'{' | b'(') {
        balanced_end(line, at)
    } else {
        let word = line[at..]
            .iter()
            .position(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
            .map_or(line.len(), |n| at + n);
        if word > at && line.get(word) == Some(&b'(') {
            // `Some("..")`
            balanced_end(line, word)
        } else if equals || quote.is_some() {
            bare_end(line, at)
        } else if is_member(line, start) {
            // `Params { otp: 1234, token: Token { value: ".." } }`
            member_end(line, at)
        } else if listed {
            listed_end(line, at)
        } else {
            // Prose: `encryption: enabled`.
            return None;
        }
    };
    if value_end == at {
        return None;
    }
    // What stands in keeps the text well formed: a JSON key gets a string.
    let marks = quote
        .map(|len| start - len..start)
        .or_else(|| (next == b'"').then_some(at..at + 1))
        .unwrap_or_default();
    Some(Found {
        start: at,
        end: value_end,
        marks,
    })
}

/// Whether the name at `start` is a field in the `Debug` form of a struct, on
/// one line or, as `{:#?}` writes it, on a line of its own.
fn is_member(line: &[u8], start: usize) -> bool {
    let before = line[..start].trim_ascii_end();
    before.len() < start
        && (matches!(before.last(), Some(b'{' | b','))
            || line[before.len()..start].contains(&b'\n')
            // The same line break inside a JSON string.
            || before.ends_with(b"\\n"))
}

/// The end of a field's value in the `Debug` form of a struct.
fn member_end(line: &[u8], at: usize) -> usize {
    let mut i = at;
    while i < line.len() {
        match line[i] {
            b'[' | b'{' | b'(' => i = balanced_end(line, i),
            b',' | b']' | b'}' | b')' | b'"' | b'\n' | b'\\' | b'\x1b' => break,
            _ => i += 1,
        }
    }
    while i > at && line[i - 1] == b' ' {
        i -= 1;
    }
    i
}

/// Past the color codes at `at`.
fn skip_ansi(line: &[u8], mut at: usize) -> usize {
    while line.get(at..at + 2) == Some(b"\x1b[") {
        at += 2;
        while line.get(at).is_some_and(|b| *b != b'm') {
            at += 1;
        }
        at = (at + 1).min(line.len());
    }
    at
}

/// The end of the string whose opening quote, plain or escaped, is at `at`.
fn string_end(line: &[u8], at: usize) -> usize {
    let depth = line[at..].iter().take_while(|b| **b == b'\\').count();
    let mut i = at + depth;
    if line.get(i) != Some(&b'"') {
        return bare_end(line, at);
    }
    i += 1;
    let mut slashes = 0;
    while i < line.len() {
        match line[i] {
            b'\\' => slashes += 1,
            // An escaped quote inside the string has more backslashes before
            // it than the ones that open and close it.
            b'"' if (depth == 0 && slashes % 2 == 0) || (depth > 0 && slashes <= depth) => {
                return i + 1;
            }
            _ => slashes = 0,
        }
        if line[i] == b'"' {
            slashes = 0;
        }
        i += 1;
    }
    // Cut short: everything left is the value.
    line.len()
}

/// The end of the bracketed value that opens at `at`.
fn balanced_end(line: &[u8], at: usize) -> usize {
    let mut depth = 0_usize;
    let mut i = at;
    while i < line.len() {
        match line[i] {
            // The quote, or `\"` inside a string that holds this text.
            b'"' | b'\\' => {
                let slashes = line[i..].iter().take_while(|b| **b == b'\\').count();
                i = if line.get(i + slashes) == Some(&b'"') {
                    string_end(line, i)
                } else {
                    i + slashes
                };
                continue;
            }
            b'[' | b'{' | b'(' => depth += 1,
            b']' | b'}' | b')' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    line.len()
}

/// The end of an unquoted value: a query parameter's, a number's, a word's.
fn bare_end(line: &[u8], at: usize) -> usize {
    (at..line.len())
        .find(|&i| {
            let b = line[i];
            b.is_ascii_whitespace()
                || matches!(
                    b,
                    b'&' | b',' | b';' | b'}' | b']' | b')' | b'"' | b'\'' | b'<' | b'>' | b'\x1b'
                )
                // The backslash of an escaped quote belongs to the string around.
                || (b == b'\\' && matches!(line.get(i + 1), Some(b'"' | b'\\')))
        })
        .unwrap_or(line.len())
}

fn listed_end(line: &[u8], at: usize) -> usize {
    let mut i = at;
    while i < line.len() && line[i] != b'\n' {
        if line[i..].starts_with(b", ") {
            let name = skip_ansi(line, i + 2);
            let end = line[name..]
                .iter()
                .position(|b| !is_name(*b))
                .map_or(line.len(), |n| name + n);
            if end > name && line.get(skip_ansi(line, end)) == Some(&b':') {
                return i;
            }
        }
        i += 1;
    }
    i
}

static CURRENT: OnceLock<RwLock<Arc<ParameterFilter>>> = OnceLock::new();

fn slot() -> &'static RwLock<Arc<ParameterFilter>> {
    CURRENT.get_or_init(RwLock::default)
}

/// How many filters were installed, counted once each is in place.
static INSTALLED: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// This thread's own copy of the filter, and the count it was made at.
    static OWN: RefCell<Option<(u64, Arc<ParameterFilter>)>> = const { RefCell::new(None) };
}

/// The filter log lines go through now.
///
/// Every thread reads its own copy, made again after a change: this runs
/// several times a request, and a shared lock or count would be written by
/// all threads each time.
#[must_use]
pub fn current() -> Arc<ParameterFilter> {
    // Before the filter: one installed in between is seen by the next call.
    let installed = INSTALLED.load(Ordering::Acquire);
    OWN.try_with(|own| {
        let mut own = own.borrow_mut();
        if let Some((_, filter)) = own.as_ref().filter(|(at, _)| *at == installed) {
            return Arc::clone(filter);
        }
        let filter = Arc::new(shared().as_ref().clone());
        *own = Some((installed, Arc::clone(&filter)));
        filter
    })
    // The thread is ending.
    .unwrap_or_else(|_| shared())
}

/// Runs `f` with [`current`]'s filter.
pub fn with_current<R>(f: impl FnOnce(&ParameterFilter) -> R) -> R {
    f(&current())
}

fn shared() -> Arc<ParameterFilter> {
    slot()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// The names [`add`] was given: part of every filter installed later.
static ADDED: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// Makes `parameters` (`logger.filter_parameters`), or the defaults, the
/// filter of this process, with the names [`add`]ed before. The SQL log shows
/// the same columns' values as `[FILTERED]`.
pub fn install(parameters: Option<&[String]>) {
    let mut filter = parameters.map_or_else(ParameterFilter::default, ParameterFilter::new);
    for name in ADDED
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
    {
        filter.push(name);
    }
    #[cfg(loco_db)]
    {
        static LISTENING: std::sync::Once = std::sync::Once::new();
        LISTENING.call_once(|| {
            loco_orm::exec::set_bind_mask(Some(Arc::new(|name| current().matches(name))));
            loco_orm::exec::set_text_mask(Some(crate::instrumentation::scrub::statement));
            loco_orm::encryption::on_encrypted_attribute_declared(declared);
        });
    }
    set(filter);
}

fn set(filter: ParameterFilter) {
    *slot()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::new(filter);
    INSTALLED.fetch_add(1, Ordering::Release);
    #[cfg(loco_db)]
    loco_orm::exec::bind_mask_changed();
}

/// Adds `name` to the filter, as Rails does for an `encrypts` column.
// Held to the end: two calls at once would otherwise each build a filter
// without the other's name, and the last one set would win.
#[allow(clippy::significant_drop_tightening)]
pub fn add(name: &str) {
    let name = name.to_ascii_lowercase();
    let mut added = ADDED
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !added.contains(&name) {
        added.push(name.clone());
    }
    let mut filter = shared().as_ref().clone();
    if !filter.matches(&name) {
        filter.push(&name);
        set(filter);
    }
}

/// Adds the name of every encrypted column of the app `H`, before anything is
/// logged about a request: those `migrations!` read from the app's source and
/// those of the models in `Hooks::models`.
#[cfg(loco_db)]
pub(crate) fn add_encrypted_columns(hooks: crate::app::object::AnyApp) {
    let mut models = crate::describe::Models::new();
    hooks.models(&mut models);
    hooks
        .migrations()
        .__encrypted()
        .iter()
        .copied()
        .chain(models.list().iter().flat_map(|model| {
            model
                .columns
                .iter()
                .filter(|column| column.encrypted)
                .map(|column| column.name)
        }))
        .for_each(add);
    COMPLETE.store(true, std::sync::atomic::Ordering::Release);
}

/// Whether [`add_encrypted_columns`] ran.
#[cfg(loco_db)]
static COMPLETE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The first use of a model with an encrypted column. Its name is in the
/// filter since boot, unless the model is in a crate whose source
/// `migrations!` does not read.
#[cfg(loco_db)]
fn declared(table: &'static str, column: &'static str) {
    if current().matches(column) {
        return;
    }
    add(column);
    if COMPLETE.load(std::sync::atomic::Ordering::Acquire) {
        tracing::warn!(
            table,
            column,
            "an encrypted column was not filtered from the log until now; list its model in \
             `Hooks::models`, or its name in `logger.filter_parameters`"
        );
    }
}

/// Prints one field for `#[derive(FilteredDebug)]`.
#[doc(hidden)]
pub fn debug_field(
    out: &mut std::fmt::DebugStruct<'_, '_>,
    name: &str,
    sent_as: &str,
    value: &dyn std::fmt::Debug,
) {
    let filter = current();
    if filter.matches(name) || filter.matches(sent_as) {
        out.field(name, &format_args!("{FILTERED}"));
    } else {
        out.field(name, value);
    }
}

/// A wrapper's `Debug`: `name(value)`, with the values of filtered names that
/// `value` prints hidden, whichever `Debug` it has.
pub(crate) fn debug_wrapper(
    f: &mut std::fmt::Formatter<'_>,
    name: &str,
    value: &dyn std::fmt::Debug,
) -> std::fmt::Result {
    let text = if f.alternate() {
        format!("{value:#?}")
    } else {
        format!("{value:?}")
    };
    f.debug_tuple(name)
        .field(&format_args!("{}", current().line(&text)))
        .finish()
}

/// A [`MakeWriter`] whose lines go through the filter before `W` gets them.
#[derive(Debug, Clone, Default)]
pub struct Filtered<W> {
    writer: W,
    listed: bool,
}

impl<W> Filtered<W> {
    /// Filters what goes to `writer`, in the `compact` or `json` format.
    pub const fn new(writer: W) -> Self {
        Self {
            writer,
            listed: false,
        }
    }

    /// Filters the `pretty` format, which lists fields as `name: value`.
    pub const fn pretty(writer: W) -> Self {
        Self {
            writer,
            listed: true,
        }
    }
}

impl<'a, W: MakeWriter<'a>> MakeWriter<'a> for Filtered<W> {
    type Writer = FilteredWriter<W::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        FilteredWriter {
            writer: self.writer.make_writer(),
            listed: self.listed,
            record: false,
        }
    }

    fn make_writer_for(&'a self, meta: &tracing::Metadata<'_>) -> Self::Writer {
        FilteredWriter {
            writer: self.writer.make_writer_for(meta),
            listed: self.listed,
            record: crate::instrumentation::is_record(meta),
        }
    }
}

/// The writer of [`Filtered`]. An event is written in one call, so a value is
/// never split between two.
#[derive(Debug)]
pub struct FilteredWriter<W> {
    writer: W,
    listed: bool,
    /// The event is a request's record, whose JSON was written without secrets.
    record: bool,
}

impl<W: Write> Write for FilteredWriter<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.write_all(data)?;
        Ok(data.len())
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        // The event was not for this log, or is already written.
        if data.is_empty() {
            return Ok(());
        }
        if self.record && data.starts_with(b"{") {
            return self.writer.write_all(data);
        }
        // Lossy only when it has to be: the check alone is much faster.
        let line =
            std::str::from_utf8(data).map_or_else(|_| String::from_utf8_lossy(data), Cow::Borrowed);
        let filter = current();
        let clean = crate::instrumentation::scrub::line(
            &line,
            |line| filter.scan(line, self.listed),
            self.record,
        );
        self.writer.write_all(clean.as_bytes())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

/// Formats `tracing` fields as the default does, with a filtered field's whole
/// value replaced: in text, only here is it known where an unquoted value ends.
#[derive(Debug, Clone, Copy, Default)]
pub struct FilteredFields;

impl<'writer> FormatFields<'writer> for FilteredFields {
    fn format_fields<R: RecordFields>(&self, writer: Writer<'writer>, fields: R) -> fmt::Result {
        let mut visitor = FilteredVisitor {
            inner: DefaultVisitor::new(writer, true),
            filter: current(),
        };
        fields.record(&mut visitor);
        visitor.inner.finish()
    }
}

/// Formats nothing, for a log that never prints the fields of a span.
pub(super) struct NoFields;

impl<'writer> FormatFields<'writer> for NoFields {
    fn format_fields<R: RecordFields>(&self, _: Writer<'writer>, _: R) -> fmt::Result {
        Ok(())
    }
}

struct FilteredVisitor<V> {
    inner: V,
    filter: Arc<ParameterFilter>,
}

impl<V: Visit> Visit for FilteredVisitor<V> {
    fn record_str(&mut self, field: &Field, value: &str) {
        if self.filter.matches(field.name()) {
            self.record_debug(field, &value);
        } else {
            self.inner.record_str(field, value);
        }
    }

    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        if self.filter.matches(field.name()) {
            self.record_debug(field, &value);
        } else {
            self.inner.record_error(field, value);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if self.filter.matches(field.name()) {
            self.inner.record_debug(field, &format_args!("{FILTERED}"));
        } else {
            self.inner.record_debug(field, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// How many values were looked for on this thread.
        pub static LOOKED_FOR: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn only_a_filtered_name_has_its_value_looked_for() {
        LOOKED_FOR.set(0);
        filtered(r#"{"method":"GET","path":"/posts","status":200,"sql":[{"ms":1.5}]}"#);
        assert_eq!(LOOKED_FOR.get(), 0);
        filtered(r#"{"method":"GET","api_token":"abc","status":200}"#);
        assert_eq!(LOOKED_FOR.get(), 1);
    }

    #[test]
    fn a_header_is_matched_as_if_it_had_underscores() {
        let filter = ParameterFilter::default();
        for name in ["x-api-key", "x-csrf-token", "token", "x-Api-Key"] {
            assert!(filter.matches_header(name), "{name}");
        }
        assert!(filter.matches_header(&format!("{}-api-key", "x".repeat(80))));
        for name in ["accept", "x-request-id", "sec-websocket-version"] {
            assert!(!filter.matches_header(name), "{name}");
        }
    }

    #[test]
    fn a_filter_knows_when_it_names_a_field_of_the_request_log() {
        assert!(!ParameterFilter::default().hides_a_record_field());
        for part in ["remote_ip", "ip", "binds", "Duration"] {
            assert!(
                ParameterFilter::new([part]).hides_a_record_field(),
                "{part}"
            );
        }
    }

    #[test]
    fn a_line_with_nothing_to_hide_is_not_copied() {
        let line = r#"{"method":"GET","path":"/posts/1","status":200,"id":"req-1"}"#;
        let measured = allocations_with_the_filter_unchanged(|| {
            assert!(matches!(current().line(line), Cow::Borrowed(_)));
        });
        assert_eq!(measured, 0);

        let line = r#"{"path":"/","token":"abc"}"#;
        let measured = allocations_with_the_filter_unchanged(|| {
            let _ = current().line(line);
        });
        assert_eq!(measured, 1, "the new line only");
    }

    /// Other tests install filters while this one runs, and the next [`current`]
    /// of every thread then makes a new copy: such a run is measured again.
    fn allocations_with_the_filter_unchanged(run: impl Fn()) -> u64 {
        loop {
            let installed = INSTALLED.load(Ordering::Acquire);
            // This thread's copy of the filter is made here.
            let _ = current();
            let measured = allocation_counter::measure(&run);
            if INSTALLED.load(Ordering::Acquire) == installed {
                return measured.count_total;
            }
        }
    }

    #[test]
    fn each_thread_reads_its_own_copy_and_sees_a_name_added_by_another() {
        let here = current();
        let there = std::thread::spawn(current).join().unwrap();
        assert!(!Arc::ptr_eq(&here, &there));

        std::thread::spawn(|| add("added_elsewhere"))
            .join()
            .unwrap();
        assert!(current().matches("added_elsewhere"));
    }

    #[test]
    fn a_name_matches_when_it_holds_a_part_in_any_case() {
        let filter = ParameterFilter::new(["Pass", "ssn", "clé"]);
        for name in ["pass", "userPASSword", "sssn", "SSN", "xclé", "passs"] {
            assert!(filter.matches(name), "{name}");
        }
        assert!(ParameterFilter::new(["x"]).matches("ax"));
        assert!(ParameterFilter::new(["x"]).matches("xa"));
        for name in ["", "pas", "sn", "pa_ss", "cle", "title"] {
            assert!(!filter.matches(name), "{name}");
        }
    }

    fn filtered(line: &str) -> String {
        ParameterFilter::default().line(line).into_owned()
    }

    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn a_name_added_later_hides_the_values_of_a_statement_logged_before() {
        install(None);
        let db = loco_orm::Db::connect("sqlite::memory:").await.unwrap();
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let logged = Arc::clone(&log);
        db.on_statement(move |event| {
            if event.sql().contains("late_column") {
                logged.lock().unwrap().push(event.loggable_binds());
            }
        });
        let read = || async {
            loco_orm::raw::query::<(i64,)>(
                "SELECT 1 FROM (SELECT 1 AS late_column) WHERE late_column = ?",
            )
            .bind(1_i64)
            .one()
            .on(&db)
            .await
            .unwrap();
        };
        read().await;
        add("late_column");
        read().await;
        assert_eq!(
            *log.lock().unwrap(),
            [
                r#"[["late_column", 1]]"#,
                r#"[["late_column", "[FILTERED]"]]"#
            ]
        );
    }

    #[test]
    fn a_value_is_filtered_wherever_its_name_is_written() {
        for (line, want) in [
            (
                "GET /reset?token=abc%20d&page=2 HTTP/1.1",
                "GET /reset?token=[FILTERED]&page=2 HTTP/1.1",
            ),
            ("password=hunter2 ok=1", "password=[FILTERED] ok=1"),
            ("user[password]=a&x=1", "user[password]=[FILTERED]&x=1"),
            (
                "user%5Bpassword%5D=a&x=1",
                "user%5Bpassword%5D=[FILTERED]&x=1",
            ),
            (
                r#"{"apiSecret":"a\"b","n":1}"#,
                r#"{"apiSecret":"[FILTERED]","n":1}"#,
            ),
            (
                r#"{"token":null,"otp":1234}"#,
                r#"{"token":"[FILTERED]","otp":"[FILTERED]"}"#,
            ),
            (
                r#"{"passwords":["a]","b"],"n":{}}"#,
                r#"{"passwords":"[FILTERED]","n":{}}"#,
            ),
            (
                r#"{"body":"{\"password\":\"x y\",\"n\":1}"}"#,
                r#"{"body":"{\"password\":\"[FILTERED]\",\"n\":1}"}"#,
            ),
            (
                r#"Login { password: "a b", n: 1 }"#,
                r#"Login { password: "[FILTERED]", n: 1 }"#,
            ),
            (
                r#"Login { token: Some("a)b"), n: 1 }"#,
                r"Login { token: [FILTERED], n: 1 }",
            ),
            (
                "\u{1b}[3mpassword\u{1b}[0m\u{1b}[2m=\u{1b}[0m\"x\" n=1",
                "\u{1b}[3mpassword\u{1b}[0m\u{1b}[2m=\u{1b}[0m\"[FILTERED]\" n=1",
            ),
        ] {
            assert_eq!(filtered(line), want);
        }
    }

    #[test]
    fn a_cut_off_string_is_filtered_to_the_end() {
        assert_eq!(
            filtered(r#"{"password":"hunter2 and mo"#),
            r#"{"password":"[FILTERED]""#
        );
    }

    #[test]
    fn other_text_is_left_alone() {
        for line in [
            "loco_rs::auth::token_store: ready",
            "encryption: enabled",
            "the token was refused",
            "GET /posts?page=2",
            r#"{"title":"password reset"}"#,
            "é=1 ünï: x",
            "",
        ] {
            assert!(matches!(
                ParameterFilter::default().line(line),
                Cow::Borrowed(same) if same == line
            ));
        }
    }

    #[test]
    fn the_configured_parts_replace_the_defaults() {
        let filter = ParameterFilter::new(["Pin", " "]);
        assert_eq!(filter.line("pin=1 token=2"), "pin=[FILTERED] token=2");
    }

    #[test]
    fn text_after_a_multibyte_value_survives() {
        assert_eq!(filtered("password=é✓ ok"), "password=[FILTERED] ok");
        assert_eq!(filtered("password=\"é✓\" ok"), "password=\"[FILTERED]\" ok");
    }
}
