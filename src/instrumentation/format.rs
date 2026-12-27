//! How the request record and every other event print in each `logger.format`.

use std::fmt;

use tracing::{field::Field, Event, Metadata, Subscriber};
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
    pub(crate) long: LongLine,
}

/// Writes one line to where the layer writes.
pub type LongLine = Box<dyn Fn(&Metadata<'_>, &[u8]) + Send + Sync>;

/// A request's line of more bytes goes to its writer directly. The layer's own
/// buffer is one per thread and never gets smaller, and memory freed below it
/// does not go back to the system: a request that queues a thousand jobs, say,
/// names each of them.
const LONG: usize = 8 * 1024;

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
            let long = |line: &[u8]| (self.long)(event.metadata(), line);
            let mut record = Record {
                rails: self.style == Style::Rails,
                own: super::is_record(event.metadata()),
                writer,
                written: Ok(()),
                long: &long,
            };
            event.record(&mut record);
            return record.written;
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
struct Record<'a, 'l> {
    rails: bool,
    /// Written by Loco, not by an app under the same target.
    own: bool,
    writer: Writer<'a>,
    written: fmt::Result,
    long: &'l dyn Fn(&[u8]),
}

impl tracing::field::Visit for Record<'_, '_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() != "record" {
            return;
        }
        let (writer, long) = (&mut self.writer, self.long);
        let mut write = |text: &str| {
            if text.len() > LONG {
                // One line is one call to the writer.
                long(&[text.as_bytes(), b"\n"].concat());
                return Ok(());
            }
            writer.write_str(text)?;
            writer.write_char('\n')
        };
        self.written = if self.rails {
            super::with_block(value, self.own, write)
        } else {
            write(value)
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

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tracing_subscriber::layer::SubscriberExt as _;

    use super::*;

    #[derive(Clone, Default)]
    struct Lines(Arc<Mutex<Vec<String>>>);

    impl Lines {
        fn add(&self, line: &str) {
            self.0.lock().expect("the lines").push(line.to_string());
        }

        fn take(&self) -> Vec<String> {
            std::mem::take(&mut self.0.lock().expect("the lines"))
        }
    }

    /// Tells what `F` leaves in the layer's buffer.
    struct Watched<F> {
        inner: F,
        buffered: Lines,
    }

    impl<S, N, F> FormatEvent<S, N> for Watched<F>
    where
        S: Subscriber + for<'a> LookupSpan<'a>,
        N: for<'a> FormatFields<'a> + 'static,
        F: FormatEvent<S, N>,
    {
        fn format_event(
            &self,
            ctx: &FmtContext<'_, S, N>,
            _: Writer<'_>,
            event: &Event<'_>,
        ) -> fmt::Result {
            let mut text = String::new();
            let formatted = self.inner.format_event(ctx, Writer::new(&mut text), event);
            self.buffered.add(&text);
            formatted
        }
    }

    #[test]
    fn a_long_request_line_does_not_grow_the_buffer_of_its_thread() {
        for style in [Style::Json, Style::Rails] {
            let (direct, buffered) = (Lines::default(), Lines::default());
            let written = direct.clone();
            let layer = tracing_subscriber::fmt::Layer::default()
                .with_writer(std::io::sink)
                .event_format(Watched {
                    inner: LocoFormat {
                        inner: tracing_subscriber::fmt::format(),
                        style,
                        long: Box::new(move |_, line| {
                            written.add(std::str::from_utf8(line).expect("text"));
                        }),
                    },
                    buffered: buffered.clone(),
                });
            let subscriber = tracing_subscriber::registry().with(layer);
            tracing::subscriber::with_default(subscriber, || {
                let short = "a".repeat(LONG);
                tracing::info!(target: "loco_rs::request", record = short.as_str());
                assert_eq!(buffered.take(), [format!("{short}\n")]);
                assert!(direct.take().is_empty());

                let long = "a".repeat(LONG + 1);
                tracing::info!(target: "loco_rs::request", record = long.as_str());
                assert_eq!(buffered.take(), [""]);
                assert_eq!(direct.take(), [format!("{long}\n")]);
            });
        }
    }
}
