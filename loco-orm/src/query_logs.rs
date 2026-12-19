//! Query logs (SPEC §7.10, D230): Rails' `ActiveRecord::QueryLogs`, configured per [`Db`].
//!
//! A [`QueryLogs`] value says which [`Tag`]s to write, in which [`TagFormat`], and whether
//! the `/*..*/` comment goes before or after the statement. A [`QueryContext`] (the
//! controller and action, or the job, plus typed values) is carried by a `Db` handle:
//! `db.with_query_context(ctx)`. Nothing is ambient: a handle without a context writes only
//! the tags that need none.
//!
//! [`Db`]: crate::exec::Db

use std::fmt::{self, Write as _};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::ast::Statement;

/// The name of a tag: a `const` declared once, so a tag and the context value it reads share
/// one typed name instead of two strings.
///
/// ```
/// use loco_orm::query_logs::TagName;
/// const REQUEST_ID: TagName = TagName::new("request_id");
/// assert_eq!(REQUEST_ID.as_str(), "request_id");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TagName(&'static str);

impl TagName {
    /// A tag name.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    /// The name as it is written in the comment.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

/// A tag's value. Rails stringifies whatever a tag returns; the closed set a tag can return
/// here is text, an integer or a boolean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagValue {
    /// Text.
    Text(String),
    /// An integer.
    Int(i64),
    /// A boolean (`true` / `false`).
    Bool(bool),
}

impl fmt::Display for TagValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(s) => f.write_str(s),
            Self::Int(n) => write!(f, "{n}"),
            Self::Bool(b) => write!(f, "{b}"),
        }
    }
}

impl From<&str> for TagValue {
    fn from(s: &str) -> Self {
        Self::Text(s.to_owned())
    }
}
impl From<String> for TagValue {
    fn from(s: String) -> Self {
        Self::Text(s)
    }
}
impl From<i64> for TagValue {
    fn from(n: i64) -> Self {
        Self::Int(n)
    }
}
impl From<i32> for TagValue {
    fn from(n: i32) -> Self {
        Self::Int(i64::from(n))
    }
}
impl From<bool> for TagValue {
    fn from(b: bool) -> Self {
        Self::Bool(b)
    }
}

/// How tags are written (Rails `tags_formatter`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TagFormat {
    /// `name:value`, joined by `,` (Rails `:legacy`).
    #[default]
    Legacy,
    /// `name='url%20encoded'`, joined by `,` (Rails `:sqlcommenter`).
    SqlCommenter,
}

type Call = Arc<dyn Fn() -> Option<TagValue> + Send + Sync>;
type FromContext = Arc<dyn Fn(&QueryContext) -> Option<TagValue> + Send + Sync>;

#[derive(Clone)]
enum Source {
    Fixed(TagValue),
    Call(Call),
    FromContext(FromContext),
    Context,
}

/// One tag. The built-in tags are a closed set; a custom tag has a typed [`TagName`] and one
/// of four sources (Rails' hash value: a constant, a zero-arity proc, a one-arity proc over
/// the context, or a bare symbol read from the context).
#[derive(Clone)]
pub enum Tag {
    /// The `application` name of [`QueryLogs::application`].
    Application,
    /// The context's controller.
    Controller,
    /// The context's action.
    Action,
    /// The context's job.
    Job,
    /// A custom tag.
    Custom(CustomTag),
}

/// A custom tag: its name and where its value comes from.
#[derive(Clone)]
pub struct CustomTag {
    name: TagName,
    source: Source,
}

impl Tag {
    /// `{ custom_string: "test content" }`: always the same value.
    #[must_use]
    pub fn fixed(name: TagName, value: impl Into<TagValue>) -> Self {
        Self::Custom(CustomTag {
            name,
            source: Source::Fixed(value.into()),
        })
    }

    /// `{ custom_proc: -> { .. } }`: computed when the comment is built; `None` drops the tag.
    #[must_use]
    pub fn call(name: TagName, f: impl Fn() -> Option<TagValue> + Send + Sync + 'static) -> Self {
        Self::Custom(CustomTag {
            name,
            source: Source::Call(Arc::new(f)),
        })
    }

    /// `{ custom_context_proc: ->(context) { .. } }`: computed from the handle's context.
    #[must_use]
    pub fn from_context(
        name: TagName,
        f: impl Fn(&QueryContext) -> Option<TagValue> + Send + Sync + 'static,
    ) -> Self {
        Self::Custom(CustomTag {
            name,
            source: Source::FromContext(Arc::new(f)),
        })
    }

    /// `:foo`: the context's value under `name`.
    #[must_use]
    pub const fn context(name: TagName) -> Self {
        Self::Custom(CustomTag {
            name,
            source: Source::Context,
        })
    }

    const fn name(&self) -> &'static str {
        match self {
            Self::Application => "application",
            Self::Controller => "controller",
            Self::Action => "action",
            Self::Job => "job",
            Self::Custom(c) => c.name.0,
        }
    }

    fn value(&self, logs: &QueryLogs, ctx: &QueryContext) -> Option<TagValue> {
        match self {
            Self::Application => logs.application.clone().map(TagValue::Text),
            Self::Controller => ctx.controller.clone().map(TagValue::Text),
            Self::Action => ctx.action.clone().map(TagValue::Text),
            Self::Job => ctx.job.clone().map(TagValue::Text),
            Self::Custom(c) => match &c.source {
                Source::Fixed(v) => Some(v.clone()),
                Source::Call(f) => f(),
                Source::FromContext(f) => f(ctx),
                Source::Context => ctx.get(c.name).cloned(),
            },
        }
    }
}

impl fmt::Debug for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Tag({})", self.name())
    }
}

/// What a statement is running for: the controller and action of a request, or the job of a
/// background task, plus typed values for the custom tags that read them. It is a value, not
/// thread state: a handle carries it ([`Db::with_query_context`]).
///
/// [`Db::with_query_context`]: crate::exec::Db::with_query_context
#[derive(Clone, Debug, Default)]
pub struct QueryContext {
    connection: Option<ConnectionId>,
    controller: Option<String>,
    action: Option<String>,
    job: Option<String>,
    values: Vec<(TagName, TagValue)>,
}

impl QueryContext {
    /// An empty context.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A request: the controller and the action.
    #[must_use]
    pub fn request(controller: impl Into<String>, action: impl Into<String>) -> Self {
        Self {
            controller: Some(controller.into()),
            action: Some(action.into()),
            ..Self::default()
        }
    }

    /// A background job.
    #[must_use]
    pub fn job(job: impl Into<String>) -> Self {
        Self {
            job: Some(job.into()),
            ..Self::default()
        }
    }

    /// Set the value a [`Tag::context`] named `name` reads.
    #[must_use]
    pub fn with(mut self, name: TagName, value: impl Into<TagValue>) -> Self {
        let value = value.into();
        match self.values.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => self.values.push((name, value)),
        }
        self
    }

    /// Rails `ExecutionContext[:connection] = connection`: name the connection tags see. A context that names none
    /// gets the connection that runs the statement, as Rails' adapter fills `context[:connection]` in only when
    /// it is not already set.
    #[must_use]
    pub const fn with_connection(mut self, connection: ConnectionId) -> Self {
        self.connection = Some(connection);
        self
    }

    /// The connection the statement runs on (Rails `context[:connection]`): the one the context names, else the
    /// executing [`Connection`](crate::exec::Connection); `None` on a pooled `Db` handle, which has no one connection.
    #[must_use]
    pub const fn connection(&self) -> Option<ConnectionId> {
        self.connection
    }

    /// The value set under `name`.
    #[must_use]
    pub fn get(&self, name: TagName) -> Option<&TagValue> {
        self.values.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
    }
}

/// The query-log configuration of one pool (Rails `ActiveRecord::QueryLogs` settings).
#[derive(Clone, Debug)]
pub struct QueryLogs {
    tags: Vec<Tag>,
    format: TagFormat,
    prepend: bool,
    cache: bool,
    application: Option<String>,
}

impl Default for QueryLogs {
    /// Rails' default: the `application` tag, legacy format, comment after the statement.
    fn default() -> Self {
        Self::new().tag(Tag::Application)
    }
}

impl QueryLogs {
    /// No tags yet (add them with [`tag`](Self::tag)); the default is [`QueryLogs::default`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            tags: Vec::new(),
            format: TagFormat::Legacy,
            prepend: false,
            cache: false,
            application: None,
        }
    }

    /// Add a tag.
    #[must_use]
    pub fn tag(mut self, tag: Tag) -> Self {
        self.tags.push(tag);
        self
    }

    /// The name [`Tag::Application`] writes.
    #[must_use]
    pub fn application(mut self, name: impl Into<String>) -> Self {
        self.application = Some(name.into());
        self
    }

    /// Rails `tags_formatter`.
    #[must_use]
    pub const fn format(mut self, format: TagFormat) -> Self {
        self.format = format;
        self
    }

    /// Rails `prepend_comment`: write the comment before the statement.
    #[must_use]
    pub const fn prepend(mut self, prepend: bool) -> Self {
        self.prepend = prepend;
        self
    }

    /// Rails `cache_query_log_tags`: build the comment once per context handle.
    #[must_use]
    pub const fn cache(mut self, cache: bool) -> Self {
        self.cache = cache;
        self
    }

    /// The comment for `ctx`, `None` when no tag has a value: tags sorted by name, a `None`
    /// value dropped, the whole text escaped (Rails `QueryLogs.comment`).
    #[must_use]
    pub fn comment(&self, ctx: &QueryContext) -> Option<String> {
        let mut tags: Vec<&Tag> = self.tags.iter().collect();
        tags.sort_by_key(|t| t.name());
        let pairs: Vec<String> = tags
            .into_iter()
            .filter_map(|t| {
                let value = t.value(self, ctx)?.to_string();
                Some(match self.format {
                    TagFormat::Legacy => format!("{}:{value}", t.name()),
                    TagFormat::SqlCommenter => {
                        format!("{}='{}'", t.name(), url_encode(&value))
                    }
                })
            })
            .collect();
        let content = pairs.join(",");
        (!content.is_empty()).then(|| format!("/*{}*/", escape_comment(&content)))
    }
}

/// Rails `escape_sql_comment`: a leading `/*` (and `+`, one space) and a trailing `*/` are
/// removed, then any `*/` or `/*` inside is spaced apart. This is also Arel's
/// `sanitize_as_sql_comment`, which `annotate` uses.
#[must_use]
pub fn escape_comment(text: &str) -> String {
    crate::render::select::comment_text(text)
}

/// `ERB::Util.url_encode`: everything but `A-Z a-z 0-9 _ . - ~` is `%XX`.
fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => {
                out.push(char::from(byte));
            }
            other => {
                let _ = write!(out, "%{other:02X}");
            }
        }
    }
    out
}

/// The identity of the pooled connection a dedicated [`Connection`](crate::exec::Connection) holds (Rails compares
/// the leased adapter object): [`Connection::id`](crate::exec::Connection::id) names it, and a tag reads it from
/// [`QueryContext::connection`]. Two handles that lease the same pooled slot (one after the other) have the same id;
/// a connection replaced by `reconnect` is a new slot and a new id (Rails keeps its adapter object across
/// `reconnect!`: a known divergence, D3037).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ConnectionId {
    pool: usize,
    replica: bool,
    slot: u64,
}

impl ConnectionId {
    pub(crate) const fn of(pool: usize, replica: bool, slot: u64) -> Self {
        Self {
            pool,
            replica,
            slot,
        }
    }
}

/// A context with its cached comment: one per `with_query_context` handle.
#[derive(Debug)]
pub(crate) struct ContextSlot {
    context: QueryContext,
    /// `(generation of the configuration, comment)`.
    cached: Mutex<Option<(u64, Option<String>)>>,
}

impl ContextSlot {
    /// The slot a dedicated connection tags with: `base`'s context, naming `id` unless it already names one.
    pub(crate) fn for_connection(base: Option<&Self>, id: ConnectionId) -> Self {
        let mut context = base.map(|b| b.context.clone()).unwrap_or_default();
        context.connection.get_or_insert(id);
        Self::new(context)
    }

    pub(crate) const fn new(context: QueryContext) -> Self {
        Self {
            context,
            cached: Mutex::new(None),
        }
    }
}

/// The configuration a pool holds, with the cache of the handles that have no context.
#[derive(Debug)]
pub(crate) struct Active {
    logs: QueryLogs,
    generation: u64,
    anonymous: ContextSlot,
}

static GENERATION: AtomicU64 = AtomicU64::new(1);

impl Active {
    pub(crate) fn new(logs: QueryLogs) -> Self {
        Self {
            logs,
            generation: GENERATION.fetch_add(1, Ordering::Relaxed),
            anonymous: ContextSlot::new(QueryContext::new()),
        }
    }

    /// The statement with the comment, for a handle with `slot` (or none).
    pub(crate) fn tag(&self, statement: &mut Statement, slot: Option<&ContextSlot>) {
        let slot = slot.unwrap_or(&self.anonymous);
        let comment = if self.logs.cache {
            let mut cached = match slot.cached.lock() {
                Ok(c) => c,
                Err(poisoned) => poisoned.into_inner(),
            };
            match cached.as_ref() {
                Some((generation, comment)) if *generation == self.generation => comment.clone(),
                _ => {
                    let comment = self.logs.comment(&slot.context);
                    *cached = Some((self.generation, comment.clone()));
                    comment
                }
            }
        } else {
            self.logs.comment(&slot.context)
        };
        let Some(comment) = comment else {
            return;
        };
        let sql = if self.logs.prepend {
            format!("{comment} {}", statement.sql.as_str())
        } else {
            format!("{} {comment}", statement.sql.as_str())
        };
        statement.sql = sql.into();
    }
}
