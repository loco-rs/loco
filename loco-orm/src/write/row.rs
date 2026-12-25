//! A record without its type, as the steps of a write see it.
//!
//! A write runs one body for every model, compiled with this crate, on these traits. What a
//! model adds to it is the methods below: one without hooks, counters or a cascade answers each
//! of those with a body its constants empty.

use super::{callbacks, steps, AttributeChange, Op, Written};
use crate::ast::Node;
use crate::error::{Error, Result};
use crate::exec::Erased;
use crate::facts::{facts, Facts};
use crate::model::{ColumnInfo, Keyed, Model, Writable};
use crate::prelude::Draft;
use crate::types::{Bind, SqlType};
use steps::DynFuture;

/// What the shared bodies ask of a model before they take a step.
#[allow(clippy::struct_excessive_bools, reason = "the model's own constants")]
pub(super) struct Kind {
    pub facts: &'static Facts,
    /// Whether one write is several statements.
    pub multi: bool,
    pub hooked: bool,
    pub passwords: bool,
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
}

fn only_before<M: Model>(op: Op) -> bool {
    M::__chain().is_none_or(|chain| chain.only_before(op))
}

impl Kind {
    pub(super) const fn of<M: Model>() -> &'static Self {
        const {
            &Self {
                facts: facts::<M>(),
                multi: <M::Write as crate::exec::WriteKind>::MULTI || M::QUERY_RULES,
                hooked: M::HOOKED,
                passwords: !M::PASSWORDS.is_empty(),
                validates: steps::validates::<M>() || encrypts(M::COLUMNS),
                generates: super::generates(M::COLUMNS),
                all_queries: M::ALL_QUERIES,
                query_rules: M::QUERY_RULES,
                counts: M::COUNTS,
                touches: M::TOUCHES,
                dependents: M::DEPENDENTS,
                dependents_after: M::DEPENDENTS_AFTER,
                normalize: if M::NORMALIZES {
                    Some(M::__normalize)
                } else {
                    None
                },
                only_before: if M::HOOKED {
                    only_before::<M>
                } else {
                    |_| true
                },
                may_fill: super::may_fill::<M>,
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
pub(super) trait Row: Written {
    fn kind(&self) -> &'static Kind;
    fn bind_at(&self, at: usize) -> Option<Bind>;
    /// Queue what its commit and rollback call ([`super::defer_write`]).
    fn defer(&self, op: Op, written: Option<crate::exec::Written>, db: &Erased<'_>) -> Result<()>;
    fn count_parents<'a>(&'a self, by: i8, touch: bool, db: Erased<'a>) -> DynFuture<'a, ()>;
    fn touch_parents<'a>(&'a self, counted: bool, db: Erased<'a>) -> DynFuture<'a, ()>;
}

impl<M: Model> Row for M {
    fn kind(&self) -> &'static Kind {
        Kind::of::<M>()
    }
    fn bind_at(&self, at: usize) -> Option<Bind> {
        self.__bind_at(at)
    }
    fn defer(&self, op: Op, written: Option<crate::exec::Written>, db: &Erased<'_>) -> Result<()> {
        super::defer_write::<M, _>(self, op, written, db)
    }
    fn count_parents<'a>(&'a self, by: i8, touch: bool, db: Erased<'a>) -> DynFuture<'a, ()> {
        steps::count_parents(self, None, by, touch, db)
    }
    fn touch_parents<'a>(&'a self, counted: bool, db: Erased<'a>) -> DynFuture<'a, ()> {
        steps::touch_parents(self, None, counted, db)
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
    fn before_delete(&self) -> Result<()>;
    fn before_delete_in<'a>(&'a self, db: Erased<'a>) -> DynFuture<'a, ()>;
    fn dependents<'a>(&'a self, db: Erased<'a>, force: bool) -> DynFuture<'a, ()>;
    fn dependents_after<'a>(&'a self, db: Erased<'a>) -> DynFuture<'a, ()>;
    /// The destroy callbacks of a hooked model, `None` for any other.
    fn callbacks(&self, by_association: bool) -> Option<Box<dyn DestroyCallbacks + '_>>;
}

impl<M: Keyed> Destroys for M {
    fn held(&self) -> Box<dyn Destroys> {
        Box::new(self.clone())
    }
    fn before_delete(&self) -> Result<()> {
        self.__before_delete()
    }
    fn before_delete_in<'a>(&'a self, db: Erased<'a>) -> DynFuture<'a, ()> {
        steps::before_delete_in(self, db)
    }
    fn dependents<'a>(&'a self, db: Erased<'a>, force: bool) -> DynFuture<'a, ()> {
        steps::dependents(self, db, force)
    }
    fn dependents_after<'a>(&'a self, db: Erased<'a>) -> DynFuture<'a, ()> {
        steps::dependents_after(self, db)
    }
    fn callbacks(&self, by_association: bool) -> Option<Box<dyn DestroyCallbacks + '_>> {
        if !M::HOOKED {
            return None;
        }
        Some(Box::new(Destroying {
            record: self,
            by_association,
            pending: callbacks::Staged::none(),
            marker: None,
            begun: false,
        }))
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

/// `values` with the digest of each password among them.
fn hashed<M: Model>(values: Values) -> DynFuture<'static, Values> {
    if const { M::PASSWORDS.is_empty() } {
        return Box::pin(std::future::ready(Ok(values)));
    }
    Box::pin(crate::password::settled::<M, _>(values))
}

/// The rules of `draft`.
fn validated<'a, M: Model>(draft: Draft<'a, M>, db: Erased<'a>) -> DynFuture<'a, ()> {
    if const { steps::validates::<M>() } {
        return Box::pin(async move {
            let mut draft = draft;
            steps::validation(&mut draft, db).await
        });
    }
    Box::pin(std::future::ready(if const { encrypts(M::COLUMNS) } {
        super::plain_validation(&draft)
    } else {
        Ok(())
    }))
}

/// A row to insert, as [`super::insert_row`] sees it.
pub(super) trait Create: Send {
    fn kind(&self) -> &'static Kind;
    /// Hash the passwords among `values`.
    fn hashed(&self, values: Values) -> DynFuture<'static, Values>;
    /// What a builder's row takes before the write: the scope's values, and the mark that every
    /// required column needs one ([`super::REQUIRED`]).
    fn started(&self, values: &mut Values);
    fn declare(&self);
    /// `before_save` and `before_create` of the model's `Callbacks`.
    fn before<'a>(&'a self, values: &'a mut Values, db: Erased<'a>) -> DynFuture<'a, ()>;
    fn validate<'a>(
        &'a self,
        values: &'a mut Values,
        contexts: u64,
        db: Erased<'a>,
    ) -> DynFuture<'a, ()>;
    /// The chain up to the statement, and the last look at the row: with `required`, every required
    /// column has a value by now.
    fn begin(&mut self, values: &mut Values, required: bool) -> Result<()>;
    fn decode(&mut self, rows: &[crate::driver::Row]) -> Result<()>;
    fn put_back(&mut self, values: &[(&'static str, Bind)]);
    /// The stored record. Only after [`Create::decode`].
    fn stored(&self) -> Result<&dyn Row>;
    fn settle<'a>(&'a mut self, db: Erased<'a>) -> DynFuture<'a, ()>;
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any>
    where
        Self: 'static;
}

pub(super) struct Creating<M: Model, K> {
    kids: K,
    pending: callbacks::Staged<M>,
    stored: Option<M>,
    /// Whether the values come from a builder that has not been checked.
    built: bool,
}

impl<M: Model, K> Creating<M, K> {
    pub(super) const fn new(kids: K) -> Self {
        Self {
            kids,
            pending: callbacks::Staged::none(),
            stored: None,
            built: false,
        }
    }

    pub(super) fn finish(self) -> Result<M> {
        super::committed(self.stored)
    }
}

impl<M: Model> Creating<M, callbacks::NoKids> {
    pub(super) fn owned(built: bool) -> Box<dyn Create> {
        let mut new = Self::new(callbacks::NoKids);
        new.built = built;
        Box::new(new)
    }

    /// The stored record of an [`Self::owned`].
    pub(super) fn taken(new: Box<dyn Create>) -> Result<M> {
        super::committed(
            new.into_any()
                .downcast::<Self>()
                .ok()
                .and_then(|new| new.stored),
        )
    }
}

impl<M: Model, K: callbacks::Interleaved<M>> Create for Creating<M, K> {
    fn kind(&self) -> &'static Kind {
        Kind::of::<M>()
    }
    fn hashed(&self, values: Values) -> DynFuture<'static, Values> {
        hashed::<M>(values)
    }
    fn started(&self, values: &mut Values) {
        if self.built {
            values.push((super::REQUIRED, Bind::Bool(true)));
            super::scope_defaults::<M>(values);
        }
    }
    fn declare(&self) {
        crate::encryption::declare_encrypted_attributes::<M>();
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
    fn validate<'a>(
        &'a self,
        values: &'a mut Values,
        contexts: u64,
        db: Erased<'a>,
    ) -> DynFuture<'a, ()> {
        validated(Draft::<M>::creating(values).in_contexts(contexts), db)
    }
    fn begin(&mut self, values: &mut Values, required: bool) -> Result<()> {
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
        super::check_filled(facts::<M>(), values, required)?;
        if M::GENERATED {
            M::__check_generated(&Draft::creating(values))?;
        }
        Ok(())
    }
    fn decode(&mut self, rows: &[crate::driver::Row]) -> Result<()> {
        self.stored = Some(super::decode_returned::<M>(rows)?);
        Ok(())
    }
    fn put_back(&mut self, values: &[(&'static str, Bind)]) {
        if let Some(stored) = &mut self.stored {
            *stored = stored.__with_binds(values);
        }
    }
    fn stored(&self) -> Result<&dyn Row> {
        match &self.stored {
            Some(stored) => Ok(stored),
            None => Err(super::no_row()),
        }
    }
    fn settle<'a>(&'a mut self, db: Erased<'a>) -> DynFuture<'a, ()> {
        let Some(stored) = self.stored.as_ref().filter(|_| M::HOOKED) else {
            return steps::nothing();
        };
        let pending = std::mem::replace(&mut self.pending, callbacks::Staged::none());
        steps::settle(stored, Op::Create, db, pending, &mut self.kids)
    }
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any>
    where
        Self: 'static,
    {
        self
    }
}

/// A stored record to update, as [`super::update_row`] sees it.
pub(super) trait Update: Send {
    fn record(&self) -> &dyn KeyedRow;
    fn hashed(&self, sets: Sets) -> DynFuture<'_, Sets>;
    /// `before_save` and `before_update` of the model's `Callbacks`.
    fn before<'a>(&'a self, sets: &'a mut Sets, db: Erased<'a>) -> DynFuture<'a, ()>;
    fn validate<'a>(
        &'a self,
        sets: &'a mut Sets,
        contexts: u64,
        db: Erased<'a>,
    ) -> DynFuture<'a, ()>;
    /// The chain up to the statement: `true` when an `around_update` did not yield.
    fn begin(&mut self, sets: &mut Sets) -> Result<bool>;
    /// The stored row worked out from `sets`, `false` when it has to be read back.
    fn apply(&mut self, sets: &[(&'static str, Node)], bump: Option<(&'static str, Bind)>) -> bool;
    /// [`apply`](Self::apply) on the record itself: what it was is gone afterwards, its key is not.
    fn apply_in_place(&mut self, sets: &[(&'static str, Node)]) -> bool;
    fn decode(&mut self, rows: &[crate::driver::Row]) -> Result<()>;
    fn put_back(&mut self, values: &[(&'static str, Bind)]);
    /// The row as stored, the record itself before that.
    fn stored(&self) -> &dyn Row;
    fn count_parents<'a>(&'a self, touch: bool, db: Erased<'a>) -> DynFuture<'a, ()>;
    fn touch_parents<'a>(&'a self, db: Erased<'a>) -> DynFuture<'a, ()>;
    fn settle<'a>(&'a mut self, db: Erased<'a>) -> DynFuture<'a, ()>;
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any>
    where
        Self: 'static;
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

impl<M: Model> Updating<M, callbacks::NoKids> {
    /// The row of an update that was boxed without its type.
    pub(super) fn taken(done: Box<dyn Update>) -> Result<M> {
        super::committed(
            done.into_any()
                .downcast::<Self>()
                .ok()
                .map(|done| done.finish()),
        )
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
    fn hashed(&self, sets: Sets) -> DynFuture<'_, Sets> {
        if const { M::PASSWORDS.is_empty() } {
            return Box::pin(std::future::ready(Ok(sets)));
        }
        Box::pin(crate::password::settled_change::<M, _>(&self.record, sets))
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
    fn validate<'a>(
        &'a self,
        sets: &'a mut Sets,
        contexts: u64,
        db: Erased<'a>,
    ) -> DynFuture<'a, ()> {
        let draft = Draft::updating(&self.record, sets);
        validated(draft.in_contexts(contexts).in_full(), db)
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
        super::updated_in_place::<M>(&mut self.record, sets)
    }
    fn decode(&mut self, rows: &[crate::driver::Row]) -> Result<()> {
        self.stored = Some(super::decode_returned::<M>(rows)?);
        Ok(())
    }
    fn put_back(&mut self, values: &[(&'static str, Bind)]) {
        if let Some(stored) = &mut self.stored {
            *stored = stored.__with_binds(values);
        }
    }
    fn stored(&self) -> &dyn Row {
        self.stored.as_ref().unwrap_or(&self.record)
    }
    fn count_parents<'a>(&'a self, touch: bool, db: Erased<'a>) -> DynFuture<'a, ()> {
        let stored = self.stored.as_ref().unwrap_or(&self.record);
        steps::count_parents(stored, Some(&self.record), 0, touch, db)
    }
    fn touch_parents<'a>(&'a self, db: Erased<'a>) -> DynFuture<'a, ()> {
        let stored = self.stored.as_ref().unwrap_or(&self.record);
        steps::touch_parents(stored, Some(&self.record), false, db)
    }
    fn settle<'a>(&'a mut self, db: Erased<'a>) -> DynFuture<'a, ()> {
        if !M::HOOKED {
            return steps::nothing();
        }
        let pending = std::mem::replace(&mut self.pending, callbacks::Staged::none());
        let stored = self.stored.as_ref().unwrap_or(&self.record);
        steps::settle(stored, Op::Update, db, pending, &mut self.kids)
    }
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any>
    where
        Self: 'static,
    {
        self
    }
}
