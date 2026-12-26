//! The fields of the span of a request or a job, written when a line needs them.
//!
//! Every request and every job opens a span, for the lines the app writes
//! meanwhile to say which one they are of. Most have no such line, so where the
//! subscriber is Loco's own the span keeps what its fields are made of, and
//! the first line inside it writes them.

use std::{borrow::Cow, fmt::Display, marker::PhantomData, sync::Arc};

use axum::{
    extract::{MatchedPath, OriginalUri, Request},
    http::{header::USER_AGENT, HeaderValue, Method, Uri, Version},
};
use tracing::{
    dispatcher::get_default,
    field::{debug, display, DebugValue, DisplayValue, Value},
    span::Record,
    Span, Subscriber,
};
use tracing_subscriber::{
    fmt::{FmtContext, FormatFields, FormattedFields},
    registry::LookupSpan,
    Layer, Registry,
};

use crate::{
    controller::middleware::request_id::LocoRequestId, environment::Environment,
    instrumentation::filter::uri_text,
};

const REQUEST: &str = "http-request";
const JOB: &str = "perform.job";

/// Marks a subscriber whose every output writes the fields a span kept
/// ([`write`]), and whose filter asks for none.
pub struct LateFields;

impl<S: Subscriber> Layer<S> for LateFields {}

/// What the fields of a request's span are made of.
struct Kept {
    method: Method,
    uri: Uri,
    pattern: Option<MatchedPath>,
    version: Version,
    user_agent: Option<HeaderValue>,
    environment: Option<Environment>,
    request_id: Option<LocoRequestId>,
}

/// What the fields of a job's span are made of.
struct KeptJob {
    job: &'static str,
    job_id: JobId,
    request_id: Option<Arc<str>>,
}

/// The id of a job; a UUID, which most are, without an allocation.
enum JobId {
    Uuid([u8; UUID]),
    Other(Box<str>),
}

/// How long a UUID is as text.
const UUID: usize = 36;

impl JobId {
    fn new(id: &str) -> Self {
        id.as_bytes()
            .try_into()
            .map_or_else(|_| Self::Other(id.into()), Self::Uuid)
    }

    fn get(&self) -> &str {
        match self {
            Self::Uuid(id) => std::str::from_utf8(id).unwrap_or_default(),
            Self::Other(id) => id,
        }
    }
}

/// Says that the outputs whose fields are `N`'s have them.
struct Written<N>(PhantomData<fn(N)>);

impl Kept {
    fn of(req: &Request) -> Self {
        let ext = req.extensions();
        Self {
            method: req.method().clone(),
            uri: ext
                .get::<OriginalUri>()
                .map_or_else(|| req.uri(), |original| &original.0)
                .clone(),
            pattern: ext.get().cloned(),
            version: req.version(),
            user_agent: req.headers().get(USER_AGENT).cloned(),
            environment: ext.get().cloned(),
            request_id: ext.get().cloned(),
        }
    }

    fn fields(&self) -> Fields<'_> {
        Fields {
            method: display(&self.method),
            uri: display(uri_text(&self.uri, self.pattern.as_ref())),
            version: debug(self.version),
            user_agent: display(
                self.user_agent
                    .as_ref()
                    .and_then(|agent| agent.to_str().ok())
                    .unwrap_or(""),
            ),
            environment: display(match &self.environment {
                Some(environment) => environment,
                None => &"",
            }),
            request_id: display(
                self.request_id
                    .as_ref()
                    .map_or("req-id-none", |id| id.get()),
            ),
        }
    }
}

struct Fields<'a> {
    method: DisplayValue<&'a Method>,
    uri: DisplayValue<Cow<'a, str>>,
    version: DebugValue<Version>,
    user_agent: DisplayValue<&'a str>,
    environment: DisplayValue<&'a dyn Display>,
    request_id: DisplayValue<&'a str>,
}

/// The span of a request.
pub fn request_span(req: &Request) -> Span {
    let kept = Kept::of(req);
    let late = is_late();
    let now = (!late).then(|| kept.fields());
    let now = now.as_ref();
    // `write` has the fields in this order too.
    let span = tracing::error_span!(
        "http-request",
        "http.method" = now.map(|f| &f.method),
        "http.uri" = now.map(|f| &f.uri),
        "http.version" = now.map(|f| &f.version),
        "http.user_agent" = now.map(|f| &f.user_agent),
        "environment" = now.map(|f| &f.environment),
        request_id = now.map(|f| &f.request_id),
    );
    if late {
        keep(&span, kept);
    }
    span
}

/// The span of a job, which the request `request_id` led to.
pub fn job_span(job: &'static str, job_id: &str, request_id: Option<&Arc<str>>) -> Span {
    let late = is_late();
    // `write` has the fields in this order too.
    let span = tracing::error_span!(
        "perform.job",
        job = (!late).then_some(job),
        job_id = (!late).then_some(job_id),
        request_id = request_id.filter(|_| !late).map(|id| &**id),
        otel.kind = (!late).then_some(CONSUMER),
    );
    if late {
        let kept = KeptJob {
            job,
            job_id: JobId::new(job_id),
            request_id: request_id.cloned(),
        };
        keep(&span, kept);
    }
    span
}

const CONSUMER: &str = "consumer";

fn is_late() -> bool {
    get_default(tracing::Dispatch::is::<LateFields>)
}

fn keep<T: Send + Sync + 'static>(span: &Span, kept: T) {
    span.with_subscriber(|(id, to)| {
        if let Some(span) = to.downcast_ref::<Registry>().and_then(|all| all.span(id)) {
            span.extensions_mut().insert(kept);
        }
    });
}

/// Writes the fields that the spans around `ctx`'s event kept.
pub fn write<S, N>(ctx: &FmtContext<'_, S, N>)
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    for span in ctx.event_scope().into_iter().flatten() {
        if !matches!(span.name(), REQUEST | JOB) {
            continue;
        }
        let mut ext = span.extensions_mut();
        if ext.get_mut::<Written<N>>().is_some() {
            continue;
        }
        // Out of the extensions while what they are made of is read there.
        let Some(mut text) = ext.remove::<FormattedFields<N>>() else {
            continue;
        };
        let mut add = |values: &[(&str, &dyn Value)]| {
            // What the app recorded meanwhile stays.
            let recorded = !matches!(text.fields.as_str(), "" | "{}");
            let values: Vec<_> = values
                .iter()
                .map(|(name, value)| (!text.fields.contains(name)).then_some(*value))
                .collect();
            let values = span.metadata().fields().value_set_all(&values);
            let record = Record::new(&values);
            // Only a value that fails to print fails here.
            let _ = if recorded {
                ctx.field_format().add_fields(&mut text, &record)
            } else {
                text.fields.clear();
                ctx.field_format().format_fields(text.as_writer(), record)
            };
        };
        if let Some(kept) = ext.get_mut::<Kept>() {
            let fields = kept.fields();
            add(&[
                ("http.method", &fields.method),
                ("http.uri", &fields.uri),
                ("http.version", &fields.version),
                ("http.user_agent", &fields.user_agent),
                ("environment", &fields.environment),
                ("request_id", &fields.request_id),
            ]);
            ext.insert(Written::<N>(PhantomData));
        } else if let Some(kept) = ext.get_mut::<KeptJob>() {
            add(&[
                ("job", &kept.job),
                ("job_id", &kept.job_id.get()),
                ("request_id", &kept.request_id.as_deref()),
                ("otel.kind", &CONSUMER),
            ]);
            ext.insert(Written::<N>(PhantomData));
        }
        ext.insert(text);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Write,
        sync::{Arc, Mutex},
    };

    use tracing::Instrument as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    use super::*;
    use crate::logger::{init_layer, Format};

    #[derive(Clone, Default)]
    struct Out(Arc<Mutex<Vec<u8>>>);

    impl Write for Out {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Out {
        fn text(&self) -> String {
            let text = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
            regex::Regex::new(r"\d{4}-\d\d-\d\dT[0-9:.]+Z")
                .unwrap()
                .replace_all(&text, "NOW")
                .into_owned()
        }
    }

    fn request() -> Request {
        let mut req = Request::builder()
            .uri("/posts/7?password=secret-word&page=2")
            .header(USER_AGENT, "a \"quoted\" agent")
            .body(axum::body::Body::empty())
            .unwrap();
        req.extensions_mut().insert(Environment::Test);
        req
    }

    /// What a request writes that logs in itself, in a span of the app's and
    /// in a task it starts, to an output of each of `formats`.
    fn logged(formats: &[Format], late: bool, span: impl Fn() -> Span) -> Vec<String> {
        let outs: Vec<Out> = formats.iter().map(|_| Out::default()).collect();
        let layers: Vec<_> = formats
            .iter()
            .zip(&outs)
            .map(|(format, out)| {
                let out = out.clone();
                init_layer(move || out.clone(), format, false)
            })
            .collect();
        let subscriber = tracing_subscriber::registry().with(layers);
        let run = || {
            let span = span();
            let task = span.in_scope(|| {
                tracing::info!(post = 7, "first");
                tracing::info_span!("inner", part = "body").in_scope(|| tracing::info!("second"));
                async { tracing::info!("third") }.in_current_span()
            });
            drop(span);
            futures_util::FutureExt::now_or_never(task).unwrap();
        };
        if late {
            tracing::subscriber::with_default(subscriber.with(LateFields), run);
        } else {
            tracing::subscriber::with_default(subscriber, run);
        }
        outs.iter().map(Out::text).collect()
    }

    #[test]
    fn a_line_in_a_request_has_the_requests_fields() {
        let formats = [Format::Json, Format::Compact, Format::Pretty];
        let span = || request_span(&request());
        let late = logged(&formats, true, span);
        assert_eq!(late, logged(&formats, false, span));
        for text in &late {
            assert!(text.matches("/posts/7?password=").count() >= 3, "{text}");
            assert!(text.matches("req-id-none").count() >= 3, "{text}");
            assert!(text.contains("quoted"), "{text}");
            assert!(!text.contains("secret-word"), "{text}");
        }
    }

    #[test]
    fn a_line_in_a_job_has_the_jobs_fields() {
        let formats = [Format::Json, Format::Compact, Format::Pretty];
        for request_id in [Some(Arc::from("req-7")), None] {
            let span = || job_span("NotifyJob", "id-of-job", request_id.as_ref());
            let late = logged(&formats, true, span);
            assert_eq!(late, logged(&formats, false, span));
            for text in &late {
                for part in ["NotifyJob", "id-of-job", "consumer"] {
                    assert!(text.matches(part).count() >= 3, "{text}");
                }
                let requests = text.matches("req-7").count();
                assert!(requests >= 3 || request_id.is_none(), "{text}");
            }
        }
    }

    #[test]
    fn a_request_or_job_that_logs_nothing_writes_no_fields() {
        let out = Out::default();
        let writer = out.clone();
        let subscriber = tracing_subscriber::registry()
            .with(init_layer(move || writer.clone(), &Format::Json, false))
            .with(LateFields);
        tracing::subscriber::with_default(subscriber, || {
            for span in [request_span(&request()), job_span("NotifyJob", "1", None)] {
                let text = span
                    .with_subscriber(|(id, to)| {
                        let span = to.downcast_ref::<Registry>().unwrap().span(id).unwrap();
                        let ext = span.extensions();
                        ext.get::<FormattedFields<crate::logger::fields::JsonObject>>()
                            .map(|text| text.fields.clone())
                    })
                    .flatten();
                assert_eq!(text.as_deref(), Some("{}"));
            }
        });
    }

    #[test]
    fn a_field_the_app_records_first_stays() {
        for format in [Format::Json, Format::Compact, Format::Pretty] {
            let out = Out::default();
            let writer = out.clone();
            let subscriber = tracing_subscriber::registry()
                .with(init_layer(move || writer.clone(), &format, false))
                .with(LateFields);
            tracing::subscriber::with_default(subscriber, || {
                let span = request_span(&request());
                span.record("request_id", "from the app");
                span.in_scope(|| tracing::info!("line"));
            });
            let text = out.text();
            assert!(text.contains("from the app"), "{text}");
            assert!(!text.contains("req-id-none"), "{text}");
            assert!(text.contains("/posts/7"), "{text}");
        }
    }
}
