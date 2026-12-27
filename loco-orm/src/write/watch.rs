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
use crate::model::Model;
use crate::types::Bind;

tokio::task_local! {
    static WATCH: Arc<Watch>;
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
