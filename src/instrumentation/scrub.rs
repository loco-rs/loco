//! Hides filtered values in text written by code that does not know the
//! filter: a panic message, an error, a job's last error.
//!
//! Two things are looked for: the names in `logger.filter_parameters`, as in a
//! log line (`token: "abc"`), and the values the running request or job
//! received under those names as they are, which also finds `invalid input
//! syntax for type bigint: "abc"`. A value with a quote or a space in it goes
//! first: behind a name it would be taken to end there, and the rest be left.
//! One that is a word goes after the names, because it may be one of them.
//!
//! A value too long to keep, or in a body too broken to read, cannot be looked
//! for. Then the text of an error is not shown at all, and other text only up
//! to its first quote.

use std::{
    borrow::Cow,
    future::Future,
    ops::Range,
    sync::{PoisonError, RwLock},
};

use serde_json::Value;

use super::{filter, serving, CURRENT};
use crate::logger::filter::FILTERED;

/// A value shorter than this, or a blank one, is only replaced between quotes,
/// unless it has a quote in it: no text ends such a one where it ends.
const SHORT: usize = 4;
/// A value shorter than this is only replaced as a whole word.
const LONG: usize = 8;
/// So much of the start of a value, up to a quote, is the value cut short:
/// PostgreSQL cuts a name to 63 bytes.
const CUT: usize = 16;

/// Stands for the text of an error that may quote a value not known here.
pub(super) const UNREAD: &str =
    "[FILTERED] an error, not shown: the request has a filtered value that is too long to look \
     for, or in a body that cannot be read";

tokio::task_local! {
    /// The values of the filtered arguments of the running job.
    static ARGUMENTS: Option<serving::Listed>;
}

/// The values `params` holds under filtered names, at any depth, the longest
/// first.
pub fn secrets(params: &Value) -> Vec<String> {
    let mut found = Vec::new();
    collect(params, false, &mut found);
    longest_first(found)
}

/// `found` in the order to replace it: a value that holds another goes first.
/// A long word comes in small letters too, as PostgreSQL reads and quotes a
/// name that stands without quotes.
pub(super) fn longest_first(mut found: Vec<String>) -> Vec<String> {
    found.retain(|value| !value.is_empty());
    let folded: Vec<String> = found
        .iter()
        .filter(|value| {
            value.len() >= LONG
                && value.bytes().any(|b| b.is_ascii_uppercase())
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
        .map(|value| value.to_ascii_lowercase())
        .collect();
    found.extend(folded);
    found.sort_unstable_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    found.dedup();
    found
}

/// The credentials the app or its config files have read, the longest first.
static CREDENTIALS: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// The app got hold of a credential: from now on it is a secret everywhere in
/// the process.
pub fn credential_read(value: &str) {
    let value = value.trim();
    let known = |values: &[String]| values.iter().any(|known| known == value);
    if value.is_empty() || known(&CREDENTIALS.read().unwrap_or_else(PoisonError::into_inner)) {
        return;
    }
    let mut credentials = CREDENTIALS.write().unwrap_or_else(PoisonError::into_inner);
    let mut values = std::mem::take(&mut *credentials);
    values.push(value.to_string());
    *credentials = longest_first(values);
}

pub(super) fn collect(value: &Value, hidden: bool, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                collect(value, hidden || filter::is_filtered(name), found);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect(item, hidden, found);
            }
        }
        Value::String(text) if hidden && !text.is_empty() => found.push(text.clone()),
        Value::Number(number) if hidden => found.push(number.to_string()),
        // As serde writes it in an error. `true` alone is no secret.
        Value::Bool(yes) if hidden => found.push(format!("`{yes}`")),
        _ => {}
    }
}

/// Runs a job with `secrets`, the values of its filtered arguments, known to [`text`].
pub fn with_secrets_of_job<F: Future>(
    secrets: Vec<String>,
    job: F,
) -> impl Future<Output = F::Output> {
    let listed = (!secrets.is_empty()).then(|| serving::Listed::new(secrets.into()));
    ARGUMENTS.scope(listed, job)
}

/// `text` without the values of filtered names.
pub fn text(text: &str) -> String {
    owned(text.to_string())
}

/// [`text`] for one that is not needed any more: it is copied only if it
/// names a filtered value.
pub fn owned(mut text: String) -> String {
    with_secrets(|secrets| replace_all(&mut text, secrets, Which::Broken, false));
    let masked = crate::logger::filter::with_current(|filter| match filter.line(&text) {
        Cow::Owned(masked) => Some(masked),
        Cow::Borrowed(_) => None,
    });
    values(masked.unwrap_or(text))
}

/// `clean` without the values the running request or job received under
/// filtered names, and without the credentials the app read.
pub fn values(clean: String) -> String {
    if missed() && !clean.is_empty() {
        return UNREAD.to_string();
    }
    known_in(clean)
}

fn known_in(mut clean: String) -> String {
    with_secrets(|secrets| replace_all(&mut clean, secrets, Which::All, false));
    clean
}

/// [`text`] for a written log line, whose names `scan` looks for. One that is a
/// JSON object stays one. `ours` is the line of the request, whose parts are
/// clean already.
pub fn line(line: &str, scan: impl Fn(&str) -> Cow<'_, str>, ours: bool) -> Cow<'_, str> {
    let json = line.starts_with('{');
    let line = named(line, scan, json);
    if ours || line.contains(UNREAD) || !missed() {
        return line;
    }
    let end = if line.ends_with('\n') { "\n" } else { "" };
    let parsed = json
        .then(|| serde_json::from_str(&line))
        .and_then(Result::ok);
    Cow::Owned(match parsed {
        Some(value) => format!("{}{end}", up_to_quotes(value)),
        // The color of what is cut off ends here.
        None if line.contains('\u{1b}') => format!("{}\u{1b}[0m{end}", up_to_quote(&line)),
        None => format!("{}{end}", up_to_quote(line.trim_end_matches('\n'))),
    })
}

/// Whether the running request sent a value under a filtered name that is not
/// known here. Outside a request it is not asked: the text is then hidden whole,
/// and one odd request would hide the errors of everything else.
fn missed() -> bool {
    CURRENT
        .try_with(|state| state.secrets.missed())
        .unwrap_or_default()
}

/// `text` without what it may quote.
fn up_to_quote(text: &str) -> Cow<'_, str> {
    text.find(['"', '\'', '`'])
        .map_or(Cow::Borrowed(text), |at| {
            Cow::Owned(format!("{}{FILTERED}", &text[..at]))
        })
}

fn up_to_quotes(value: Value) -> Value {
    match value {
        Value::String(text) => Value::String(up_to_quote(&text).into_owned()),
        Value::Array(items) => Value::Array(items.into_iter().map(up_to_quotes).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(name, value)| (name, up_to_quotes(value)))
                .collect(),
        ),
        other => other,
    }
}

/// `text` without the secrets known here and what `scan` finds.
fn named(text: &str, scan: impl Fn(&str) -> Cow<'_, str>, json: bool) -> Cow<'_, str> {
    let mut found = false;
    with_secrets(|secrets| found = found || holds_any(text, secrets, Which::All));
    if !found {
        return scan(text);
    }
    let mut clean = text.to_owned();
    with_secrets(|secrets| replace_all(&mut clean, secrets, Which::Broken, json));
    clean = scan(&clean).into_owned();
    with_secrets(|secrets| replace_all(&mut clean, secrets, Which::Words, json));
    Cow::Owned(clean)
}

/// A statement without the secrets known here that a quote or a space could
/// make look like more than one value, and without those that stand where a
/// name does; `None` when it has none. Any other is inside its literal, where
/// it is hidden with it.
#[cfg(loco_db)]
pub fn statement(sql: &str) -> Option<String> {
    let mut found = false;
    with_secrets(|secrets| {
        found = found
            || holds_any(sql, secrets, Which::Broken)
            || secrets
                .iter()
                .any(|secret| Which::Words.takes(secret) && is_name(sql, secret));
    });
    found.then(|| {
        let mut clean = sql.to_owned();
        with_secrets(|secrets| {
            replace_all(&mut clean, secrets, Which::Broken, false);
            for secret in secrets {
                if Which::Words.takes(secret) && is_name(&clean, secret) {
                    replace(&mut clean, secret, false);
                }
            }
        });
        clean
    })
}

/// Whether `secret` stands in `sql` outside a literal.
#[cfg(loco_db)]
fn is_name(sql: &str, secret: &str) -> bool {
    let quote = |byte: &u8| matches!(byte, b'"' | b'\'');
    let bytes = sql.as_bytes();
    // The quotes next to a match are looked for from where the last ones were.
    let (mut read, mut before, mut after) = (0, None, 0);
    sql.match_indices(secret).any(|(at, _)| {
        let end = at + secret.len();
        before = bytes[read..at].iter().rev().copied().find(quote).or(before);
        read = at;
        if after < end {
            after = bytes[end..]
                .iter()
                .position(quote)
                .map_or(bytes.len(), |next| end + next);
        }
        let in_literal = before == Some(b'\'') && bytes.get(after) == Some(&b'\'');
        !in_literal && stands_alone(&sql[..at], secret, &sql[end..])
    })
}

/// A piece of JSON, a whole value, without the values of filtered names and
/// the secrets known here. It stays JSON.
pub(super) fn written(json: &str) -> Cow<'_, str> {
    let filter = crate::logger::filter::current();
    named(json, |json| filter.scan(json, false), true)
}

/// [`values`] in every string and number of `value`.
pub(super) fn json(value: Value) -> Value {
    let clean = json_known(value);
    if missed() {
        return up_to_quotes(clean);
    }
    clean
}

fn json_known(value: Value) -> Value {
    match value {
        Value::String(text) => {
            let mut known = false;
            with_secrets(|secrets| known = known || secrets.contains(&text));
            Value::String(if known {
                FILTERED.to_string()
            } else {
                known_in(text)
            })
        }
        Value::Number(number) => {
            let text = number.to_string();
            let mut known = false;
            with_secrets(|secrets| known = known || secrets.contains(&text));
            if known {
                Value::String(FILTERED.to_string())
            } else {
                Value::Number(number)
            }
        }
        Value::Array(items) => Value::Array(items.into_iter().map(json_known).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(name, value)| (name, json_known(value)))
                .collect(),
        ),
        other => other,
    }
}

/// `f` on each list of values known to be secret here. Outside a request and a
/// job, those of every one that runs now: a thread of `spawn_blocking` does not
/// know for which it works.
fn with_secrets(mut f: impl FnMut(&[String])) {
    let job =
        ARGUMENTS.try_with(|secrets| f(secrets.as_ref().map_or(&[], |listed| listed.secrets())));
    let request = CURRENT.try_with(|state| state.secrets.with(&mut f));
    if job.is_err() && request.is_err() {
        serving::each(&mut f);
    }
    if let Ok(credentials) = CREDENTIALS.try_read()
        && !credentials.is_empty()
    {
        f(&credentials);
    }
}

/// `text` without the values of filtered names and of the filtered members of
/// `params`.
pub fn text_about(text: &str, params: &Value) -> String {
    let secrets = secrets(params);
    let mut clean = text.to_owned();
    replace_all(&mut clean, &secrets, Which::Broken, false);
    clean = filter_names(&clean);
    replace_all(&mut clean, &secrets, Which::Words, false);
    clean
}

fn filter_names(text: &str) -> String {
    crate::logger::filter::current().line(text).into_owned()
}

/// Whether `Debug` and JSON write `secret` inside a string as it is.
fn is_plain(secret: &str) -> bool {
    secret
        .bytes()
        .all(|b| matches!(b, b' '..=b'~') && !matches!(b, b'"' | b'`' | b'\\'))
}

/// Which of the secrets to look for.
#[derive(Clone, Copy, PartialEq)]
enum Which {
    All,
    /// Those that hold more than a word, so that part of one can be taken for
    /// the whole.
    Broken,
    Words,
}

impl Which {
    fn takes(self, secret: &str) -> bool {
        let is_word = || {
            secret
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        };
        match self {
            Self::All => true,
            Self::Broken => !is_word(),
            Self::Words => is_word(),
        }
    }
}

/// `secret` as it is, and as `Debug` or JSON writes it inside a string, also
/// one that is itself in a string (`error.details` of a wrapped message). Each
/// also as SQL writes it, with its quotes doubled.
fn forms(secret: &str) -> Vec<String> {
    let mut forms = vec![secret.to_string()];
    for quote in ['\'', '"', '`'] {
        if secret.contains(quote) {
            forms.push(secret.replace(quote, &format!("{quote}{quote}")));
        }
    }
    // Twice: a string in a string.
    for at in 0..forms.len() * 3 {
        let Some(form) = forms.get(at) else { break };
        for quoted in [format!("{form:?}"), Value::from(form.as_str()).to_string()] {
            let escaped = &quoted[1..quoted.len() - 1];
            if !forms.iter().any(|known| known == escaped) {
                forms.push(escaped.to_string());
            }
        }
    }
    // The most escaped first: it holds the others.
    forms.sort_by_key(|form| std::cmp::Reverse(form.len()));
    forms
}

/// The longest part of `secret` that all its [`forms`] have as it is: a text
/// without it has none of them, which is far cheaper to find out.
fn core(secret: &str) -> &str {
    secret
        .split(|c: char| !matches!(c, ' '..='~') || matches!(c, '"' | '\'' | '`' | '\\'))
        .max_by_key(|part| part.len())
        .unwrap_or_default()
}

/// Where `text` has a long value only up to a quote, cut short by what wrote
/// it, as one of the [`forms`] of `secret`.
fn cut(text: &str, form: &str, json: bool) -> Vec<Range<usize>> {
    let head = form.floor_char_boundary(CUT);
    if form.len() <= CUT || !text.contains(&form[..head]) {
        return Vec::new();
    }
    let (bytes, kept) = (text.as_bytes(), kept(form, json));
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut slashes = 0;
    each_start(form.as_bytes(), bytes, |at, same| {
        let escaped = slashes % 2 == 1;
        slashes = if bytes[at] == b'\\' { slashes + 1 } else { 0 };
        if same < head || json && escaped || found.last().is_some_and(|last| at < last.end) {
            return;
        }
        let same = form.floor_char_boundary(same);
        // The quote that ends the text can also be the next of the value.
        let ends =
            matches!(bytes.get(at + same), Some(b'"' | b'\\')) || form[..same].ends_with('"');
        if ends && kept[same] >= CUT / 2 {
            found.push(at..at + kept[same]);
        }
    });
    found
}

/// For each length of a start of `form`, how much of it is the value: without
/// the quotes at its end and the backslashes before them. 0 with `json` when a
/// JSON string cannot hold that as it is written.
fn kept(form: &str, json: bool) -> Vec<usize> {
    let bytes = form.as_bytes();
    let whole = if json {
        in_json(bytes)
    } else {
        vec![true; bytes.len() + 1]
    };
    let (mut kept, mut without_slashes) = (vec![0], vec![0]);
    for (at, byte) in bytes.iter().enumerate() {
        let end = at + 1;
        without_slashes.push(if *byte == b'\\' {
            without_slashes[at]
        } else {
            end
        });
        kept.push(if *byte == b'"' {
            kept[at]
        } else {
            without_slashes[end]
        });
    }
    for length in &mut kept {
        if !whole[*length] {
            *length = 0;
        }
    }
    kept
}

/// For each length of a start of `text`, whether a JSON string can hold it as
/// it is written.
fn in_json(text: &[u8]) -> Vec<bool> {
    let mut whole = vec![false; text.len() + 1];
    let mut at = 0;
    loop {
        whole[at] = true;
        at += match text.get(at) {
            None | Some(b'"' | ..=0x1f) => return whole,
            Some(b'\\') => match text.get(at + 1) {
                Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => 2,
                Some(b'u')
                    if text
                        .get(at + 2..at + 6)
                        .is_some_and(|code| code.iter().all(u8::is_ascii_hexdigit)) =>
                {
                    6
                }
                _ => return whole,
            },
            Some(_) => 1,
        };
    }
}

/// Gives each place of `text` with how much of the start of `wanted` stands
/// there. It reads each byte about once, however much of either repeats: a
/// request can send a value that is long and all the same.
fn each_start(wanted: &[u8], text: &[u8], mut place: impl FnMut(usize, usize)) {
    fn walk(
        wanted: &[u8],
        text: &[u8],
        known: &mut Vec<usize>,
        own: bool,
        place: &mut impl FnMut(usize, usize),
    ) {
        // `text[from..to]` is the start of `wanted` that reaches furthest.
        let (mut from, mut to) = (0, 0);
        for at in usize::from(own)..text.len() {
            let mut same = if at < to {
                known[at - from].min(to - at)
            } else {
                0
            };
            if at + same >= to {
                while same < wanted.len() && text.get(at + same) == Some(&wanted[same]) {
                    same += 1;
                }
                (from, to) = (at, at + same);
            }
            if own {
                known.push(same);
            } else {
                place(at, same);
            }
        }
    }
    let mut known = vec![wanted.len()];
    walk(wanted, wanted, &mut known, true, &mut place);
    walk(wanted, text, &mut known, false, &mut place);
}

/// Whether a start of `secret`, in any of its [`forms`], is in `text`. Those of
/// a whole long value are much to write for each line.
fn may_be_cut(text: &str, secret: &str) -> bool {
    if secret.len() <= CUT || !text.contains(core(&secret[..secret.floor_char_boundary(CUT)])) {
        return false;
    }
    // Enough for the start of a form to be the whole of what `cut` looks for.
    let start = &secret[..secret.floor_char_boundary(2 * CUT)];
    forms(start)
        .iter()
        .any(|form| text.contains(&form[..form.floor_char_boundary(CUT)]))
}

/// A text with what is percent-encoded in it decoded, and where each byte of it
/// was. A `+` is a space here.
struct Decoded {
    bytes: Vec<u8>,
    places: Vec<usize>,
}

impl Decoded {
    fn new(text: &str) -> Self {
        let text = text.as_bytes();
        let hex = |at: usize| char::from(*text.get(at)?).to_digit(16);
        let (mut bytes, mut places) = (Vec::new(), Vec::new());
        let mut at = 0;
        while let Some(&byte) = text.get(at) {
            places.push(at);
            let code = hex(at + 1)
                .zip(hex(at + 2))
                .and_then(|(high, low)| u8::try_from(high * 16 + low).ok())
                .filter(|_| byte == b'%');
            at += if code.is_some() { 3 } else { 1 };
            bytes.push(code.unwrap_or(byte));
        }
        places.push(at);
        plus_as_space(&mut bytes);
        Self { bytes, places }
    }

    /// Where `secret` stands with some of it encoded, whatever it is and in
    /// either case. Of a secret that has a `%` itself, that may not be encoded.
    fn find(&self, secret: &str) -> Vec<Range<usize>> {
        let mut plain = secret.as_bytes().to_vec();
        plus_as_space(&mut plain);
        let mut found = self.find_bytes(&plain);
        if secret.contains('%') {
            found.extend(self.find_bytes(&Self::new(secret).bytes));
            found.sort_unstable_by_key(|at| at.start);
            let mut end = 0;
            found.retain(|at| {
                let apart = at.start >= end;
                end = if apart { at.end } else { end };
                apart
            });
        }
        found
    }

    fn find_bytes(&self, secret: &[u8]) -> Vec<Range<usize>> {
        let mut found: Vec<Range<usize>> = Vec::new();
        if secret.is_empty() || secret.len() > self.bytes.len() {
            return found;
        }
        each_start(secret, &self.bytes, |at, same| {
            if same < secret.len() {
                return;
            }
            let place = self.places[at]..self.places[at + same];
            let apart = found.last().is_none_or(|last| place.start >= last.end);
            if place.len() > same && apart {
                found.push(place);
            }
        });
        found
    }
}

fn plus_as_space(bytes: &mut [u8]) {
    for byte in bytes {
        if *byte == b'+' {
            *byte = b' ';
        }
    }
}

fn holds_any(text: &str, secrets: &[String], which: Which) -> bool {
    let mut secrets = secrets
        .iter()
        .filter(|secret| which.takes(secret))
        .peekable();
    if secrets.peek().is_none() {
        return false;
    }
    let decoded = text.contains('%').then(|| Decoded::new(text));
    secrets.any(|secret| {
        let in_forms = |found: &dyn Fn(&str) -> bool| {
            if is_plain(secret) {
                found(secret)
            } else {
                forms(secret).iter().any(|form| found(form))
            }
        };
        decoded
            .as_ref()
            .is_some_and(|text| !text.find(secret).is_empty())
            || may_hold(text, secret) && in_forms(&|form| text.contains(form))
            || may_be_cut(text, secret) && in_forms(&|form| !cut(text, form, false).is_empty())
    })
}

/// Whether `text` can have one of the [`forms`] of `secret`, whole.
fn may_hold(text: &str, secret: &str) -> bool {
    text.len() >= secret.len() && text.contains(core(secret))
}

fn replace_all(text: &mut String, secrets: &[String], which: Which, json: bool) {
    for secret in secrets.iter().filter(|secret| which.takes(secret)) {
        if text.contains('%') {
            let found = Decoded::new(text).find(secret);
            hide(text, &found);
        }
        if is_plain(secret) {
            replace(text, secret, json);
        } else if may_hold(text, secret) {
            for form in forms(secret) {
                // As it is, it is not in a string of the JSON, but could run over
                // the end of one.
                if !json || in_json(form.as_bytes()).ends_with(&[true]) {
                    replace(text, &form, json);
                }
            }
        }
        if may_be_cut(text, secret) {
            let forms = if is_plain(secret) {
                vec![secret.clone()]
            } else {
                forms(secret)
            };
            for form in forms {
                let found = cut(text, &form, json);
                hide(text, &found);
            }
        }
    }
}

/// Replaces the places `found` of `text`, which are in order and apart.
fn hide(text: &mut String, found: &[Range<usize>]) {
    if found.is_empty() {
        return;
    }
    let mut clean = String::with_capacity(text.len());
    let mut from = 0;
    for at in found {
        clean.push_str(&text[from..at.start]);
        clean.push_str(FILTERED);
        from = at.end;
    }
    clean.push_str(&text[from..]);
    *text = clean;
}

/// Replaces `secret` in `text`; with `json`, `text` is a JSON object and
/// stays one.
fn replace(text: &mut String, secret: &str, json: bool) {
    if !text.contains(secret) {
        return;
    }
    let mut clean = String::with_capacity(text.len());
    let mut from = 0;
    let mut strings = Strings::default();
    for (at, _) in text.match_indices(secret) {
        let (before, after) = (&text[..at], &text[at + secret.len()..]);
        let quoted = !json || strings.open_at(text.as_bytes(), at);
        let mark = if quoted { "" } else { "\"" };
        let fits = if quoted {
            // A member's name stays.
            !(json && before.ends_with('"') && after.starts_with("\":"))
                // Nor is it what a backslash escapes.
                && strings.at <= at
                && stands_alone(before, secret, after)
        } else {
            before.ends_with([':', ',', '[']) && after.starts_with([',', '}', ']'])
        };
        if fits {
            clean.push_str(&text[from..at]);
            clean.push_str(mark);
            clean.push_str(FILTERED);
            clean.push_str(mark);
            from = at + secret.len();
        }
    }
    clean.push_str(&text[from..]);
    *text = clean;
}

/// Follows where the strings of a JSON text open and close.
#[derive(Default)]
struct Strings {
    at: usize,
    open: bool,
}

impl Strings {
    fn open_at(&mut self, text: &[u8], to: usize) -> bool {
        while self.at < to {
            match text[self.at] {
                b'\\' if self.open => self.at += 1,
                b'"' => self.open = !self.open,
                _ => {}
            }
            self.at += 1;
        }
        self.open
    }
}

fn stands_alone(before: &str, secret: &str, after: &str) -> bool {
    let (left, right) = (before.chars().next_back(), after.chars().next());
    let length = secret.chars().count();
    let blank = secret.trim().is_empty();
    if length >= LONG && !blank {
        return true;
    }
    if secret.contains(['\'', '"', '`', '\\']) && secret.contains(char::is_alphanumeric) {
        return true;
    }
    if length < SHORT || blank {
        return matches!(left, Some('"' | '\'' | '`'))
            && matches!(right, Some('"' | '\'' | '`' | '\\'));
    }
    !left.is_some_and(char::is_alphanumeric) && !right.is_some_and(char::is_alphanumeric)
}

/// The message a panic was raised with.
pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> Option<&str> {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
}

/// Makes the process print a panic without the values of filtered names. A
/// panic that holds none goes to the hook already set, unchanged; one that
/// holds some is printed here, because a hook can only be given the raw text.
pub fn filter_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let Some(message) = panic_message(info.payload()) else {
                return previous(info);
            };
            let clean = text(message);
            if clean == message {
                return previous(info);
            }
            let thread = std::thread::current();
            let at = info
                .location()
                .map_or(Cow::Borrowed("unknown location"), |at| {
                    Cow::Owned(at.to_string())
                });
            let backtrace = std::backtrace::Backtrace::capture();
            let trace = match backtrace.status() {
                std::backtrace::BacktraceStatus::Captured => {
                    format!("\nstack backtrace:\n{backtrace}")
                }
                _ => String::new(),
            };
            crate::say::say_err!(
                "\nthread '{}' panicked at {at}:\n{clean}{trace}",
                thread.name().unwrap_or("<unnamed>")
            );
        }));
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_value_with_a_quote_leaves_a_json_line_whole() {
        for secret in [
            "on\"", "open\"", "n\\", "\"},", "a'b", "a\nb", ",\"b\":", "nseason",
        ] {
            let line =
                json!({ "a": format!("\nseason open {secret}"), "b": "open\n", "c": secret });
            let mut line = line.to_string();
            replace_all(&mut line, &[secret.to_string()], Which::All, true);
            let read: Value = serde_json::from_str(&line).expect(&line);
            assert_eq!(read["b"], "open\n", "{line}");
            assert_eq!(read["c"], FILTERED, "{line}");
        }
    }

    #[test]
    fn debug_output_loses_the_values_of_filtered_names() {
        let clean = filter_names(
            "unexpected Params { name: \"ann\", otp: 123456, token: Token { value: \"t-1\" }, \
             nested: Inner { password: Some(\"p-1\"), page: 2 } }",
        );
        for secret in ["123456", "t-1", "p-1"] {
            assert!(!clean.contains(secret), "{clean}");
        }
        assert!(clean.contains("name: \"ann\""), "{clean}");
        assert!(clean.contains("page: 2"), "{clean}");

        let clean = filter_names("Params {\n    otp: 123456,\n    page: 2,\n}");
        assert!(!clean.contains("123456"), "{clean}");
        assert!(clean.contains("page: 2"), "{clean}");
    }

    #[test]
    fn prose_stays() {
        let text = "token: missing, or the secret is wrong";
        assert_eq!(filter_names(text), text);
    }

    #[test]
    fn values_are_replaced_where_no_name_is_near() {
        let params = json!({
            "secret": "abc-marker-1",
            "pages": [{ "token": "t0k3" }, { "pin_token": 42 }],
            "title": "hello world",
        });
        assert_eq!(
            text_about(
                "bigint: \"abc-marker-1\" t0k3 at0k3b 42 \"42\" hello world",
                &params
            ),
            "bigint: \"[FILTERED]\" [FILTERED] at0k3b 42 \"[FILTERED]\" hello world"
        );
    }

    #[test]
    fn a_blank_value_is_replaced_between_quotes() {
        for blank in [" ", "   ", "\t\t", "\n", "            "] {
            let params = json!({ "password": blank });
            let text = format!("got {blank:?} or `{blank}`,{blank}no{blank}{blank}more");
            assert_eq!(
                text_about(&text, &params),
                format!("got \"[FILTERED]\" or `[FILTERED]`,{blank}no{blank}{blank}more")
            );
        }
    }

    #[test]
    fn an_escaped_value_is_found() {
        assert_eq!(
            text_about(
                r#"got "a\"quoted\"one""#,
                &json!({ "secret": "a\"quoted\"one" })
            ),
            r#"got "[FILTERED]""#
        );
        let secret = "it's \"9\"\n";
        let nested = format!("{:?}", format!("Message({secret:?})"));
        assert_eq!(
            text_about(&nested, &json!({ "secret": secret })),
            r#""Message(\"[FILTERED]\")""#
        );
    }

    /// The short way for a plain secret finds what the long one would.
    #[test]
    fn a_plain_secret_has_one_form() {
        for secret in ["s3cret~value", "two words", "a.b/c+d=="] {
            assert!(is_plain(secret));
            assert_eq!(forms(secret), [secret]);
        }
        for secret in ["a\"b", "a\\b", "a\nb", "\u{7f}", "caf\u{e9}"] {
            assert!(!is_plain(secret), "{secret:?}");
        }
    }

    /// As the database writes a value that stands where it reads a name.
    #[test]
    fn a_value_written_as_a_name_is_found() {
        for secret in [
            "Kq7\"mZ-canary-one".to_string(),
            "a`b'c\"d-canary".to_string(),
            "CanaryInCapitals".to_string(),
            "zq8-".repeat(20),
            "zq8\"".repeat(20),
            "zq8\u{e9}".repeat(20),
            "zq8\\".repeat(20),
        ] {
            let params = json!({ "password": secret });
            let name = secret.replace('"', "\"\"");
            let end = secret.floor_char_boundary(63);
            let short = &secret[..end];
            let mut texts = vec![
                format!("SELECT \"{name}\" FROM notes"),
                format!("column \"{short}\" does not exist"),
            ];
            if secret.bytes().all(|b| b.is_ascii_alphanumeric()) {
                let small = secret.to_ascii_lowercase();
                texts.push(format!("column \"{small}\" does not exist"));
            }
            for text in texts {
                let kept = |clean: &str| {
                    clean.to_lowercase().matches("zq8").count()
                        + clean.to_lowercase().matches("canary").count()
                };
                for text in [text.clone(), format!("{text:?}")] {
                    let clean = text_about(&text, &params);
                    assert_eq!(kept(&clean), 0, "{clean}");
                    let mut line = json!({ "error": text, "next": "n" }).to_string();
                    replace_all(&mut line, &secrets(&params), Which::All, true);
                    assert_eq!(kept(&line), 0, "{line}");
                    let read: Value = serde_json::from_str(&line).expect(&line);
                    assert_eq!(read["next"], "n", "{line}");
                }
            }
        }
    }

    #[test]
    fn an_encoded_value_is_found() {
        for (secret, text, clean) in [
            ("two words", "?q=two%20words&b", "?q=[FILTERED]&b"),
            ("two words!", "?q=two+words%21", "?q=[FILTERED]"),
            (
                "a+b/c==",
                "a%2Bb%2fc%3D%3d a%2Bb%2Fc==",
                "[FILTERED] [FILTERED]",
            ),
            ("a%2Fb\"c", "a%2Fb%22c a%252Fb%22c", "[FILTERED] [FILTERED]"),
            ("caf\u{e9}-one", "caf%C3%A9-one%", "[FILTERED]%"),
            // The place with the `%` starts inside one without.
            ("xxxx", "xxxxx%78", "xx[FILTERED]"),
            ("two words", "100% of two word%", "100% of two word%"),
        ] {
            let mut found = text.to_string();
            replace_all(&mut found, &[secret.to_string()], Which::All, false);
            assert_eq!(found, clean);
            let holds = holds_any(text, &[secret.to_string()], Which::All);
            assert_eq!(holds, text != clean, "{text}");
        }
    }

    #[test]
    fn the_start_of_a_form_is_measured_at_every_place() {
        for (wanted, text) in [
            ("aabaa", "aabaabaaabaax"),
            ("aaaa", "aaaaaaab"),
            ("abab", "xababab"),
        ] {
            let mut found = Vec::new();
            each_start(wanted.as_bytes(), text.as_bytes(), |at, same| {
                found.push((at, same));
            });
            let slow: Vec<_> = (0..text.len())
                .map(|at| {
                    let pairs = text[at..].bytes().zip(wanted.bytes());
                    (at, pairs.take_while(|(a, b)| a == b).count())
                })
                .collect();
            assert_eq!(found, slow);
        }
    }

    #[test]
    fn what_json_holds_is_what_serde_reads() {
        for text in [
            r#"a\"b"#,
            r#"a\\"#,
            r"\u00e9\u00",
            "a\nb",
            "a\"b",
            r"\x",
            "caf\u{e9}",
            "",
        ] {
            let whole = in_json(text.as_bytes());
            for (end, whole) in whole.iter().enumerate() {
                if text.is_char_boundary(end) {
                    let read = format!("\"{}\"", &text[..end]);
                    let read = serde_json::from_str::<serde::de::IgnoredAny>(&read);
                    assert_eq!(read.is_ok(), *whole, "{}", &text[..end]);
                }
            }
        }
    }

    /// A long value that is all the same is found as fast as any other: what
    /// reads it again from each of its places takes minutes here.
    #[test]
    fn a_long_value_that_repeats_takes_no_longer() {
        let started = std::time::Instant::now();
        for part in ["x", "\\", "\"", "%", " ", "%41", "\\\"", "'", "\u{e9}"] {
            let secret = part.repeat(300_000 / part.len());
            let params = json!({ "password": secret });
            let cut = &secret[..secret.floor_char_boundary(secret.len() - 7)];
            for text in [
                format!("value \"{secret}\" is too long"),
                format!("value {cut:?} is too long"),
                format!("value {cut}"),
                format!("{:?}", format!("value \"{cut}\"")),
            ] {
                text_about(&text, &params);
                let line = json!({ "error": text, "next": "n" }).to_string();
                let clean = named(&line, |line| Cow::Borrowed(line), true);
                let read: Value = serde_json::from_str(&clean).expect("json");
                assert_eq!(read["next"], "n");
                #[cfg(loco_db)]
                is_name(&text, part);
            }
        }
        let took = started.elapsed();
        assert!(took.as_secs() < 30, "{took:?}");
    }

    #[test]
    fn a_json_line_stays_json() {
        let mut line =
            r#"{"action":"action","ms":1234.5,"code":1234,"codes":[1234],"text":"a \"1234\" b"}"#
                .to_string();
        replace_all(
            &mut line,
            &["action".to_string(), "1234".to_string()],
            Which::All,
            true,
        );
        assert_eq!(
            line,
            r#"{"action":"[FILTERED]","ms":1234.5,"code":"[FILTERED]","codes":["[FILTERED]"],"text":"a \"[FILTERED]\" b"}"#
        );
        serde_json::from_str::<Value>(&line).expect("json");
    }

    #[test]
    fn a_text_with_nothing_to_hide_is_not_copied() {
        let plain = "could not read the page: not found".to_string();
        let mut kept = String::new();
        // In a job of its own: outside one, the secrets of the requests of
        // other tests are looked for too.
        let counted = ARGUMENTS.sync_scope(None, || {
            // A thread's first use copies the filter for it.
            owned(String::new());
            allocation_counter::measure(|| kept = owned(plain))
        });
        assert_eq!(counted.count_total, 0);
        assert_eq!(kept, "could not read the page: not found");
        for named in [
            "Params { otp: 123456, page: 2 }",
            "nothing",
            "otp: 1 otp: 2",
        ] {
            assert_eq!(owned(named.to_string()), text(named));
        }
    }

    #[test]
    fn a_plain_secret_is_looked_for_without_a_copy() {
        let secrets = ["abc-marker-1".to_string()];
        let counted = allocation_counter::measure(|| {
            assert!(!holds_any("GET /posts/1", &secrets, Which::All));
            assert!(holds_any("GET /posts/abc-marker-1", &secrets, Which::All));
        });
        assert_eq!(counted.count_total, 0);
    }
}
