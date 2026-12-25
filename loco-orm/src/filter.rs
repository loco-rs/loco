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
        let filters = self.list();
        if filters.is_empty() {
            return None;
        }
        shown_of(TypeId::of::<M>(), M::COLUMNS, filters, field, value)
    }

    /// [`shown`](Self::shown) of a nullable field: NULL is never filtered.
    #[doc(hidden)]
    pub fn shown_opt<T: Debug>(&self, field: &str, value: &Option<T>) -> Option<String> {
        value.as_ref().and_then(|v| self.shown(field, v))
    }
}

/// Whether the filters in force, `own` ones or else the default ones, hide a field.
#[cfg(feature = "console")]
pub(crate) fn hides(
    facts: &crate::facts::Facts,
    own: Option<&'static [AttrFilter]>,
    field: &str,
) -> bool {
    let default = own.map_or_else(default_filters, |_| None);
    let filters = own.unwrap_or_else(|| default.as_ref().map_or(&[], |list| list.as_slice()));
    !filters.is_empty() && shown_of(facts.type_id, facts.columns, filters, field, &()).is_some()
}

/// [`Active::shown`] once some filter is set.
fn shown_of(
    model: TypeId,
    all: &'static [ColumnInfo],
    filters: &[AttrFilter],
    field: &str,
    value: &dyn Debug,
) -> Option<String> {
    let columns: Vec<&'static str> = all
        .iter()
        .filter(|c| c.field == field)
        .map(|c| c.name)
        .collect();
    if filters
        .iter()
        .any(|f| columns.iter().any(|c| f.masks(model, c)))
    {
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

/// A struct field as the generated `Debug` shows it: filtered text when a filter applies, else the value.
#[doc(hidden)]
pub struct Show<'a, M, T> {
    active: &'a Active<M>,
    field: &'a str,
    value: &'a T,
}

impl<M: Model, T: Debug> Debug for Show<'_, M, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.active.shown(self.field, self.value) {
            Some(text) => f.write_str(&text),
            None => self.value.fmt(f),
        }
    }
}

/// [`Show`] of a nullable field: NULL is never filtered.
#[doc(hidden)]
pub struct ShowOpt<'a, M, T> {
    active: &'a Active<M>,
    field: &'a str,
    value: &'a Option<T>,
}

impl<M: Model, T: Debug> Debug for ShowOpt<'_, M, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.active.shown_opt(self.field, self.value) {
            Some(text) => f.write_str(&text),
            None => self.value.fmt(f),
        }
    }
}

impl<M: Model> Active<M> {
    #[doc(hidden)]
    #[must_use]
    pub const fn show<'a, T: Debug>(&'a self, field: &'a str, value: &'a T) -> Show<'a, M, T> {
        Show {
            active: self,
            field,
            value,
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub const fn show_opt<'a, T: Debug>(
        &'a self,
        field: &'a str,
        value: &'a Option<T>,
    ) -> ShowOpt<'a, M, T> {
        ShowOpt {
            active: self,
            field,
            value,
        }
    }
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
