//! `filter_attributes` (Rails `ActiveRecord::Base.filter_attributes`): attribute values a model's
//! `Debug` (`inspect`) and `{:#?}` (`pretty_print`) show as `[FILTERED]`.
//!
//! A filter is an [`AttrFilter`]. A model lists its own in `#[model(filter_attributes = [..])]`, which replaces
//! the process-wide default ([`set_default`]); `filter_attributes = []` turns filtering off for that model. A NULL
//! value is never filtered. Columns are named by their typed constant ([`AttrFilter::column`]); Rails' string
//! pattern is a partial match on the name ([`AttrFilter::name_contains`]), its regex any name predicate
//! ([`AttrFilter::name_where`]) and its proc a typed rewrite of the shown value ([`AttrFilter::rewrite`]).

use std::any::TypeId;
use std::fmt::{self, Debug};
use std::sync::{Arc, RwLock};

use crate::model::{Column, ColumnInfo, Model};
use crate::write::dirty::ColumnRef;

/// What a filtered value shows as.
pub use crate::exec::LOG_MASK as MASK;

type Pattern = Arc<dyn Fn(&str) -> bool + Send + Sync>;
type Rewriter = Arc<dyn Fn(&'static str, String) -> String + Send + Sync>;

#[derive(Clone)]
enum Rule {
    Column { model: TypeId, column: &'static str },
    Contains(String),
    Name(Pattern),
    Rewrite { model: TypeId, with: Rewriter },
}

/// One `filter_attributes` entry. See the [module](self).
#[derive(Clone)]
pub struct AttrFilter(Rule);

impl AttrFilter {
    /// Exactly this column of its model (a typed constant: `AttrFilter::column(User::token)`).
    #[must_use]
    #[allow(clippy::missing_const_for_fn, reason = "signature quoted in tests/ui")]
    pub fn column<C: Column>(_column: C) -> Self {
        Self(Rule::Column {
            model: TypeId::of::<C::Model>(),
            column: C::NAME,
        })
    }

    /// Every column whose name contains `part`, ignoring case (Rails' string or symbol pattern:
    /// `"auth"` filters `auth_token`).
    #[must_use]
    pub fn name_contains(part: &str) -> Self {
        Self(Rule::Contains(part.to_lowercase()))
    }

    /// Every column whose name the predicate accepts (Rails' regexp pattern; bring your own `regex`).
    #[must_use]
    pub fn name_where(accepts: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        Self(Rule::Name(Arc::new(accepts)))
    }

    /// Rewrite the shown value of `M`'s columns (Rails' proc pattern). The closure receives the column and the
    /// value's `Debug` text (without `Option`: a NULL is never passed) and returns the text to show.
    #[must_use]
    pub fn rewrite<M: Model>(
        with: impl Fn(ColumnRef<M>, String) -> String + Send + Sync + 'static,
    ) -> Self {
        Self(Rule::Rewrite {
            model: TypeId::of::<M>(),
            with: Arc::new(move |name, text| with(ColumnRef::named(name), text)),
        })
    }

    fn masks(&self, model: TypeId, column: &str) -> bool {
        match &self.0 {
            Rule::Column {
                model: m,
                column: c,
            } => *m == model && *c == column,
            Rule::Contains(part) => column.to_lowercase().contains(part.as_str()),
            Rule::Name(accepts) => accepts(column),
            Rule::Rewrite { .. } => false,
        }
    }
}

impl Debug for AttrFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Rule::Column { column, .. } => write!(f, "AttrFilter::column({column})"),
            Rule::Contains(part) => write!(f, "AttrFilter::name_contains({part:?})"),
            Rule::Name(_) => f.write_str("AttrFilter::name_where(..)"),
            Rule::Rewrite { .. } => f.write_str("AttrFilter::rewrite(..)"),
        }
    }
}

impl AttrFilter {
    fn listed_name(&self) -> Option<String> {
        match &self.0 {
            Rule::Column { column, .. } => Some((*column).to_owned()),
            Rule::Contains(part) => Some(part.clone()),
            Rule::Name(_) | Rule::Rewrite { .. } => None,
        }
    }
}

/// The names [`Model::filter_attributes`] lists.
#[doc(hidden)]
#[must_use]
pub fn names_for<M: Model>() -> Vec<String> {
    match M::__filters() {
        Some(own) => own.iter().filter_map(AttrFilter::listed_name).collect(),
        None => default_filters()
            .map(|d| d.iter().filter_map(AttrFilter::listed_name).collect())
            .unwrap_or_default(),
    }
}

static DEFAULT: RwLock<Option<Arc<Vec<AttrFilter>>>> = RwLock::new(None);

fn default_filters() -> Option<Arc<Vec<AttrFilter>>> {
    DEFAULT
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

fn store_default(filters: Option<Arc<Vec<AttrFilter>>>) {
    crate::exec::set_bind_mask(filters.clone().map(|f| {
        Arc::new(move |name: &str| bind_masked(&f, name)) as Arc<dyn Fn(&str) -> bool + Send + Sync>
    }));
    *DEFAULT
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = filters;
}

/// The guard [`set_default`] returns: dropping it restores the default that was set before.
#[must_use = "dropping the guard restores the previous default; call `keep` to leave it set"]
pub struct DefaultFilters {
    previous: Option<Arc<Vec<AttrFilter>>>,
}

impl DefaultFilters {
    /// Leave the default set for the rest of the process.
    pub const fn keep(self) {
        std::mem::forget(self);
    }
}

impl Drop for DefaultFilters {
    fn drop(&mut self) {
        store_default(self.previous.take());
    }
}

/// Set the filters every model without its own `filter_attributes` uses (Rails
/// `ActiveRecord::Base.filter_attributes = [..]`). The setting is process-wide: code that sets it concurrently
/// must serialise itself.
pub fn set_default(filters: impl IntoIterator<Item = AttrFilter>) -> DefaultFilters {
    let previous = default_filters();
    store_default(Some(Arc::new(filters.into_iter().collect())));
    DefaultFilters { previous }
}

/// Whether `filters` hide the bind named `name` in the SQL log (Rails
/// `ActiveRecord::Base.filter_attributes` applied by `LogSubscriber#render_bind`). Only the
/// name-based entries ([`AttrFilter::name_contains`], [`AttrFilter::name_where`]) apply: a log bind
/// knows its column's name, not its model.
fn bind_masked(filters: &[AttrFilter], name: &str) -> bool {
    filters.iter().any(|f| {
        matches!(f.0, Rule::Contains(_) | Rule::Name(_)) && f.masks(TypeId::of::<()>(), name)
    })
}

/// The value of the attribute or column named by the first, `[FILTERED]` when the process-wide default
/// filters hide that name: for a type that knows no model.
pub(crate) struct Named<'a, T>(pub &'a str, pub &'a T);

impl<T: Debug> Debug for Named<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if crate::error::hides_values_of(self.0) {
            f.write_str(MASK)
        } else {
            self.1.fmt(f)
        }
    }
}

/// The filters in force for one model, as its generated `Debug` asks them.
#[doc(hidden)]
pub struct Active<M> {
    own: Option<&'static [AttrFilter]>,
    default: Option<Arc<Vec<AttrFilter>>>,
    _model: std::marker::PhantomData<fn() -> M>,
}

impl<M: Model> Active<M> {
    #[doc(hidden)]
    #[must_use]
    pub fn of() -> Self {
        let own = M::__filters();
        Self {
            own,
            default: if own.is_some() {
                None
            } else {
                default_filters()
            },
            _model: std::marker::PhantomData,
        }
    }

    fn list(&self) -> &[AttrFilter] {
        match (&self.own, &self.default) {
            (Some(own), _) => own,
            (None, Some(default)) => default,
            (None, None) => &[],
        }
    }

    /// The text a non-NULL value of the struct field shows as, or `None` when it is shown as is.
    #[doc(hidden)]
    pub fn shown<T: Debug>(&self, field: &str, value: &T) -> Option<String> {
        let by_mask = self.own.is_none();
        shown_of(
            TypeId::of::<M>(),
            M::COLUMNS,
            self.list(),
            by_mask,
            field,
            value,
        )
    }
}

/// Whether the filters in force, `own` ones or else the default ones, hide a field.
pub(crate) fn hides(
    facts: &crate::facts::Facts,
    own: Option<&'static [AttrFilter]>,
    field: &str,
) -> bool {
    let default = own.map_or_else(default_filters, |_| None);
    let filters = own.unwrap_or_else(|| default.as_ref().map_or(&[], |list| list.as_slice()));
    shown_of(
        facts.type_id,
        facts.columns,
        filters,
        own.is_none(),
        field,
        &(),
    )
    .is_some()
}

/// [`Active::shown`]. `by_mask`: the names whose values the SQL log hides (`set_bind_mask`, which holds the
/// name patterns of the default filters and Loco's `logger.filter_parameters`) are hidden too, as they are for
/// a model without filters of its own.
fn shown_of(
    model: TypeId,
    all: &'static [ColumnInfo],
    filters: &[AttrFilter],
    by_mask: bool,
    field: &str,
    value: &dyn Debug,
) -> Option<String> {
    let by_mask = by_mask && crate::error::hiding_is_on();
    if filters.is_empty() && !by_mask {
        return None;
    }
    let hidden = |name: &str| {
        filters.iter().any(|f| f.masks(model, name))
            || (by_mask && crate::error::hides_values_of(name))
    };
    let columns: Vec<&'static str> = all
        .iter()
        .filter(|c| c.field == field)
        .map(|c| c.name)
        .collect();
    // A `#[transient]` field has no column: its own name is what a name pattern is asked about.
    let named = if columns.is_empty() {
        hidden(field)
    } else {
        columns.iter().any(|column| hidden(column))
    };
    if named {
        return Some(MASK.to_owned());
    }
    let mut text: Option<String> = None;
    for filter in filters {
        if let Rule::Rewrite { model: m, with } = &filter.0
            && *m == model
            && let Some(column) = columns.first()
        {
            let current = text.take().unwrap_or_else(|| format!("{value:?}"));
            text = Some(with(column, current));
        }
    }
    text
}

/// The `Debug` of a record, or of what a request gives for one: the derived output, with the fields that the
/// filters in force hide as `[FILTERED]`. A NULL is never filtered.
#[doc(hidden)]
pub fn debug_record<M: Model>(
    f: &mut fmt::Formatter<'_>,
    name: &str,
    fields: &[(&str, &dyn Debug)],
) -> fmt::Result {
    debug_fields(crate::facts::facts::<M>(), M::__filters(), f, name, fields)
}

fn debug_fields(
    facts: &crate::facts::Facts,
    own: Option<&'static [AttrFilter]>,
    f: &mut fmt::Formatter<'_>,
    name: &str,
    fields: &[(&str, &dyn Debug)],
) -> fmt::Result {
    let default = own.map_or_else(default_filters, |_| None);
    let filters = own.unwrap_or_else(|| default.as_ref().map_or(&[], |list| list.as_slice()));
    let asked = !filters.is_empty() || (own.is_none() && crate::error::hiding_is_on());
    let mut out = f.debug_struct(name);
    for (field, value) in fields {
        let shown = asked
            .then(|| shown_field(facts, filters, own.is_none(), field, *value))
            .flatten();
        match shown {
            Some(text) => out.field(field, &format_args!("{text}")),
            None => out.field(field, value),
        };
    }
    out.finish()
}

/// [`shown_of`] a field that may hold an `Option`.
fn shown_field(
    facts: &crate::facts::Facts,
    filters: &[AttrFilter],
    by_mask: bool,
    field: &str,
    value: &dyn Debug,
) -> Option<String> {
    /// The value as text when a rewrite asks for it: without its `Some(..)`.
    struct Inner<'a>(&'a dyn Debug);
    impl Debug for Inner<'_> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let text = format!("{:?}", self.0);
            let inner = text.strip_prefix("Some(").and_then(|t| t.strip_suffix(')'));
            f.write_str(inner.unwrap_or(&text))
        }
    }
    let shown = shown_of(
        facts.type_id,
        facts.columns,
        filters,
        by_mask,
        field,
        &Inner(value),
    )?;
    let nullable = facts
        .columns
        .iter()
        .find(|c| c.field == field)
        .is_none_or(|c| c.nullable);
    (!nullable || format!("{value:?}") != "None").then_some(shown)
}

/// The text of a column's value as `Debug` shows it (Rails `attribute_for_inspect`): `[FILTERED]` when a filter
/// applies, the value's `Debug` text otherwise, `None` for NULL.
pub fn attribute_for_inspect<C: Column>(record: &C::Model, column: C) -> String
where
    C::Type: Debug,
{
    let value = crate::write::dirty::attribute::<C::Model, C>(record, column);
    let Some(value) = value else {
        return "None".to_owned();
    };
    let field = <C::Model as Model>::COLUMNS
        .iter()
        .find(|c| c.name == C::NAME)
        .map_or(C::NAME, |c| c.field);
    Active::<C::Model>::of()
        .shown(field, &value)
        .unwrap_or_else(|| format!("{value:?}"))
}
