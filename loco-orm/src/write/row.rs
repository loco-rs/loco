//! A record without its type, as the steps of a write see it.
//!
//! A write runs one body for every model, compiled with this crate, on these traits. What only
//! some models do is a function pointer in their [`Kind`], chosen by the model's constants, so
//! the others do not compile it. The callbacks a model declares are called the same way, through its
//! [`Hooks`]: a model that gains its first callback adds the functions of that table to the
//! application, not another copy of the write.

use std::any::Any;

use super::{callbacks, steps, AttributeChange, Op};
use crate::ast::Node;
use crate::error::{Error, Result};
use crate::exec::{AsPrimary, Db, Erased, Transaction};
use crate::facts::{facts, Facts};
use crate::model::{Bound, ColumnInfo, DraftCore, DraftSlot, Keyed, Model, Writable};
use crate::prelude::Draft;
use crate::types::{Bind, SqlType};
use callbacks::ChainCore;
use steps::{DynFuture, Steps};

/// What the shared bodies ask of a model before they take a step.
#[allow(clippy::struct_excessive_bools, reason = "the model's own constants")]
pub(super) struct Kind {
    pub facts: &'static Facts,
    /// Whether one write is several statements.
    pub multi: bool,
    pub hooked: bool,
    pub validates: bool,
    /// Whether the model declares rules.
    pub validated: bool,
    /// Whether a `belongs_to .. default = f` runs before validation.
    pub defaults: bool,
    /// Whether a database-generated column has to be put back after a write.
    pub generates: bool,
    pub all_queries: bool,
    pub query_rules: bool,
    pub counts: bool,
    pub touches: bool,
    pub dependents: bool,
    pub dependents_after: bool,
    pub normalize: Option<fn(&str, Bind) -> Bind>,
    /// The digests of the passwords among the values of a create, and of an update.
    pub hash: Option<fn(Values) -> DynFuture<'static, Values>>,
    pub hash_change: Option<for<'a> fn(&'a dyn Row, Sets) -> DynFuture<'a, Sets>>,
    /// [`super::scope_defaults`].
    pub scope: Option<fn(&mut Values)>,
    /// The rules of a model whose checks are nothing else.
    pub check: Option<steps::Check>,
    /// The checks of the others, and the callbacks that see a draft.
    pub drafted: Option<steps::Drafts>,
    pub check_generated: Option<fn(&mut Values) -> Result<()>>,
    pub count_parents: Option<steps::CountParents>,
    pub touch_parents: Option<steps::TouchParents>,
    pub cascade: Option<for<'a> fn(&'a dyn Row, Erased<'a>, bool) -> DynFuture<'a, ()>>,
    pub cascade_after: Option<for<'a> fn(&'a dyn Row, Erased<'a>) -> DynFuture<'a, ()>>,
    /// The callbacks of a hooked model.
    pub hooks: Option<Hooks>,
}

/// How the callbacks of a model are reached.
pub(super) struct Hooks {
    chain: fn() -> Option<&'static ChainCore>,
    typed: for<'a> fn(&'a dyn Row) -> Result<&'a dyn Hooked>,
}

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

/// The steps a [`Kind`] and a decoder name, methods for the reason [`Steps`] are.
trait RowSteps: Model {
    fn hashed(values: Values) -> DynFuture<'static, Values> {
        Box::pin(crate::password::settled::<Self, _>(values))
    }

    fn hashed_change(record: &dyn Row, sets: Sets) -> DynFuture<'_, Sets> {
        Box::pin(
            async move { crate::password::settled_change::<Self, _>(own(record)?, sets).await },
        )
    }

    fn check_generated(values: &mut Values) -> Result<()> {
        Self::__check_generated(&Draft::creating(values))
    }

    fn typed(record: &dyn Row) -> Result<&dyn Hooked> {
        match own::<Self>(record) {
            Ok(record) => Ok(record),
            Err(other) => Err(other),
        }
    }

    fn decode(rows: Vec<crate::driver::Row>) -> Result<Box<dyn Row>> {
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
                validated: M::VALIDATED,
                defaults: M::DEFAULTS,
                generates: super::generates(M::COLUMNS),
                all_queries: M::ALL_QUERIES,
                query_rules: M::QUERY_RULES,
                counts: M::COUNTS,
                touches: M::TOUCHES,
                dependents: M::DEPENDENTS,
                dependents_after: M::DEPENDENTS_AFTER,
                normalize: when!(M::NORMALIZES, M::__normalize),
                hash: when!(!M::PASSWORDS.is_empty(), M::hashed),
                hash_change: when!(!M::PASSWORDS.is_empty(), M::hashed_change),
                scope: when!(M::SCOPED || M::STI_DEFAULTS, super::scope_defaults::<M>),
                check: when!(!steps::drafts::<M>() && M::VALIDATED, M::own_rules),
                drafted: when!(steps::drafts::<M>(), M::drafted),
                check_generated: when!(M::GENERATED, M::check_generated),
                count_parents: when!(M::COUNTS, M::count_parents),
                touch_parents: when!(M::TOUCHES, M::touch_parents),
                cascade: when!(M::DEPENDENTS, M::dependents),
                cascade_after: when!(M::DEPENDENTS_AFTER, M::dependents_after),
                hooks: when!(
                    M::HOOKED,
                    Hooks {
                        chain: M::__chain,
                        typed: M::typed,
                    }
                ),
            }
        }
    }

    /// The callbacks the model registered.
    pub(super) fn chain(&self) -> Option<&'static ChainCore> {
        (self.hooks.as_ref()?.chain)()
    }

    /// Whether the chain holds only callbacks that come before the statement ([`super::probe::bare`]).
    pub(super) fn only_before(&self, op: Op) -> bool {
        self.chain().is_none_or(|chain| chain.only_before(op))
    }

    /// Whether a callback that runs after the rules may set a column.
    pub(super) fn may_fill(&self) -> bool {
        self.chain().is_some_and(ChainCore::fills_after_validation)
    }

    /// The record with its callbacks, `None` for a model without.
    pub(super) fn hooked_row<'a>(&self, record: &'a dyn Row) -> Result<Option<&'a dyn Hooked>> {
        match &self.hooks {
            Some(hooks) => (hooks.typed)(record).map(Some),
            None => Ok(None),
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

/// The `Callbacks` of a stored record, each as [`Model`] forwards it. A default hook is a future that
/// is ready, the same one for every model.
pub(super) trait Hooked: Row {
    fn before_delete(&self) -> Result<()>;
    fn before_delete_in<'a>(&'a self, db: &'a AsPrimary<'a, Erased<'a>>) -> DynFuture<'a, ()>;
    fn after_write<'a>(&'a self, op: Op, db: &'a Erased<'a>) -> DynFuture<'a, ()>;
    fn after_write_in<'a>(&'a self, op: Op, db: &'a AsPrimary<'a, Erased<'a>>)
        -> DynFuture<'a, ()>;
    fn before_commit(&self, op: Op) -> Result<()>;
    fn before_commit_in<'a>(&'a self, op: Op, tx: &'a Transaction<'_>) -> DynFuture<'a, ()>;
    fn after_commit(&self, op: Op, in_order: bool) -> Result<()>;
    fn after_commit_in<'a>(&'a self, op: Op, pool: &'a Db) -> DynFuture<'a, ()>;
    fn after_rollback(&self, op: Op, in_order: bool) -> Result<()>;
}

impl<M: Model> Hooked for M {
    fn before_delete(&self) -> Result<()> {
        self.__before_delete()
    }
    fn before_delete_in<'a>(&'a self, db: &'a AsPrimary<'a, Erased<'a>>) -> DynFuture<'a, ()> {
        Box::pin(self.__before_delete_in(db))
    }
    fn after_write<'a>(&'a self, op: Op, db: &'a Erased<'a>) -> DynFuture<'a, ()> {
        Box::pin(self.__after_write(op, db))
    }
    fn after_write_in<'a>(
        &'a self,
        op: Op,
        db: &'a AsPrimary<'a, Erased<'a>>,
    ) -> DynFuture<'a, ()> {
        Box::pin(self.__after_write_in(op, db))
    }
    fn before_commit(&self, op: Op) -> Result<()> {
        self.__before_commit(op)
    }
    fn before_commit_in<'a>(&'a self, op: Op, tx: &'a Transaction<'_>) -> DynFuture<'a, ()> {
        Box::pin(self.__before_commit_in(op, tx))
    }
    fn after_commit(&self, op: Op, in_order: bool) -> Result<()> {
        self.__after_commit(op, in_order)
    }
    fn after_commit_in<'a>(&'a self, op: Op, pool: &'a Db) -> DynFuture<'a, ()> {
        Box::pin(self.__after_commit_in(op, pool))
    }
    fn after_rollback(&self, op: Op, in_order: bool) -> Result<()> {
        self.__after_rollback(op, in_order)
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

/// Whether the callbacks let the destroy go on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Begun {
    Yes,
    Skipped,
}

/// The destroy callbacks of one record, in the order [`super::delete_body`] asks for them.
pub(super) struct Destroying<'r> {
    record: &'r dyn Row,
    chain: Option<&'static ChainCore>,
    by_association: bool,
    pending: callbacks::Staged,
    /// `dependents()`: what the callbacks before the marker began, and where the marker stands.
    marker: Option<(usize, callbacks::Staged)>,
    begun: bool,
}

impl<'r> Destroying<'r> {
    pub(super) fn of(record: &'r dyn Row, by_association: bool) -> Self {
        Self {
            record,
            chain: record.kind().chain(),
            by_association,
            pending: callbacks::Staged::none(),
            marker: None,
            begun: false,
        }
    }

    const fn went(&self) -> Begun {
        if self.pending.skipped().is_some() {
            Begun::Skipped
        } else {
            Begun::Yes
        }
    }

    /// Those that come before the cascade.
    pub(super) fn before_cascade(&mut self) -> Result<Begun> {
        let Some(chain) = self.chain else {
            return Ok(Begun::Yes);
        };
        match chain.dependents_mark() {
            Some(at) if self.record.kind().dependents => {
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

    /// The row is gone under a cascade that never ran.
    pub(super) fn unwind_marked(&mut self) {
        if let (Some(chain), Some((_, staged))) = (self.chain, self.marker.as_mut()) {
            chain.unwind_destroy(staged);
        }
    }

    /// The cascade failed.
    pub(super) fn unwind(&mut self) {
        if let Some(chain) = self.chain {
            chain.unwind_destroy(&mut self.pending);
        }
        self.unwind_marked();
    }

    /// Those the cascade comes before.
    pub(super) fn after_cascade(&mut self) -> Result<Begun> {
        let Some(chain) = self.chain.filter(|_| !self.begun) else {
            return Ok(Begun::Yes);
        };
        let (record, by_association) = (self.record, self.by_association);
        self.pending = match self.marker.take() {
            Some((at, staged)) => chain.begin_destroy_from(record, by_association, at, staged)?,
            None => chain.begin_destroy(record, by_association)?,
        };
        Ok(self.went())
    }

    /// The after halves of a destroy its `around_destroy` did not yield to.
    pub(super) fn skipped(self) -> Result<()> {
        if let Some(chain) = self.chain {
            chain.finish_destroy(self.record, self.pending)?;
        }
        Err(aborted(self.record.kind(), Op::Delete))
    }

    /// The after halves.
    pub(super) fn settle(self, db: Erased<'r>, deferred: bool) -> DynFuture<'r, ()> {
        steps::settle_deleted(self.record, db, self.pending, deferred)
    }

    /// The after halves of a destroy whose row was gone already: nothing was written, so no commit
    /// callback follows.
    pub(super) fn settle_gone(self, db: Erased<'r>) -> DynFuture<'r, ()> {
        steps::settle_gone(self.record, db, self.pending)
    }
}

const fn aborted(kind: &Kind, operation: Op) -> Error {
    Error::Aborted {
        model: kind.facts.name,
        operation,
    }
}

/// The values of a row to insert, or the sets of an update.
pub(super) type Values = Vec<(&'static str, Bind)>;
pub(super) type Sets = Vec<(&'static str, Node)>;

/// A row to insert, as [`super::insert_row`] sees it.
pub(super) trait Create: Send {
    fn kind(&self) -> &'static Kind;
    /// `before_save` and `before_create` of the model's `Callbacks`.
    fn before<'a>(&'a self, values: &'a mut Values, db: Erased<'a>) -> DynFuture<'a, ()>;
    /// The chain up to the statement.
    fn begin(&mut self, values: &mut Values) -> Result<()>;
    fn decode(&mut self, rows: Vec<crate::driver::Row>) -> Result<()>;
    fn put_back(&mut self, values: &[(&'static str, Bind)]);
    /// The stored record. Only after [`Create::decode`].
    fn stored(&self) -> Result<&dyn Row>;
    fn settle<'a>(&'a mut self, db: Erased<'a>) -> DynFuture<'a, ()>;
}

/// A row to insert that is not part of a graph.
pub(super) type New = Creating<callbacks::NoKids>;

impl New {
    #[inline(always)]
    pub(super) fn of<M: Model>() -> Self {
        Self::with::<M>(callbacks::NoKids)
    }
}

/// A row to insert. It names its model by [`Kind`] only, so every model shares its steps.
pub(super) struct Creating<K> {
    kind: &'static Kind,
    decode: fn(Vec<crate::driver::Row>) -> Result<Box<dyn Row>>,
    stored: Option<Box<dyn Row>>,
    /// What the chain began. In a box: most models have no chain.
    pending: Option<Box<callbacks::Staged>>,
    kids: K,
}

impl<K> Creating<K> {
    #[inline(always)]
    pub(super) fn with<M: Model>(kids: K) -> Self {
        Self {
            kind: Kind::of::<M>(),
            decode: M::decode,
            stored: None,
            pending: None,
            kids,
        }
    }

    /// The stored record, of the model this was made for.
    #[inline(always)]
    pub(super) fn taken<M: Model>(self) -> Result<M> {
        unboxed(any_of(self.stored))
    }
}

fn any_of(stored: Option<Box<dyn Row>>) -> Option<Box<dyn Any>> {
    stored.map(Row::into_any)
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

/// The after halves a chain began, to be run once.
fn begun(pending: &mut Option<Box<callbacks::Staged>>) -> callbacks::Staged {
    pending
        .take()
        .map_or_else(callbacks::Staged::none, |pending| *pending)
}

/// Set `values` on a record in memory.
pub(super) fn put_all(record: &mut dyn Row, values: &[(&'static str, Bind)]) {
    for (name, bind) in values {
        record.put(name, bind);
    }
}

impl<K: callbacks::Interleaved> Create for Creating<K> {
    fn kind(&self) -> &'static Kind {
        self.kind
    }
    fn before<'a>(&'a self, values: &'a mut Values, db: Erased<'a>) -> DynFuture<'a, ()> {
        let slot = DraftSlot::Create(values);
        steps::before(self.kind, slot, None, Op::Create, db)
    }
    fn begin(&mut self, values: &mut Values) -> Result<()> {
        if let Some(chain) = self.kind.chain() {
            let mut draft = DraftCore::new(DraftSlot::Create(values), None, self.kind.facts);
            let pending = chain.begin(&mut draft, Op::Create)?;
            if pending.skipped().is_some() {
                // An `around_*` that did not yield: Rails' record is unsaved, in memory, and still gets its after halves and
                // `after_*` callbacks. A create has no stored row to hand them (the key is not assigned), so it ends as a
                // halt, after halves only.
                chain.unwind_skipped(pending);
                return Err(aborted(self.kind, Op::Create));
            }
            self.pending = Some(Box::new(pending));
        }
        Ok(())
    }
    fn decode(&mut self, rows: Vec<crate::driver::Row>) -> Result<()> {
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
    fn settle<'a>(&'a mut self, db: Erased<'a>) -> DynFuture<'a, ()> {
        let Some(stored) = self.stored.as_deref() else {
            return steps::nothing();
        };
        let pending = begun(&mut self.pending);
        steps::settle(stored, Op::Create, db, pending, &mut self.kids)
    }
}

/// A stored record to update, as [`super::update_row`] sees it.
pub(super) trait Update: Send {
    fn record(&self) -> &dyn KeyedRow;
    /// `before_save` and `before_update` of the model's `Callbacks`.
    fn before<'a>(&'a self, sets: &'a mut Sets, db: Erased<'a>) -> DynFuture<'a, ()>;
    /// The chain up to the statement: `true` when an `around_update` did not yield.
    fn begin(&mut self, sets: &mut Sets) -> Result<bool>;
    /// The stored row worked out from `sets`, `false` when it has to be read back.
    fn apply(&mut self, sets: &[(&'static str, Node)], bump: Option<(&'static str, Bind)>) -> bool;
    /// [`apply`](Self::apply) on the record itself: what it was is gone afterwards, its key is not.
    fn apply_in_place(&mut self, sets: &[(&'static str, Node)]) -> bool;
    fn decode(&mut self, rows: Vec<crate::driver::Row>) -> Result<()>;
    fn put_back(&mut self, values: &[(&'static str, Bind)]);
    /// [`put_back`](Self::put_back), into the record itself when nothing was stored.
    fn refresh(&mut self, values: &[(&'static str, Bind)]);
    /// Assign `#[transient]` values to the record itself.
    fn keep(&mut self, values: &[(&'static str, Bind)]);
    /// The row as stored, the record itself before that.
    fn stored(&self) -> &dyn Row;
    fn settle<'a>(&'a mut self, db: Erased<'a>) -> DynFuture<'a, ()>;
}

/// An update that is not part of a graph.
pub(super) type Edit = Updating<callbacks::NoKids>;

impl Edit {
    #[inline(always)]
    pub(super) fn of<M: Keyed + Writable>(record: M) -> Self {
        Self::with(record, callbacks::NoKids)
    }
}

/// An update and its record, without their model as [`Creating`] is.
pub(super) struct Updating<K> {
    record: Box<dyn KeyedRow>,
    decode: fn(Vec<crate::driver::Row>) -> Result<Box<dyn Row>>,
    stored: Option<Box<dyn Row>>,
    pending: Option<Box<callbacks::Staged>>,
    kids: K,
}

impl<K> Updating<K> {
    #[inline(always)]
    pub(super) fn with<M: Keyed + Writable>(record: M, kids: K) -> Self {
        Self {
            record: Box::new(record),
            decode: M::decode,
            stored: None,
            pending: None,
            kids,
        }
    }

    /// The row as stored, of the model this was made for: the record itself when nothing differed.
    #[inline(always)]
    pub(super) fn taken<M: Model>(self) -> Result<M> {
        unboxed(Some(either(self.stored, self.record)))
    }
}

fn either(stored: Option<Box<dyn Row>>, record: Box<dyn KeyedRow>) -> Box<dyn Any> {
    match stored {
        Some(stored) => stored.into_any(),
        None => record.into_any(),
    }
}

/// The saved changes of an update, typed.
pub(super) fn typed<M: Model>(changes: Vec<super::Changed>) -> Vec<AttributeChange<M>> {
    changes
        .into_iter()
        .map(|(name, was, now)| AttributeChange::new(name, was, now))
        .collect()
}

impl<K: callbacks::Interleaved> Update for Updating<K> {
    fn record(&self) -> &dyn KeyedRow {
        &*self.record
    }
    fn before<'a>(&'a self, sets: &'a mut Sets, db: Erased<'a>) -> DynFuture<'a, ()> {
        let slot = DraftSlot::Update(sets);
        steps::before(
            self.record.kind(),
            slot,
            Some(&*self.record),
            Op::Update,
            db,
        )
    }
    fn begin(&mut self, sets: &mut Sets) -> Result<bool> {
        let kind = self.record.kind();
        if let Some(chain) = kind.chain() {
            let slot = DraftSlot::Update(sets);
            let mut draft = DraftCore::new(slot, Some(&*self.record), kind.facts);
            let pending = chain.begin(&mut draft, Op::Update)?;
            if let Some(skipped) = pending.skipped() {
                // An `around_*` that did not yield: nothing is written, the record is as it was, and the after halves
                // and `after_*` callbacks still run. An `around_save` makes the update `false`, an `around_update` leaves it
                // a success (`create_or_update` returns `result != false`).
                chain.finish_skipped(&*self.record, Op::Update, pending)?;
                return match skipped {
                    callbacks::Skipped::Save => Err(aborted(kind, Op::Update)),
                    callbacks::Skipped::Write => Ok(true),
                };
            }
            self.pending = Some(Box::new(pending));
        }
        Ok(false)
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
    fn decode(&mut self, rows: Vec<crate::driver::Row>) -> Result<()> {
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
    fn keep(&mut self, values: &[(&'static str, Bind)]) {
        for (name, bind) in values {
            self.record.put(name, bind);
        }
    }
    fn stored(&self) -> &dyn Row {
        match &self.stored {
            Some(stored) => &**stored,
            None => &*self.record,
        }
    }
    fn settle<'a>(&'a mut self, db: Erased<'a>) -> DynFuture<'a, ()> {
        let pending = begun(&mut self.pending);
        let stored: &dyn Row = match &self.stored {
            Some(stored) => &**stored,
            None => &*self.record,
        };
        steps::settle(stored, Op::Update, db, pending, &mut self.kids)
    }
}
