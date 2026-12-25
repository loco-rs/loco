//! The fields of a span in a `json` log.

use std::{cell::Cell, error::Error, fmt, fmt::Write as _};

use serde::Serialize;
use serde_json::{Map, Value};
use tracing::{
    field::{Field, Visit},
    span::Record,
};
use tracing_subscriber::{
    field::RecordFields,
    fmt::{format::Writer, FormatFields, FormattedFields},
};

/// Room for more than this is not kept for the next span.
const MOST_KEPT: usize = 16 * 1024;

thread_local! {
    /// The room of the last span this thread wrote.
    static ROOM: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
}

/// Writes fields as one JSON object, as `tracing_subscriber`'s `JsonFields`
/// does, without a map of values in between: every request opens a span.
pub struct JsonObject;

impl<'writer> FormatFields<'writer> for JsonObject {
    fn format_fields<R: RecordFields>(
        &self,
        mut writer: Writer<'writer>,
        fields: R,
    ) -> fmt::Result {
        let mut out = ROOM.take();
        out.clear();
        out.push(b'{');
        fields.record(&mut Object { out: &mut out });
        out.push(b'}');
        let written = std::str::from_utf8(&out)
            .map_err(|_| fmt::Error)
            .and_then(|text| writer.write_str(text));
        if out.capacity() <= MOST_KEPT {
            ROOM.set(out);
        }
        written
    }

    /// A field recorded again takes the place of the first.
    fn add_fields(
        &self,
        current: &'writer mut FormattedFields<Self>,
        fields: &Record<'_>,
    ) -> fmt::Result {
        let parsed = |text: &str| serde_json::from_str::<Map<String, Value>>(text);
        let mut added = String::new();
        self.format_fields(Writer::new(&mut added), fields)?;
        if !current.fields.is_empty() {
            let mut all = parsed(&current.fields).map_err(|_| fmt::Error)?;
            all.extend(parsed(&added).map_err(|_| fmt::Error)?);
            added = serde_json::to_string(&all).map_err(|_| fmt::Error)?;
        }
        current.fields = added;
        Ok(())
    }
}

struct Object<'a> {
    out: &'a mut Vec<u8>,
}

impl Object<'_> {
    fn name(&mut self, name: &str) {
        if self.out.last() != Some(&b'{') {
            self.out.push(b',');
        }
        self.string(&name);
        self.out.push(b':');
    }

    fn value<T: Serialize + ?Sized>(&mut self, name: &str, value: &T) {
        self.name(name);
        let from = self.out.len();
        if serde_json::to_writer(&mut *self.out, value).is_err() {
            self.out.truncate(from);
            self.out.extend_from_slice(b"null");
        }
    }

    /// `value` as it prints, in quotes.
    fn string(&mut self, value: &dyn fmt::Display) {
        self.out.push(b'"');
        // Only a value that fails to print fails here: what it wrote stays.
        let _ = write!(Escaped(self.out), "{value}");
        self.out.push(b'"');
    }
}

impl Visit for Object<'_> {
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.value(field.name(), &value);
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.value(field.name(), &value);
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.value(field.name(), &value);
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.value(field.name(), &value);
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.value(field.name(), value);
    }

    fn record_bytes(&mut self, field: &Field, value: &[u8]) {
        self.value(field.name(), value);
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        // What the `log` crate's records say of themselves is on the line.
        if field.name().starts_with("log.") {
            return;
        }
        let name = field.name();
        self.name(name.strip_prefix("r#").unwrap_or(name));
        self.string(&format_args!("{value:?}"));
    }

    fn record_error(&mut self, field: &Field, value: &(dyn Error + 'static)) {
        self.name(field.name());
        self.string(&value);
        let mut sources = Vec::new();
        let mut next = value.source();
        while let Some(source) = next {
            sources.push(source.to_string());
            next = source.source();
        }
        if !sources.is_empty() {
            self.value(&format!("{}.sources", field.name()), &sources);
        }
    }
}

/// The inside of a JSON string.
struct Escaped<'a>(&'a mut Vec<u8>);

impl fmt::Write for Escaped<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let plain = |byte: u8| byte >= b' ' && byte != b'"' && byte != b'\\';
        if text.bytes().all(plain) {
            self.0.extend_from_slice(text.as_bytes());
            return Ok(());
        }
        let quoted = serde_json::to_string(text).map_err(|_| fmt::Error)?;
        self.0
            .extend_from_slice(&quoted.as_bytes()[1..quoted.len() - 1]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tracing_subscriber::{
        fmt::format::JsonFields, layer::Context, layer::SubscriberExt as _, registry::LookupSpan,
        Layer,
    };

    use super::*;

    /// Keeps what `F` made of the last span.
    struct Keeps<F>(F, Arc<Mutex<Value>>);

    impl<F, S> Layer<S> for Keeps<F>
    where
        F: for<'w> FormatFields<'w> + 'static,
        S: tracing::Subscriber + for<'a> LookupSpan<'a>,
    {
        fn on_new_span(
            &self,
            attrs: &tracing::span::Attributes<'_>,
            id: &tracing::span::Id,
            ctx: Context<'_, S>,
        ) {
            let mut fields = FormattedFields::<F>::new(String::new());
            self.0.format_fields(fields.as_writer(), attrs).unwrap();
            *self.1.lock().unwrap() = serde_json::from_str(&fields).unwrap();
            ctx.span(id).unwrap().extensions_mut().insert(fields);
        }

        fn on_record(&self, id: &tracing::span::Id, values: &Record<'_>, ctx: Context<'_, S>) {
            let span = ctx.span(id).unwrap();
            let mut extensions = span.extensions_mut();
            let fields = extensions.get_mut::<FormattedFields<F>>().unwrap();
            self.0.add_fields(fields, values).unwrap();
            *self.1.lock().unwrap() = serde_json::from_str(&fields.fields).unwrap();
        }
    }

    #[test]
    fn writes_what_the_format_of_tracing_subscriber_writes() {
        #[derive(Debug)]
        struct Outer(std::io::Error);
        impl fmt::Display for Outer {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("the \"outer\"")
            }
        }
        impl Error for Outer {
            fn source(&self) -> Option<&(dyn Error + 'static)> {
                Some(&self.0)
            }
        }

        let (ours, theirs) = <(Arc<Mutex<Value>>, Arc<Mutex<Value>>)>::default();
        let subscriber = tracing_subscriber::registry()
            .with(Keeps(JsonObject, ours.clone()))
            .with(Keeps(JsonFields::new(), theirs.clone()));
        let _guard = tracing::subscriber::set_default(subscriber);
        let same = |has: &[&str]| {
            let ours = ours.lock().unwrap().clone();
            assert_eq!(ours, *theirs.lock().unwrap());
            for name in has {
                assert!(!ours[name].is_null(), "{name} in {ours}");
            }
        };

        let error = Outer(std::io::Error::other("the\ncause"));
        let error: &(dyn Error + 'static) = &error;
        let span = tracing::info_span!(
            "all",
            text = "a \"quoted\" \\ line\nand \u{1} ünïcode",
            shown = %"tab\there",
            debugged = ?Some("x\"y"),
            bytes = &[1_u8, 2][..],
            int = -3_i64,
            uint = u64::MAX,
            wide = i128::MAX,
            float = 1.5,
            not_a_number = f64::NAN,
            yes = true,
            r#type = "raw",
            "http.uri" = "/a?b=c",
            error,
            later = tracing::field::Empty,
        );
        same(&[
            "text",
            "shown",
            "debugged",
            "bytes",
            "wide",
            "http.uri",
            "error.sources",
        ]);

        span.record("later", "now");
        span.record("int", 4);
        same(&["later", "int", "text"]);

        let _none = tracing::info_span!("none");
        same(&[]);
    }

    #[test]
    fn a_long_span_does_not_keep_its_room() {
        let long = "x".repeat(MOST_KEPT * 2);
        let kept = Arc::new(Mutex::new(Value::Null));
        let subscriber = tracing_subscriber::registry().with(Keeps(JsonObject, kept));
        tracing::subscriber::with_default(subscriber, || {
            let _span = tracing::info_span!("long", long);
        });
        let room = ROOM.take();
        assert!(room.capacity() <= MOST_KEPT, "{}", room.capacity());
    }
}
