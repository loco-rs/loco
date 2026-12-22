//! How the request record and every other event print in each `logger.format`.

use std::fmt;

use tracing::{field::Field, Event, Subscriber};
use tracing_subscriber::{
    fmt::{format::Writer, FmtContext, FormatEvent, FormatFields},
    registry::LookupSpan,
};

use super::{record::RequestRecord, REQUEST_TARGET};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    /// `compact` and `pretty`: request records are for other layers.
    Plain,
    /// `json`: a request record is its own object on one line.
    Json,
    /// `rails`: a request record is a block, other events are their message.
    Rails,
}

/// `inner`, with request records (and, for `rails`, everything) printed as
/// `style` says.
pub(crate) struct LocoFormat<F> {
    pub(crate) inner: F,
    pub(crate) style: Style,
}

impl<S, N, F> FormatEvent<S, N> for LocoFormat<F>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
    F: FormatEvent<S, N>,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        if event.metadata().target() == REQUEST_TARGET {
            let mut fields = Fields::default();
            event.record(&mut fields);
            return match self.style {
                Style::Plain => Ok(()),
                Style::Json => writeln!(writer, "{}", fields.record),
                Style::Rails => match serde_json::from_str::<RequestRecord>(&fields.record) {
                    Ok(record) => writeln!(writer, "{}", record.block()),
                    Err(_) => writeln!(writer, "{}", fields.record),
                },
            };
        }
        if self.style != Style::Rails {
            return self.inner.format_event(ctx, writer, event);
        }
        let mut fields = Fields::default();
        event.record(&mut fields);
        let level = *event.metadata().level();
        if level != tracing::Level::INFO && level != tracing::Level::DEBUG {
            write!(writer, "{level} ")?;
        }
        writer.write_str(&fields.message)?;
        if !fields.rest.is_empty() {
            if !fields.message.is_empty() {
                writer.write_char(' ')?;
            }
            writer.write_str(&fields.rest)?;
        }
        writer.write_char('\n')
    }
}

#[derive(Default)]
struct Fields {
    record: String,
    message: String,
    rest: String,
}

impl Fields {
    fn push(&mut self, field: &Field, value: fmt::Arguments<'_>) {
        use fmt::Write as _;
        match field.name() {
            "message" => {
                let _ = self.message.write_fmt(value);
            }
            "record" => {
                let _ = self.record.write_fmt(value);
            }
            name => {
                if !self.rest.is_empty() {
                    self.rest.push(' ');
                }
                // These fields skip the layer's formatter, so are filtered here:
                // the line scan alone ends a value at its first space.
                let _ = if crate::logger::filter::current().matches(name) {
                    write!(self.rest, "{name}={}", crate::logger::filter::FILTERED)
                } else {
                    write!(self.rest, "{name}={value}")
                };
            }
        }
    }
}

impl tracing::field::Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.push(field, format_args!("{value}"));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.push(field, format_args!("{value:?}"));
    }
}
