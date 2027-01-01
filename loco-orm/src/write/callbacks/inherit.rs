//! Named and inherited callbacks: Rails `skip_callback` and the callbacks a subclass takes from its
//! parent. A subtype is its own model over the base's table, so its chain takes the base's callbacks through
//! `becomes`: each base callback is wrapped to read the subtype's row (or draft) as the base's, in the order
//! the base registered them and before the subtype's own, and `skip_callback` switches one of them off by
//! name, as in Rails. Callbacks that build children (`before_save_with_children`) and `after_build` are not
//! inherited.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::{Began, Chain, ChainCore, End, Saved, SavedChanges, Typed, Unfailing, Yield};
use crate::error::{Op, ValidationErrors};
use crate::model::{Draft, Model};
use crate::types::Bind;

type Flag = Arc<AtomicBool>;

/// A place in the chain where callbacks are registered (Rails' `:save, :before` pairs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Point {
    /// Runs when a record is built, by `new` or by loading a row (`after_initialize`).
    AfterInitialize,
    /// Runs after a row is read from the database (`after_find`), not for a record built with `new`.
    AfterFind,
    /// Runs before validations on every `save`, and can stop the write (`before_validation`).
    BeforeValidation,
    /// The validation step itself: the model's validators run here (`validate`).
    Validate,
    /// Runs once validations passed (`after_validation`).
    AfterValidation,
    /// Runs before an insert or an update; returning an error aborts the write (`before_save`).
    BeforeSave,
    /// Wraps the insert or update; it must yield for the write to happen (`around_save`).
    AroundSave,
    /// Runs before an insert only (`before_create`).
    BeforeCreate,
    /// Wraps the insert only; it must yield for the row to be written (`around_create`).
    AroundCreate,
    /// Runs after the insert, inside the transaction (`after_create`).
    AfterCreate,
    /// Runs before an update only (`before_update`).
    BeforeUpdate,
    /// Wraps the update only; it must yield for the row to be written (`around_update`).
    AroundUpdate,
    /// Runs after the update, inside the transaction (`after_update`).
    AfterUpdate,
    /// Runs after an insert or an update, inside the transaction (`after_save`).
    AfterSave,
    /// Runs after `touch` stamps the record (`after_touch`).
    AfterTouch,
    /// Runs before the row is deleted; returning an error aborts it (`before_destroy`).
    BeforeDestroy,
    /// Wraps the delete; it must yield for the row to be removed (`around_destroy`).
    AroundDestroy,
    /// Runs after the row is deleted, inside the transaction (`after_destroy`).
    AfterDestroy,
    /// Runs just before the surrounding transaction commits (`before_commit`).
    BeforeCommit,
    /// Runs once the surrounding transaction has committed (`after_commit`).
    AfterCommit,
    /// Runs when the surrounding transaction rolls back (`after_rollback`).
    AfterRollback,
}

fn on(flag: &Flag) -> bool {
    flag.load(Ordering::SeqCst)
}

/// The values of a row of `M` read as a row of `N` (by column name; a column `M` lacks is NULL).
fn remap<M: Model, N: Model>(binds: &[Bind]) -> Vec<Bind> {
    N::COLUMNS
        .iter()
        .map(|c| {
            M::COLUMNS
                .iter()
                .position(|m| m.name == c.name)
                .and_then(|at| binds.get(at).cloned())
                .unwrap_or(Bind::Null(c.logical))
        })
        .collect()
}

/// A base class's around callback as the subclass's: its after half reads the row as the base.
fn convert<M: Model, B: Model>(begun: Began) -> Yield<M> {
    let finish = |end: Box<dyn End>| -> super::Finish<M> {
        Box::new(move |row: Option<&M>| match row {
            Some(row) => end.end(Some(&row.becomes::<B>()?)),
            None => end.end(None),
        })
    };
    if begun.skip {
        Yield::Skip(finish(begun.end))
    } else {
        Yield::Run(finish(begun.end))
    }
}

macro_rules! before_like {
    ($this:ident, $base:ident, $field:ident, $register:ident, $point:expr) => {
        for i in 0..$base.$field.len() {
            let flag = $this.core.flag($point, $base.name_at($point, i));
            $this.$register(move |d: &mut Draft<'_, M>| {
                if !on(&flag) {
                    return Ok(());
                }
                let rec = d.record().map(|r| r.becomes::<B>()).transpose()?;
                d.view_as::<B, _>(rec.as_ref(), |bd| $base.$field[i].run(&mut bd.__core))
            });
        }
    };
}
macro_rules! before_on {
    ($this:ident, $base:ident, $field:ident, $point:expr) => {
        for i in 0..$base.$field.len() {
            let flag = $this.core.flag($point, $base.name_at($point, i));
            let on_op = $base.$field[i].0;
            $this.core.$field.push((
                on_op,
                Typed::<M, _>::new(move |d: &mut Draft<'_, M>| {
                    if !on(&flag) {
                        return Ok(());
                    }
                    let rec = d.record().map(|r| r.becomes::<B>()).transpose()?;
                    d.view_as::<B, _>(rec.as_ref(), |bd| $base.$field[i].1.run(&mut bd.__core))
                }),
            ));
        }
    };
}
macro_rules! after_row {
    ($this:ident, $base:ident, $field:ident, $register:ident, $point:expr) => {
        for i in 0..$base.$field.len() {
            let flag = $this.core.flag($point, $base.name_at($point, i));
            $this.$register(move |row: &M| {
                if !on(&flag) {
                    return Ok(());
                }
                $base.$field[i].run(&row.becomes::<B>()?)
            });
        }
    };
}
macro_rules! after_saved {
    ($this:ident, $base:ident, $field:ident, $register:ident, $point:expr) => {
        for i in 0..$base.$field.len() {
            let flag = $this.core.flag($point, $base.name_at($point, i));
            $this.$register(move |row: &M, saved: &SavedChanges<'_, M>| {
                if !on(&flag) {
                    return Ok(());
                }
                let before = saved.values.before.map(remap::<M, B>);
                let converted = Saved::new(before.as_deref(), remap::<M, B>(&saved.values.after));
                $base.$field[i].run(&row.becomes::<B>()?, &converted)
            });
        }
    };
}
macro_rules! around_write {
    ($this:ident, $base:ident, $field:ident, $register:ident, $point:expr) => {
        for i in 0..$base.$field.len() {
            let flag = $this.core.flag($point, $base.name_at($point, i));
            $this.$register(move |d: &mut Draft<'_, M>| {
                let rec = d.record().map(|r| r.becomes::<B>()).transpose()?;
                if !on(&flag) {
                    return Ok(Yield::Run(
                        Box::new(|_: Option<&M>| Ok(())) as super::Finish<M>
                    ));
                }
                let begun =
                    d.view_as::<B, _>(rec.as_ref(), |bd| $base.$field[i].run(&mut bd.__core))?;
                Ok(convert::<M, B>(begun))
            });
        }
    };
}
macro_rules! settled {
    ($this:ident, $base:ident, $field:ident, $point:expr) => {
        for i in 0..$base.$field.len() {
            let flag = $this.core.flag($point, $base.name_at($point, i));
            let ops = $base.$field[i].0.clone();
            $this.core.$field.push((
                ops,
                Typed::<M, _>::new(move |row: &M, op: Op| {
                    if !on(&flag) {
                        return Ok(());
                    }
                    $base.$field[i].1.run(&row.becomes::<B>()?, op)
                }),
            ));
        }
    };
}

impl ChainCore {
    fn count_at(&self, point: Point) -> usize {
        // In the order the variants of `Point` are declared.
        [
            self.after_initialize.len(),
            self.after_find.len(),
            self.before_validation.len(),
            self.validate.len(),
            self.after_validation.len(),
            self.before_save.len(),
            self.around_save.len(),
            self.before_create.len(),
            self.around_create.len(),
            self.after_create.len(),
            self.before_update.len(),
            self.around_update.len(),
            self.after_update.len(),
            self.after_save.len(),
            self.after_touch.len(),
            self.before_destroy.len(),
            self.around_destroy.len(),
            self.after_destroy.len(),
            self.before_commit.len(),
            self.after_commit.len(),
            self.after_rollback.len(),
        ][point as usize]
    }

    fn name(&mut self, point: Point, name: &'static str) {
        let n = self.count_at(point);
        assert!(
            n > 0,
            "`name({point:?}, {name:?})`: no callback registered at that point"
        );
        self.names.push((label(point), n - 1, name));
    }

    fn name_at(&self, point: Point, index: usize) -> Option<&'static str> {
        self.names
            .iter()
            .find(|(p, i, _)| *p == label(point) && *i == index)
            .map(|(_, _, n)| *n)
    }

    fn flag(&mut self, point: Point, name: Option<&'static str>) -> Flag {
        let flag = Arc::new(AtomicBool::new(true));
        self.inherited.push((label(point), name, flag.clone()));
        flag
    }

    fn skip_callback(&self, point: Point, name: &'static str) {
        let mut found = false;
        for (p, n, flag) in &self.inherited {
            if *p == label(point) && *n == Some(name) {
                flag.store(false, Ordering::SeqCst);
                found = true;
            }
        }
        assert!(
            found,
            "`skip_callback({point:?}, {name:?})`: no inherited callback of that name"
        );
    }
}

impl<M: Model> Chain<M> {
    /// Name the callback registered last at `point` (Rails' `before_save :audit` names it `audit`), so a
    /// subtype can `skip_callback` it.
    ///
    /// # Panics
    ///
    /// When nothing is registered at the point.
    pub fn name(&mut self, point: Point, name: &'static str) -> &mut Self {
        self.core.name(point, name);
        self
    }

    /// Rails `skip_callback(:save, :before, :name)`: switch off the inherited callback named `name` at
    /// `point`. Skipping what was not inherited is Rails' `ArgumentError`.
    ///
    /// # Panics
    ///
    /// When no inherited callback of that name is registered at the point.
    pub fn skip_callback(&mut self, point: Point, name: &'static str) -> &mut Self {
        self.core.skip_callback(point, name);
        self
    }

    /// Take the callbacks of `B`, the model this one is a subtype of, as Rails' subclasses do: they run
    /// first, in the order `B` registered them, on this model's rows read as `B`'s (`becomes`). Call it
    /// before registering the subtype's own callbacks. A base without callbacks adds none.
    pub fn inherit<B: Model>(&mut self) -> &mut Self {
        let Some(base) = B::__chain() else {
            return self;
        };
        self.inherit_reads::<B>(base);
        self.inherit_validation::<B>(base);
        self.inherit_writes::<B>(base);
        self.inherit_destroy::<B>(base);
        self.inherit_settled::<B>(base);
        self
    }

    /// Take over what the base runs on a read: `after_initialize` and `after_find`.
    fn inherit_reads<B: Model>(&mut self, base: &'static ChainCore) {
        for i in 0..base.after_initialize.len() {
            let flag = self.core.flag(
                Point::AfterInitialize,
                base.name_at(Point::AfterInitialize, i),
            );
            self.core
                .after_initialize
                .push(Typed::<M, _>::new(move |row: Option<&M>| {
                    if !on(&flag) {
                        return;
                    }
                    match row {
                        Some(row) => {
                            if let Ok(row) = row.becomes::<B>() {
                                base.after_initialize[i].run(Some(&row));
                            }
                        }
                        None => base.after_initialize[i].run(None),
                    }
                }));
        }
        for i in 0..base.after_find.len() {
            let flag = self
                .core
                .flag(Point::AfterFind, base.name_at(Point::AfterFind, i));
            self.core
                .after_find
                .push(Unfailing::<M, _>::new(move |row: &M| {
                    if on(&flag)
                        && let Ok(row) = row.becomes::<B>()
                    {
                        base.after_find[i].run(Some(&row));
                    }
                }));
        }
    }

    /// The validation callbacks of the base, in registration order.
    fn inherit_validation<B: Model>(&mut self, base: &'static ChainCore) {
        before_on!(self, base, before_validation, Point::BeforeValidation);
        for i in 0..base.validate.len() {
            let flag = self
                .core
                .flag(Point::Validate, base.name_at(Point::Validate, i));
            let on_op = base.validate[i].0;
            self.core.validate.push((
                on_op,
                Typed::<M, _>::new(move |d: &Draft<'_, M>, errors: &mut ValidationErrors| {
                    if !on(&flag) {
                        return;
                    }
                    if let Ok(rec) = d
                        .record()
                        .map(crate::model::Model::becomes::<B>)
                        .transpose()
                    {
                        d.view_ref_as::<B, _>(rec.as_ref(), |bd| {
                            base.validate[i].1.run(&bd.__core, errors);
                        });
                    }
                }),
            ));
        }
        before_on!(self, base, after_validation, Point::AfterValidation);
    }

    /// The save, create, update and touch callbacks of the base.
    fn inherit_writes<B: Model>(&mut self, base: &'static ChainCore) {
        before_like!(self, base, before_save, before_save, Point::BeforeSave);
        around_write!(
            self,
            base,
            around_save,
            around_save_or_skip,
            Point::AroundSave
        );
        before_like!(
            self,
            base,
            before_create,
            before_create,
            Point::BeforeCreate
        );
        around_write!(
            self,
            base,
            around_create,
            around_create_or_skip,
            Point::AroundCreate
        );
        after_saved!(
            self,
            base,
            after_create,
            after_create_changes,
            Point::AfterCreate
        );
        before_like!(
            self,
            base,
            before_update,
            before_update,
            Point::BeforeUpdate
        );
        around_write!(
            self,
            base,
            around_update,
            around_update_or_skip,
            Point::AroundUpdate
        );
        after_saved!(
            self,
            base,
            after_update,
            after_update_changes,
            Point::AfterUpdate
        );
        after_saved!(self, base, after_save, after_save_changes, Point::AfterSave);
        after_row!(self, base, after_touch, after_touch, Point::AfterTouch);
    }

    /// The destroy callbacks of the base.
    fn inherit_destroy<B: Model>(&mut self, base: &'static ChainCore) {
        for i in 0..base.before_destroy.len() {
            let flag = self
                .core
                .flag(Point::BeforeDestroy, base.name_at(Point::BeforeDestroy, i));
            self.before_destroy_by(move |row: &M, by: bool| {
                if !on(&flag) {
                    return Ok(());
                }
                base.before_destroy[i].run(&row.becomes::<B>()?, by)
            });
        }
        for i in 0..base.around_destroy.len() {
            let flag = self
                .core
                .flag(Point::AroundDestroy, base.name_at(Point::AroundDestroy, i));
            self.around_destroy_or_skip(move |row: &M| {
                if !on(&flag) {
                    return Ok(Yield::Run(
                        Box::new(|_: Option<&M>| Ok(())) as super::Finish<M>
                    ));
                }
                let begun = base.around_destroy[i].run(&row.becomes::<B>()?)?;
                Ok(convert::<M, B>(begun))
            });
        }
        after_row!(
            self,
            base,
            after_destroy,
            after_destroy,
            Point::AfterDestroy
        );
    }

    /// The commit and rollback callbacks of the base.
    fn inherit_settled<B: Model>(&mut self, base: &'static ChainCore) {
        settled!(self, base, before_commit, Point::BeforeCommit);
        settled!(self, base, after_commit, Point::AfterCommit);
        settled!(self, base, after_rollback, Point::AfterRollback);
    }
}

const fn label(point: Point) -> &'static str {
    // In the order the variants of `Point` are declared.
    [
        "after_initialize",
        "after_find",
        "before_validation",
        "validate",
        "after_validation",
        "before_save",
        "around_save",
        "before_create",
        "around_create",
        "after_create",
        "before_update",
        "around_update",
        "after_update",
        "after_save",
        "after_touch",
        "before_destroy",
        "around_destroy",
        "after_destroy",
        "before_commit",
        "after_commit",
        "after_rollback",
    ][point as usize]
}
