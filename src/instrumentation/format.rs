//! How the request record and every other event print in each `logger.format`.

use std::fmt;

use tracing::{field::Field, Event, Subscriber};
use tracing_subscriber::{
    fmt::{format::Writer, FmtContext, FormatEvent, FormatFields},
    registry::LookupSpan,
};

use super::REQUEST_TARGET;
use crate::logger::late;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// `compact` and `pretty`: request records are for other layers.
    Plain,
    /// `json`: a request record is its own object on one line.
    Json,
    /// `rails`: a request record is a block, other events are their message.
    Rails,
}

/// `inner`, with request records (and, for `rails`, everything) printed as
/// `style` says.
pub struct LocoFormat<F> {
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
            if self.style == Style::Plain {
                return Ok(());
            }
            let mut record = Record {
                rails: self.style == Style::Rails,
                own: super::is_record(event.metadata()),
                writer,
                written: Ok(()),
            };
            event.record(&mut record);
            record.written?;
            return record.writer.write_char('\n');
        }
        if self.style != Style::Rails {
            late::write(ctx);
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

/// Writes the `record` of a request's event without a copy of its own.
struct Record<'a> {
    rails: bool,
    /// Written by Loco, not by an app under the same target.
    own: bool,
    writer: Writer<'a>,
    written: fmt::Result,
}

impl tracing::field::Visit for Record<'_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() != "record" {
            return;
        }
        self.written = if self.rails {
            super::with_block(value, self.own, |block| self.writer.write_str(block))
        } else {
            self.writer.write_str(value)
        };
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.record_str(field, &format!("{value:?}"));
    }
}

#[derive(Default)]
struct Fields {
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
            name => {
                if !self.rest.is_empty() {
                    self.rest.push(' ');
                }
                // These fields skip the layer's formatter, so are filtered here:
                // the line scan alone ends a value at its first space.
                let _ = if super::filter::is_filtered(name) {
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
