//! A record without its type, as the steps of a write see it.
//!
//! A write runs one body for every model, compiled with this crate, on these traits. What only
//! some models do is a function pointer in their [`Kind`], chosen by the model's constants, so
//! the others do not compile it. A model without callbacks is written as a [`Plain`] row, which is
//! compiled with this crate too.

use std::any::Any;

use super::{callbacks, steps, AttributeChange, Op};
use crate::ast::Node;
use crate::error::{Error, Result};
use crate::exec::Erased;
use crate::facts::{facts, Facts};
use crate::model::{Bound, ColumnInfo, Keyed, Model, Writable};
use crate::prelude::Draft;
use crate::types::{Bind, SqlType};
use steps::{DynFuture, Steps};

/// What the shared bodies ask of a model before they take a step.
#[allow(clippy::struct_excessive_bools, reason = "the model's own constants")]
pub(super) struct Kind {
    pub facts: &'static Facts,
    /// Whether one write is several statements.
    pub multi: bool,
    pub hooked: bool,
    pub validates: bool,
    /// Whether a database-generated column has to be put back after a write.
    pub generates: bool,
    pub all_queries: bool,
    pub query_rules: bool,
    pub counts: bool,
    pub touches: bool,
    pub dependents: bool,
    pub dependents_after: bool,
    pub normalize: Option<fn(&str, Bind) -> Bind>,
    /// Whether the chain holds only callbacks that come before the statement ([`probe::bare`]).
    pub only_before: fn(Op) -> bool,
    /// [`super::may_fill`], asked only when a rule failed.
    pub may_fill: fn() -> bool,
    /// The digests of the passwords among the values of a create, and of an update.
    pub hash: Option<fn(Values) -> DynFuture<'static, Values>>,
    pub hash_change: Option<for<'a> fn(&'a dyn Row, Sets) -> DynFuture<'a, Sets>>,
    /// [`super::scope_defaults`].
    pub scope: Option<fn(&mut Values)>,
    /// The checks of the model, [`super::plain_validation`] without any.
    pub check: Option<steps::Check>,
    pub check_generated: Option<fn(&mut Values) -> Result<()>>,
    pub count_parents: Option<steps::CountParents>,
    pub touch_parents: Option<steps::TouchParents>,
    pub cascade: Option<for<'a> fn(&'a dyn Row, Erased<'a>, bool) -> DynFuture<'a, ()>>,
    pub cascade_after: Option<for<'a> fn(&'a dyn Row, Erased<'a>) -> DynFuture<'a, ()>>,
    /// `before_delete` of a hooked model's `Callbacks`.
    pub before_delete: Option<for<'a> fn(&'a dyn Row, Erased<'a>) -> DynFuture<'a, ()>>,
    /// The destroy callbacks of a hooked model.
    pub destroying: Option<for<'a> fn(&'a dyn Row, bool) -> Result<Box<dyn DestroyCallbacks + 'a>>>,
    /// [`super::defer_write`] of a hooked model.
    pub defer: Option<Defer>,
}

type Defer = fn(&dyn Row, Op, Option<crate::exec::Written>, &Erased<'_>) -> Result<()>;

/// `$then` when the model's constants say `$when`, and else no trace of it in the application.
macro_rules! when {
    ($when:expr, $then:expr) => {
        if $when {
            Some($then)
        } else {
            None
        }
    };
}

const fn any_op(_: Op) -> bool {
    true
}

const fn never() -> bool {
    false
}

/// The steps a [`Kind`] and a decoder name, methods for the reason [`Steps`] are.
trait RowSteps: Model {
    fn only_before(op: Op) -> bool {
        Self::__chain().is_none_or(|chain| chain.only_before(op))
    }

    fn hashed(values: Values) -> DynFuture<'static, Values> {
        Box::pin(crate::password::settled::<Self, _>(values))
    }

    fn hashed_change<'a>(record: &'a dyn Row, sets: Sets) -> DynFuture<'a, Sets> {
        Box::pin(
            async move { crate::password::settled_change::<Self, _>(own(record)?, sets).await },
        )
    }

    fn check_generated(values: &mut Values) -> Result<()> {
        Self::__check_generated(&Draft::creating(values))
    }

    fn defer(
        record: &dyn Row,
        op: Op,
        written: Option<crate::exec::Written>,
        db: &Erased<'_>,
    ) -> Result<()> {
        super::defer_write::<Self, _>(own(record)?, op, written, db)
    }

    fn before_delete<'a>(record: &'a dyn Row, db: Erased<'a>) -> DynFuture<'a, ()> {
        Box::pin(async move {
            let record: &Self = own(record)?;
            record.__before_delete()?;
            record
                .__before_delete_in(&crate::exec::AsPrimary::over(&db))
                .await
        })
    }

    fn destroying(
        record: &dyn Row,
        by_association: bool,
    ) -> Result<Box<dyn DestroyCallbacks + '_>> {
        Ok(Box::new(Destroying::<Self> {
            record: own(record)?,
            by_association,
            pending: callbacks::Staged::none(),
            marker: None,
            begun: false,
        }))
    }

    fn decode(rows: &[crate::driver::Row]) -> Result<Box<dyn Row>> {
        match super::decode_returned::<Self>(rows) {
            Ok(record) => Ok(Box::new(record)),
            Err(failed) => Err(failed),
        }
    }
}

impl<M: Model> RowSteps for M {}

/// The record as its model, in a function its [`Kind`] names.
#[inline(always)]
pub(super) fn own<M: Model>(record: &dyn Row) -> Result<&M> {
    match record.any().downcast_ref() {
        Some(record) => Ok(record),
        None => Err(super::no_row()),
    }
}

impl Kind {
    #[inline(always)]
    pub(super) const fn of<M: Model>() -> &'static Self {
        const {
            &Self {
                facts: facts::<M>(),
                multi: <M::Write as crate::exec::WriteKind>::MULTI || M::QUERY_RULES,
                hooked: M::HOOKED,
                validates: steps::validates::<M>() || encrypts(M::COLUMNS),
                generates: super::generates(M::COLUMNS),
                all_queries: M::ALL_QUERIES,
                query_rules: M::QUERY_RULES,
                counts: M::COUNTS,
                touches: M::TOUCHES,
                dependents: M::DEPENDENTS,
                dependents_after: M::DEPENDENTS_AFTER,
                normalize: when!(M::NORMALIZES, M::__normalize),
                only_before: if M::HOOKED { M::only_before } else { any_op },
                may_fill: if M::HOOKED {
                    super::may_fill::<M>
                } else {
                    never
                },
                hash: when!(!M::PASSWORDS.is_empty(), M::hashed),
                hash_change: when!(!M::PASSWORDS.is_empty(), M::hashed_change),
                scope: when!(M::SCOPED || M::STI_DEFAULTS, super::scope_defaults::<M>),
                check: steps::check_of::<M>(),
                check_generated: when!(M::GENERATED, M::check_generated),
                count_parents: when!(M::COUNTS, M::count_parents),
                touch_parents: when!(M::TOUCHES, M::touch_parents),
                cascade: when!(M::DEPENDENTS, M::dependents),
                cascade_after: when!(M::DEPENDENTS_AFTER, M::dependents_after),
                before_delete: when!(M::HOOKED, M::before_delete),
                destroying: when!(M::HOOKED, M::destroying),
                defer: when!(M::HOOKED, M::defer),
            }
        }
    }
}

/// Whether a column is encrypted: such a model has [`super::plain_validation`] to pass.
const fn encrypts(columns: &[ColumnInfo]) -> bool {
    let mut at = 0;
    while at < columns.len() {
        if columns[at].encryption.is_some() {
            return true;
        }
        at += 1;
    }
    false
}

/// A stored record.
pub(super) trait Row: Bound {
    fn kind(&self) -> &'static Kind;
    fn any(&self) -> &dyn Any;
    fn into_any(self: Box<Self>) -> Box<dyn Any>;
    fn copy(&self) -> Box<dyn Row>;
    /// The key, of a model that has one.
    fn id(&self) -> Option<Bind>;
    /// Set one column, in memory only.
    fn put(&mut self, name: &'static str, bind: &Bind);
}

impl<M: Model> Row for M {
    fn kind(&self) -> &'static Kind {
        Kind::of::<M>()
    }
    fn any(&self) -> &dyn Any {
        self
    }
    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
    fn copy(&self) -> Box<dyn Row> {
        Box::new(self.clone())
    }
    fn id(&self) -> Option<Bind> {
        #[allow(
            clippy::manual_map,
            reason = "`map` on a type that names the model is one more function per model"
        )]
        match self.__key_bind() {
            Some((_, key)) => Some(key),
            None => None,
        }
    }
    fn put(&mut self, name: &'static str, bind: &Bind) {
        self.__set_bind(name, bind);
    }
}

/// Queue what the commit and rollback of a written record call ([`super::defer_write`]).
pub(super) fn deferred(
    record: &dyn Row,
    op: Op,
    written: Option<crate::exec::Written>,
    db: &Erased<'_>,
) -> Result<()> {
    let kind = record.kind();
    match kind.defer {
        Some(defer) => defer(record, op, written, db),
        None => super::defer_written(
            std::sync::Arc::new(super::Unhooked(record.copy())),
            kind.facts.type_id,
            record.id(),
            false,
            op,
            written,
            db,
        ),
    }
}

/// A record with a key.
pub(super) trait KeyedRow: Row {
    fn key_columns(&self) -> &'static [&'static str];
    fn key_bind(&self) -> Bind;
    /// The key as its type prints it.
    fn key_text(&self) -> String;
    /// The columns of `query_constraints` with their values.
    fn address(&self) -> Option<Vec<(&'static str, Bind)>>;
    /// The default scope that reaches a record's own writes.
    fn scope(&self) -> Option<Node>;
}

impl<M: Keyed> KeyedRow for M {
    fn key_columns(&self) -> &'static [&'static str] {
        M::KEY_COLUMNS
    }
    fn key_bind(&self) -> Bind {
        self.key().to_bind()
    }
    fn key_text(&self) -> String {
        format!("{:?}", self.key())
    }
    fn address(&self) -> Option<Vec<(&'static str, Bind)>> {
        self.__address()
    }
    fn scope(&self) -> Option<Node> {
        if !M::ALL_QUERIES {
            return None;
        }
        super::scope_condition(
            facts::<M>(),
            M::__all_queries_scope(crate::query::Query::<M>::raw()).into_ast(),
        )
    }
}

/// A record a delete can be asked of.
pub(super) trait Destroys: KeyedRow {
    /// A copy for a delete that outlives its caller.
    fn held(&self) -> Box<dyn Destroys>;
}

impl<M: Keyed> Destroys for M {
    fn held(&self) -> Box<dyn Destroys> {
        Box::new(self.clone())
    }
}

/// The destroy callbacks of one record, in the order [`super::delete_body`] asks for them.
pub(super) trait DestroyCallbacks: Send {
    /// Those that come before the cascade.
    fn before_cascade(&mut self) -> Result<Begun>;
    /// The row is gone under a cascade that never ran.
    fn unwind_marked(&mut self);
    /// The cascade failed.
    fn unwind(&mut self);
    /// Those the cascade comes before.
    fn after_cascade(&mut self) -> Result<Begun>;
    /// The after halves of a destroy its `around_destroy` did not yield to.
    fn skipped(self: Box<Self>) -> Result<()>;
    /// The after halves.
    fn settle<'a>(self: Box<Self>, db: Erased<'a>, deferred: bool) -> DynFuture<'a, ()>
    where
        Self: 'a;
}

/// Whether the callbacks let the destroy go on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Begun {
    Yes,
    Skipped,
}

struct Destroying<'r, M: Model> {
    record: &'r M,
    by_association: bool,
    pending: callbacks::Staged<M>,
    /// `dependents()`: what the callbacks before the marker began, and where the marker stands.
    marker: Option<(usize, callbacks::Staged<M>)>,
    begun: bool,
}

impl<M: Model> Destroying<'_, M> {
    const fn went(&self) -> Begun {
        if self.pending.skipped().is_some() {
            Begun::Skipped
        } else {
            Begun::Yes
        }
    }
}

impl<M: Model> DestroyCallbacks for Destroying<'_, M> {
    fn before_cascade(&mut self) -> Result<Begun> {
        let Some(chain) = M::__chain() else {
            return Ok(Begun::Yes);
        };
        match chain.dependents_mark() {
            Some(at) if M::DEPENDENTS => {
                let staged = chain.before_destroy_until(self.record, self.by_association, at)?;
                if staged.skipped().is_some() {
                    self.pending = staged;
                    return Ok(Begun::Skipped);
                }
                self.marker = Some((at, staged));
            }
            _ if chain.hooks_before_dependents() => {
                self.pending = chain.begin_destroy(self.record, self.by_association)?;
                self.begun = true;
            }
            _ => {}
        }
        Ok(self.went())
    }

    fn unwind_marked(&mut self) {
        if let (Some(chain), Some((_, staged))) = (M::__chain(), self.marker.as_mut()) {
            chain.unwind_destroy(staged);
        }
    }

    fn unwind(&mut self) {
        if let Some(chain) = M::__chain() {
            chain.unwind_destroy(&mut self.pending);
        }
        self.unwind_marked();
    }

    fn after_cascade(&mut self) -> Result<Begun> {
        let Some(chain) = M::__chain().filter(|_| !self.begun) else {
            return Ok(Begun::Yes);
        };
        let (record, by_association) = (self.record, self.by_association);
        self.pending = match self.marker.take() {
            Some((at, staged)) => chain.begin_destroy_from(record, by_association, at, staged)?,
            None => chain.begin_destroy(record, by_association)?,
        };
        Ok(self.went())
    }

    fn skipped(self: Box<Self>) -> Result<()> {
        if let Some(chain) = M::__chain() {
            chain.finish_destroy(self.record, self.pending)?;
        }
        Err(Error::aborted::<M>(Op::Delete))
    }

    fn settle<'a>(self: Box<Self>, db: Erased<'a>, deferred: bool) -> DynFuture<'a, ()>
    where
        Self: 'a,
    {
        steps::settle_deleted(self.record, db, self.pending, deferred)
    }
}

/// The values of a row to insert, or the sets of an update.
pub(super) type Values = Vec<(&'static str, Bind)>;
pub(super) type Sets = Vec<(&'static str, Node)>;

/// A row to insert, as [`super::insert_row`] sees it.
pub(super) trait Create: Send {
    fn kind(&self) -> &'static Kind;
    /// `before_save` and `before_create` of the model's `Callbacks`.
    fn before<'a>(&'a self, _values: &'a mut Values, _db: Erased<'a>) -> DynFuture<'a, ()> {
        steps::nothing()
    }
    /// The chain up to the statement.
    fn begin(&mut self, _values: &mut Values) -> Result<()> {
        Ok(())
    }
    fn decode(&mut self, rows: &[crate::driver::Row]) -> Result<()>;
    fn put_back(&mut self, values: &[(&'static str, Bind)]);
    /// The stored record. Only after [`Create::decode`].
    fn stored(&self) -> Result<&dyn Row>;
    fn settle<'a>(&'a mut self, _db: Erased<'a>) -> DynFuture<'a, ()> {
        steps::nothing()
    }
}

/// A row to insert that owns all it needs, in a box only when it has callbacks.
pub(super) enum New {
    Plain(PlainCreate),
    Hooked(Box<dyn CreateHooked>),
}

/// A [`Create`] that gives its record back untyped.
pub(super) trait CreateHooked: Create {
    fn into_stored(self: Box<Self>) -> Option<Box<dyn Any>>;
}

impl New {
    #[inline(always)]
    pub(super) fn of<M: Model>() -> Self {
        let of = const {
            if M::HOOKED {
                hooked_create::<M>
            } else {
                plain_create::<M> as fn() -> Self
            }
        };
        of()
    }

    /// The stored record, of the model this was made for.
    #[inline(always)]
    pub(super) fn taken<M: Model>(self) -> Result<M> {
        unboxed(self.untyped())
    }

    fn untyped(self) -> Option<Box<dyn Any>> {
        match self {
            Self::Plain(new) => new.stored.map(|row| row.into_any()),
            Self::Hooked(new) => new.into_stored(),
        }
    }
}

#[inline(always)]
fn unboxed<M: Model>(stored: Option<Box<dyn Any>>) -> Result<M> {
    if let Some(stored) = stored
        && let Ok(record) = stored.downcast()
    {
        return Ok(*record);
    }
    Err(super::no_row())
}

#[inline(always)]
fn hooked_create<M: Model>() -> New {
    New::Hooked(Box::new(Creating::<M, _>::new(callbacks::NoKids)))
}

#[inline(always)]
fn plain_create<M: Model>() -> New {
    New::Plain(PlainCreate {
        kind: Kind::of::<M>(),
        decode: M::decode,
        stored: None,
    })
}

impl std::ops::Deref for New {
    type Target = dyn Create;
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Plain(new) => new,
            Self::Hooked(new) => &**new,
        }
    }
}

impl std::ops::DerefMut for New {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Plain(new) => new,
            Self::Hooked(new) => &mut **new,
        }
    }
}

/// The row of a model without callbacks.
pub(super) struct PlainCreate {
    kind: &'static Kind,
    decode: fn(&[crate::driver::Row]) -> Result<Box<dyn Row>>,
    stored: Option<Box<dyn Row>>,
}

/// Set `values` on a record in memory.
pub(super) fn put_all(record: &mut dyn Row, values: &[(&'static str, Bind)]) {
    for (name, bind) in values {
        record.put(name, bind);
    }
}

impl Create for PlainCreate {
    fn kind(&self) -> &'static Kind {
        self.kind
    }
    fn decode(&mut self, rows: &[crate::driver::Row]) -> Result<()> {
        self.stored = Some((self.decode)(rows)?);
        Ok(())
    }
    fn put_back(&mut self, values: &[(&'static str, Bind)]) {
        if let Some(stored) = &mut self.stored {
            put_all(&mut **stored, values);
        }
    }
    fn stored(&self) -> Result<&dyn Row> {
        self.stored.as_deref().ok_or_else(super::no_row)
    }
}

pub(super) struct Creating<M: Model, K> {
    kids: K,
    pending: callbacks::Staged<M>,
    stored: Option<M>,
}

impl<M: Model, K> Creating<M, K> {
    pub(super) const fn new(kids: K) -> Self {
        Self {
            kids,
            pending: callbacks::Staged::none(),
            stored: None,
        }
    }

    pub(super) fn finish(self) -> Result<M> {
        super::committed(self.stored)
    }
}

impl<M: Model> CreateHooked for Creating<M, callbacks::NoKids> {
    fn into_stored(self: Box<Self>) -> Option<Box<dyn Any>> {
        Some(Box::new(self.stored?))
    }
}

impl<M: Model, K: callbacks::Interleaved<M>> Create for Creating<M, K> {
    fn kind(&self) -> &'static Kind {
        Kind::of::<M>()
    }
    fn before<'a>(&'a self, values: &'a mut Values, db: Erased<'a>) -> DynFuture<'a, ()> {
        if !M::HOOKED {
            return steps::nothing();
        }
        Box::pin(async move {
            M::__before_create(&mut Draft::creating(values))?;
            steps::before_write_in::<M>(&mut Draft::creating(values), Op::Create, db).await
        })
    }
    fn begin(&mut self, values: &mut Values) -> Result<()> {
        if M::HOOKED
            && let Some(chain) = M::__chain()
        {
            let pending = chain.begin(&mut Draft::creating(values), Op::Create)?;
            if pending.skipped().is_some() {
                // An `around_*` that did not yield: Rails' record is unsaved, in memory, and still gets its after halves and
                // `after_*` callbacks. A create has no stored row to hand them (the key is not assigned), so it ends as a
                // halt, after halves only.
                chain.unwind_skipped(pending);
                return Err(Error::aborted::<M>(Op::Create));
            }
            self.pending = pending;
        }
        Ok(())
    }
    fn decode(&mut self, rows: &[crate::driver::Row]) -> Result<()> {
        self.stored = Some(super::decode_returned::<M>(rows)?);
        Ok(())
    }
    fn put_back(&mut self, values: &[(&'static str, Bind)]) {
        if let Some(stored) = &mut self.stored {
            put_all(stored, values);
        }
    }
    fn stored(&self) -> Result<&dyn Row> {
        match &self.stored {
            Some(stored) => Ok(stored),
            None => Err(super::no_row()),
        }
    }
    fn settle<'a>(&'a mut self, db: Erased<'a>) -> DynFuture<'a, ()> {
        let Some(stored) = self.stored.as_ref() else {
            return steps::nothing();
        };
        let pending = std::mem::replace(&mut self.pending, callbacks::Staged::none());
        steps::settle(stored, Op::Create, db, pending, &mut self.kids)
    }
}

/// A stored record to update, as [`super::update_row`] sees it.
pub(super) trait Update: Send {
    fn record(&self) -> &dyn KeyedRow;
    /// `before_save` and `before_update` of the model's `Callbacks`.
    fn before<'a>(&'a self, _sets: &'a mut Sets, _db: Erased<'a>) -> DynFuture<'a, ()> {
        steps::nothing()
    }
    /// The chain up to the statement: `true` when an `around_update` did not yield.
    fn begin(&mut self, _sets: &mut Sets) -> Result<bool> {
        Ok(false)
    }
    /// The stored row worked out from `sets`, `false` when it has to be read back.
    fn apply(&mut self, sets: &[(&'static str, Node)], bump: Option<(&'static str, Bind)>) -> bool;
    /// [`apply`](Self::apply) on the record itself: what it was is gone afterwards, its key is not.
    fn apply_in_place(&mut self, sets: &[(&'static str, Node)]) -> bool;
    fn decode(&mut self, rows: &[crate::driver::Row]) -> Result<()>;
    fn put_back(&mut self, values: &[(&'static str, Bind)]);
    /// [`put_back`](Self::put_back), into the record itself when nothing was stored.
    fn refresh(&mut self, values: &[(&'static str, Bind)]);
    /// The row as stored, the record itself before that.
    fn stored(&self) -> &dyn Row;
    fn settle<'a>(&'a mut self, _db: Erased<'a>) -> DynFuture<'a, ()> {
        steps::nothing()
    }
}

/// An update that owns its record, as [`New`] is for a create.
pub(super) enum Edit {
    Plain(PlainUpdate),
    Hooked(Box<dyn UpdateHooked>),
}

/// An [`Update`] that gives its record back untyped.
pub(super) trait UpdateHooked: Update {
    fn into_stored(self: Box<Self>) -> Box<dyn Any>;
}

impl Edit {
    #[inline(always)]
    pub(super) fn of<M: Keyed + Writable>(record: M) -> Self {
        let of = const {
            if M::HOOKED {
                hooked_update::<M>
            } else {
                plain_update::<M> as fn(M) -> Self
            }
        };
        of(record)
    }

    /// The row as stored, of the model this was made for: the record itself when nothing differed.
    #[inline(always)]
    pub(super) fn taken<M: Model>(self) -> Result<M> {
        unboxed(Some(self.untyped()))
    }

    fn untyped(self) -> Box<dyn Any> {
        match self {
            Self::Plain(done) => match done.stored {
                Some(stored) => stored.into_any(),
                None => done.record.into_any(),
            },
            Self::Hooked(done) => done.into_stored(),
        }
    }
}

#[inline(always)]
fn hooked_update<M: Keyed + Writable>(record: M) -> Edit {
    Edit::Hooked(Box::new(Updating::new(record, callbacks::NoKids)))
}

#[inline(always)]
fn plain_update<M: Keyed + Writable>(record: M) -> Edit {
    Edit::Plain(PlainUpdate {
        record: Box::new(record),
        decode: M::decode,
        stored: None,
    })
}

impl std::ops::Deref for Edit {
    type Target = dyn Update;
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Plain(row) => row,
            Self::Hooked(row) => &**row,
        }
    }
}

impl std::ops::DerefMut for Edit {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Plain(row) => row,
            Self::Hooked(row) => &mut **row,
        }
    }
}

/// The record of a model without callbacks.
pub(super) struct PlainUpdate {
    record: Box<dyn KeyedRow>,
    decode: fn(&[crate::driver::Row]) -> Result<Box<dyn Row>>,
    stored: Option<Box<dyn Row>>,
}

impl Update for PlainUpdate {
    fn record(&self) -> &dyn KeyedRow {
        &*self.record
    }
    fn apply(&mut self, sets: &[(&'static str, Node)], bump: Option<(&'static str, Bind)>) -> bool {
        let Some(binds) = super::memory_binds(sets, bump) else {
            return false;
        };
        let mut stored = self.record.copy();
        let held = super::put_in_memory(&mut *stored, &binds);
        self.stored = held.then_some(stored);
        held
    }
    fn apply_in_place(&mut self, sets: &[(&'static str, Node)]) -> bool {
        super::updated_in_place(&mut *self.record, sets)
    }
    fn decode(&mut self, rows: &[crate::driver::Row]) -> Result<()> {
        self.stored = Some((self.decode)(rows)?);
        Ok(())
    }
    fn put_back(&mut self, values: &[(&'static str, Bind)]) {
        if let Some(stored) = &mut self.stored {
            put_all(&mut **stored, values);
        }
    }
    fn refresh(&mut self, values: &[(&'static str, Bind)]) {
        match &mut self.stored {
            Some(stored) => put_all(&mut **stored, values),
            None => put_all(&mut *self.record, values),
        }
    }
    fn stored(&self) -> &dyn Row {
        match &self.stored {
            Some(stored) => &**stored,
            None => &*self.record,
        }
    }
}

pub(super) struct Updating<M: Model, K> {
    record: M,
    kids: K,
    pending: callbacks::Staged<M>,
    stored: Option<M>,
}

impl<M: Model, K> Updating<M, K> {
    pub(super) const fn new(record: M, kids: K) -> Self {
        Self {
            record,
            kids,
            pending: callbacks::Staged::none(),
            stored: None,
        }
    }

    /// The row as stored: the record itself when nothing differed.
    pub(super) fn finish(self) -> M {
        self.stored.unwrap_or(self.record)
    }
}

impl<M: Keyed + Writable> UpdateHooked for Updating<M, callbacks::NoKids> {
    fn into_stored(self: Box<Self>) -> Box<dyn Any> {
        Box::new(self.finish())
    }
}

/// The saved changes of an update, typed.
pub(super) fn typed<M: Model>(changes: Vec<super::Changed>) -> Vec<AttributeChange<M>> {
    changes
        .into_iter()
        .map(|(name, was, now)| AttributeChange::new(name, was, now))
        .collect()
}

impl<M: Keyed + Writable, K: callbacks::Interleaved<M>> Update for Updating<M, K> {
    fn record(&self) -> &dyn KeyedRow {
        &self.record
    }
    fn before<'a>(&'a self, sets: &'a mut Sets, db: Erased<'a>) -> DynFuture<'a, ()> {
        if !M::HOOKED {
            return steps::nothing();
        }
        let record = &self.record;
        Box::pin(async move {
            M::__before_update(&mut Draft::updating(record, sets))?;
            steps::before_write_in(&mut Draft::updating(record, sets), Op::Update, db).await
        })
    }
    fn begin(&mut self, sets: &mut Sets) -> Result<bool> {
        if M::HOOKED
            && let Some(chain) = M::__chain()
        {
            let pending = chain.begin(&mut Draft::updating(&self.record, sets), Op::Update)?;
            if let Some(skipped) = pending.skipped() {
                // An `around_*` that did not yield: nothing is written, the record is as it was, and the after halves
                // and `after_*` callbacks still run. An `around_save` makes the update `false`, an `around_update` leaves it
                // a success (`create_or_update` returns `result != false`).
                chain.finish_skipped(&self.record, Op::Update, pending)?;
                return match skipped {
                    callbacks::Skipped::Save => Err(Error::aborted::<M>(Op::Update)),
                    callbacks::Skipped::Write => Ok(true),
                };
            }
            self.pending = pending;
        }
        Ok(false)
    }
    fn apply(&mut self, sets: &[(&'static str, Node)], bump: Option<(&'static str, Bind)>) -> bool {
        self.stored = super::updated_in_memory::<M>(&self.record, sets, bump);
        self.stored.is_some()
    }
    fn apply_in_place(&mut self, sets: &[(&'static str, Node)]) -> bool {
        super::updated_in_place(&mut self.record, sets)
    }
    fn decode(&mut self, rows: &[crate::driver::Row]) -> Result<()> {
        self.stored = Some(super::decode_returned::<M>(rows)?);
        Ok(())
    }
    fn put_back(&mut self, values: &[(&'static str, Bind)]) {
        if let Some(stored) = &mut self.stored {
            put_all(stored, values);
        }
    }
    fn refresh(&mut self, values: &[(&'static str, Bind)]) {
        put_all(self.stored.as_mut().unwrap_or(&mut self.record), values);
    }
    fn stored(&self) -> &dyn Row {
        self.stored.as_ref().unwrap_or(&self.record)
    }
    fn settle<'a>(&'a mut self, db: Erased<'a>) -> DynFuture<'a, ()> {
        if !M::HOOKED {
            return steps::nothing();
        }
        let pending = std::mem::replace(&mut self.pending, callbacks::Staged::none());
        let stored = self.stored.as_ref().unwrap_or(&self.record);
        steps::settle(stored, Op::Update, db, pending, &mut self.kids)
    }
}
