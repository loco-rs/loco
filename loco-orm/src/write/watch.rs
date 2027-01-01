//! What the callbacks of a write put in the row it answers.
//!
//! Rails' callbacks write through the record in hand, so `before_commit { update(title: ..) }` shows in
//! what `create` returns. Here a hook gets `&self` and the record is a value: what it writes goes to
//! the database alone. A write of a model with callbacks therefore keeps the columns that record writes
//! (`update`, `update_columns`, `touch`, ..) set on rows of its model while it runs, and puts those of its own row
//! into the record it returns. A lock version is one of them: without it the next update would be stale.

use std::any::TypeId;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use super::row::{put_all, Row, Values};
use crate::error::Result;
use crate::model::{Keyed, Model};
use crate::types::Bind;

tokio::task_local! {
    static WATCH: Arc<Watch>;
    static HELD: Arc<Held>;
}

/// The rows of one model written since a write began.
pub(super) struct Watch {
    model: TypeId,
    /// By key, each column once.
    rows: Mutex<Vec<(Bind, Values)>>,
    /// The write whose callback this one runs in.
    outer: Option<Arc<Self>>,
}

impl Watch {
    pub(super) fn new(model: TypeId) -> Arc<Self> {
        Arc::new(Self {
            model,
            rows: Mutex::new(Vec::new()),
            outer: WATCH.try_with(Arc::clone).ok(),
        })
    }

    /// Run `write` with its record writes noted here.
    pub(super) fn over<F: Future>(self: &Arc<Self>, write: F) -> impl Future<Output = F::Output> {
        WATCH.scope(self.clone(), write)
    }

    /// The columns written to the row of `record`.
    pub(super) fn written(&self, record: &dyn Row) -> Values {
        let Some(key) = record.id() else {
            return Values::new();
        };
        let rows = self.rows.lock().unwrap_or_else(PoisonError::into_inner);
        rows.iter()
            .find(|(of, _)| *of == key)
            .map_or_else(Values::new, |(_, values)| values.clone())
    }

    /// Put into `record` what was written to its row.
    pub(super) fn refresh(&self, record: &mut dyn Row) {
        let written = self.written(record);
        put_all(record, &written);
    }
}

/// Note that `columns` of the row `stored` were written. `was` is its key before that.
#[allow(
    clippy::significant_drop_tightening,
    reason = "the row is found and written under one lock"
)]
pub(super) fn note(
    stored: &dyn Row,
    was: Option<&Bind>,
    columns: &(impl Iterator<Item = &'static str> + Clone),
) {
    let kind = stored.kind();
    WATCH
        .try_with(|innermost| {
            let mut next = Some(innermost);
            while let Some(watch) = next {
                next = watch.outer.as_ref();
                if watch.model != kind.facts.type_id {
                    continue;
                }
                let Some(key) = stored.id() else {
                    return;
                };
                let mut rows = watch.rows.lock().unwrap_or_else(PoisonError::into_inner);
                let old = was.unwrap_or(&key);
                let at = rows
                    .iter()
                    .position(|(of, _)| of == old)
                    .unwrap_or_else(|| {
                        rows.push((key.clone(), Values::new()));
                        rows.len() - 1
                    });
                let (of, values) = &mut rows[at];
                *of = key;
                for name in columns.clone() {
                    let Some(bind) = crate::model::column_index(kind.facts.columns, name)
                        .and_then(|at| stored.bound(at))
                    else {
                        continue;
                    };
                    match values.iter_mut().find(|(column, _)| *column == name) {
                        Some((_, value)) => *value = bind,
                        None => values.push((name, bind)),
                    }
                }
            }
        })
        .ok();
}

/// Whether a write of `model` is under way, so that [`note`] has a use. `own`: the innermost is that of the write
/// that asks, whose record has the values already.
pub(super) fn watched(model: TypeId, own: bool) -> bool {
    WATCH
        .try_with(|innermost| {
            let mut next = if own {
                innermost.outer.as_ref()
            } else {
                Some(innermost)
            };
            while let Some(watch) = next {
                if watch.model == model {
                    return true;
                }
                next = watch.outer.as_ref();
            }
            false
        })
        .unwrap_or(false)
}

/// `record` with what was written to its row since the write around it began, when that is anything.
pub(super) fn refreshed(record: &dyn Row) -> Option<Box<dyn Row>> {
    let written = WATCH.try_with(|watch| watch.written(record)).ok()?;
    if written.is_empty() {
        return None;
    }
    let mut record = record.copy();
    put_all(&mut *record, &written);
    Some(record)
}

/// `write` with its callbacks up to the commit; `refresh` then sees to the records of `M` it answers.
pub(super) async fn seen<M: Model, T>(
    write: impl Future<Output = Result<T>>,
    refresh: impl FnOnce(&Watch, &mut T),
) -> Result<T> {
    if !M::HOOKED {
        return write.await;
    }
    let watch = Watch::new(TypeId::of::<M>());
    let mut out = watch.over(write).await?;
    refresh(&watch, &mut out);
    Ok(out)
}

/// [`seen`] of a write that answers one record.
pub(super) async fn one<M: Model>(write: impl Future<Output = Result<M>>) -> Result<M> {
    seen::<M, M>(write, |watch, record| watch.refresh(record)).await
}

/// The records a graph or a collection has in memory while it writes others that count on them or touch them.
struct Held {
    /// Whether a touch left for the end of the transaction is sent before `write` answers.
    ends: bool,
    rows: Mutex<Vec<HeldRow>>,
    outer: Option<Arc<Self>>,
}

struct HeldRow {
    name: String,
    /// Whether what is written has the record as its parent (Rails' loaded `belongs_to` target).
    parent: bool,
    /// How often its lock version moved.
    moves: u32,
    stamps: Values,
}

/// The name a row is held under.
pub(super) fn row_name<K: crate::types::SqlType>(table: &str, key: &K) -> String {
    format!("{table}:{:?}", key.to_bind())
}

impl Held {
    fn with<T>(&self, name: &str, f: impl FnOnce(&mut HeldRow) -> T) -> Option<T> {
        let mut rows = self.rows.lock().unwrap_or_else(PoisonError::into_inner);
        rows.iter_mut().find(|row| row.name == name).map(f)
    }
}

/// Run `write` with a place for the records it holds. `ends`: it runs in a transaction of its own.
pub(super) fn holding<F: Future>(ends: bool, write: F) -> impl Future<Output = F::Output> {
    let held = Held {
        ends,
        rows: Mutex::new(Vec::new()),
        outer: HELD.try_with(Arc::clone).ok(),
    };
    HELD.scope(Arc::new(held), write)
}

/// [`holding`] with one row held from the start, by its name and whether it is a parent.
pub(super) fn holding_row<F: Future>(
    row: Option<(String, bool)>,
    write: F,
) -> impl Future<Output = F::Output> {
    let rows = row.map(|(name, parent)| HeldRow {
        name,
        parent,
        moves: 0,
        stamps: Values::new(),
    });
    let held = Held {
        ends: false,
        rows: Mutex::new(rows.into_iter().collect()),
        outer: HELD.try_with(Arc::clone).ok(),
    };
    HELD.scope(Arc::new(held), write)
}

/// `record` is in memory from here on, `parent`: as the parent of what is written.
pub(super) fn hold<M: Keyed>(record: &M, parent: bool) {
    let name = row_name(M::TABLE, &record.key());
    HELD.try_with(|held| {
        if held.with(&name, |row| row.parent |= parent).is_none() {
            let mut rows = held.rows.lock().unwrap_or_else(PoisonError::into_inner);
            rows.push(HeldRow {
                name,
                parent,
                moves: 0,
                stamps: Values::new(),
            });
        }
    })
    .ok();
}

fn each_held(mut f: impl FnMut(&Held)) {
    HELD.try_with(|innermost| {
        let mut next = Some(innermost);
        while let Some(held) = next {
            f(held);
            next = held.outer.as_ref();
        }
    })
    .ok();
}

/// Whether the parent row called `name` is in memory.
pub(super) fn holds_parent(name: &str) -> bool {
    let mut found = false;
    each_held(|held| found |= held.with(name, |row| row.parent) == Some(true));
    found
}

/// Note that a statement moved the lock version of the row called `name`, and set `stamps`. `later`: it is sent at
/// the end of the transaction.
pub(super) fn moved_named(name: Option<&str>, stamps: &[(&'static str, Bind)], later: bool) {
    note_named(name, stamps, |ends| ends || !later);
}

/// [`moved_named`] for a statement that set `stamps` and left the lock version alone.
pub(super) fn stamped_named(name: Option<&str>, stamps: &[(&'static str, Bind)]) {
    note_named(name, stamps, |_| false);
}

fn note_named(name: Option<&str>, stamps: &[(&'static str, Bind)], moves: impl Fn(bool) -> bool) {
    let Some(name) = name else { return };
    each_held(|held| {
        held.with(name, |row| {
            row.moves += u32::from(moves(held.ends));
            row.stamps
                .retain(|(column, _)| !stamps.iter().any(|(name, _)| name == column));
            row.stamps.extend(stamps.iter().cloned());
        });
    });
}

/// What the row of `record` holds by now of what [`moved_named`] noted: its lock version and its stamps.
pub(super) fn settled<M: Keyed>(record: &M) -> Values {
    let name = row_name(M::TABLE, &record.key());
    let noted = HELD
        .try_with(|held| held.with(&name, |row| (row.moves, row.stamps.clone())))
        .ok()
        .flatten();
    let Some((moves, mut values)) = noted else {
        return Values::new();
    };
    if let Some(lock) = M::LOCK_VERSION
        && let Some(mut version) = crate::model::bind_of(record, lock)
    {
        for _ in 0..moves {
            version = super::bumped_value(&version).unwrap_or(version);
        }
        values.push((lock, version));
    }
    values
}
