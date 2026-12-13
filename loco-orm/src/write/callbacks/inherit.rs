//! Named and inherited callbacks (D1925): Rails `skip_callback` and the callbacks a subclass takes from its
//! parent. A subtype is its own model over the base's table, so its chain takes the base's callbacks through
//! `becomes`: each base callback is wrapped to read the subtype's row (or draft) as the base's, in the order
//! the base registered them and before the subtype's own, and `skip_callback` switches one of them off by
//! name, as in Rails. Callbacks that build children (`before_save_with_children`) and `after_build` are not
//! inherited.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::{Chain, SavedChanges, Yield};
use crate::error::Op;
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
fn convert<M: Model, B: Model>(begun: Yield<B>) -> Yield<M> {
    let wrap = |finish: super::Finish<B>| -> super::Finish<M> {
        Box::new(move |row: Option<&M>| match row {
            Some(row) => finish(Some(&row.becomes::<B>()?)),
            None => finish(None),
        })
    };
    match begun {
        Yield::Run(finish) => Yield::Run(wrap(finish)),
        Yield::Skip(finish) => Yield::Skip(wrap(finish)),
    }
}

impl<M: Model> Chain<M> {
    fn count_at(&self, point: Point) -> usize {
        match point {
            Point::AfterInitialize => self.after_initialize.len(),
            Point::AfterFind => self.after_find.len(),
            Point::BeforeValidation => self.before_validation.len(),
            Point::Validate => self.validate.len(),
            Point::AfterValidation => self.after_validation.len(),
            Point::BeforeSave => self.before_save.len(),
            Point::AroundSave => self.around_save.len(),
            Point::BeforeCreate => self.before_create.len(),
            Point::AroundCreate => self.around_create.len(),
            Point::AfterCreate => self.after_create.len(),
            Point::BeforeUpdate => self.before_update.len(),
            Point::AroundUpdate => self.around_update.len(),
            Point::AfterUpdate => self.after_update.len(),
            Point::AfterSave => self.after_save.len(),
            Point::AfterTouch => self.after_touch.len(),
            Point::BeforeDestroy => self.before_destroy.len(),
            Point::AroundDestroy => self.around_destroy.len(),
            Point::AfterDestroy => self.after_destroy.len(),
            Point::BeforeCommit => self.before_commit.len(),
            Point::AfterCommit => self.after_commit.len(),
            Point::AfterRollback => self.after_rollback.len(),
        }
    }

    /// Name the callback registered last at `point` (Rails' `before_save :audit` names it `audit`), so a
    /// subtype can `skip_callback` it.
    ///
    /// # Panics
    ///
    /// When nothing is registered at the point.
    pub fn name(&mut self, point: Point, name: &'static str) -> &mut Self {
        let n = self.count_at(point);
        assert!(
            n > 0,
            "`name({point:?}, {name:?})`: no callback registered at that point"
        );
        self.names.push((label(point), n - 1, name));
        self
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

    /// Rails `skip_callback(:save, :before, :name)`: switch off the inherited callback named `name` at
    /// `point`. Skipping what was not inherited is Rails' `ArgumentError`.
    ///
    /// # Panics
    ///
    /// When no inherited callback of that name is registered at the point.
    pub fn skip_callback(&mut self, point: Point, name: &'static str) -> &mut Self {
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
        self
    }

    /// Take the callbacks of `B`, the model this one is a subtype of, as Rails' subclasses do: they run
    /// first, in the order `B` registered them, on this model's rows read as `B`'s (`becomes`). Call it
    /// before registering the subtype's own callbacks. A base without callbacks adds none.
    #[allow(clippy::too_many_lines)]
    pub fn inherit<B: Model>(&mut self) -> &mut Self {
        let Some(base) = B::__chain() else {
            return self;
        };
        let base: &'static Chain<B> = base;
        macro_rules! before_like {
            ($field:ident, $register:ident, $point:expr) => {
                for i in 0..base.$field.len() {
                    let flag = self.flag($point, base.name_at($point, i));
                    self.$register(move |d: &mut Draft<'_, M>| {
                        if !on(&flag) {
                            return Ok(());
                        }
                        let rec = d.record().map(|r| r.becomes::<B>()).transpose()?;
                        d.view_as::<B, _>(rec.as_ref(), |bd| (base.$field[i])(bd))
                    });
                }
            };
        }
        macro_rules! before_on {
            ($field:ident, $point:expr) => {
                for i in 0..base.$field.len() {
                    let flag = self.flag($point, base.name_at($point, i));
                    let on_op = base.$field[i].0;
                    self.$field.push((
                        on_op,
                        Box::new(move |d: &mut Draft<'_, M>| {
                            if !on(&flag) {
                                return Ok(());
                            }
                            let rec = d.record().map(|r| r.becomes::<B>()).transpose()?;
                            d.view_as::<B, _>(rec.as_ref(), |bd| (base.$field[i].1)(bd))
                        }),
                    ));
                }
            };
        }
        macro_rules! after_row {
            ($field:ident, $register:ident, $point:expr) => {
                for i in 0..base.$field.len() {
                    let flag = self.flag($point, base.name_at($point, i));
                    self.$register(move |row: &M| {
                        if !on(&flag) {
                            return Ok(());
                        }
                        (base.$field[i])(&row.becomes::<B>()?)
                    });
                }
            };
        }
        macro_rules! after_saved {
            ($field:ident, $register:ident, $point:expr) => {
                for i in 0..base.$field.len() {
                    let flag = self.flag($point, base.name_at($point, i));
                    self.$register(move |row: &M, saved: &SavedChanges<'_, M>| {
                        if !on(&flag) {
                            return Ok(());
                        }
                        let before = saved.before.map(remap::<M, B>);
                        let converted =
                            SavedChanges::<B>::new(before.as_deref(), remap::<M, B>(&saved.after));
                        (base.$field[i])(&row.becomes::<B>()?, &converted)
                    });
                }
            };
        }
        macro_rules! around_write {
            ($field:ident, $register:ident, $point:expr) => {
                for i in 0..base.$field.len() {
                    let flag = self.flag($point, base.name_at($point, i));
                    self.$register(move |d: &mut Draft<'_, M>| {
                        let rec = d.record().map(|r| r.becomes::<B>()).transpose()?;
                        if !on(&flag) {
                            return Ok(Yield::Run(
                                Box::new(|_: Option<&M>| Ok(())) as super::Finish<M>
                            ));
                        }
                        let begun = d.view_as::<B, _>(rec.as_ref(), |bd| (base.$field[i])(bd))?;
                        Ok(convert(begun))
                    });
                }
            };
        }
        macro_rules! settled {
            ($field:ident, $point:expr) => {
                for i in 0..base.$field.len() {
                    let flag = self.flag($point, base.name_at($point, i));
                    let ops = base.$field[i].0.clone();
                    self.$field.push((
                        ops,
                        Box::new(move |row: &M, op: Op| {
                            if !on(&flag) {
                                return Ok(());
                            }
                            (base.$field[i].1)(&row.becomes::<B>()?, op)
                        }),
                    ));
                }
            };
        }

        for i in 0..base.after_initialize.len() {
            let flag = self.flag(
                Point::AfterInitialize,
                base.name_at(Point::AfterInitialize, i),
            );
            self.after_initialize.push(Box::new(move |row: Option<&M>| {
                if !on(&flag) {
                    return;
                }
                match row {
                    Some(row) => {
                        if let Ok(row) = row.becomes::<B>() {
                            (base.after_initialize[i])(Some(&row));
                        }
                    }
                    None => (base.after_initialize[i])(None),
                }
            }));
        }
        for i in 0..base.after_find.len() {
            let flag = self.flag(Point::AfterFind, base.name_at(Point::AfterFind, i));
            self.after_find.push(Box::new(move |row: &M| {
                if on(&flag)
                    && let Ok(row) = row.becomes::<B>()
                {
                    (base.after_find[i])(&row);
                }
            }));
        }
        before_on!(before_validation, Point::BeforeValidation);
        for i in 0..base.validate.len() {
            let flag = self.flag(Point::Validate, base.name_at(Point::Validate, i));
            let on_op = base.validate[i].0;
            self.validate.push((
                on_op,
                Box::new(move |d: &Draft<'_, M>, errors| {
                    if !on(&flag) {
                        return;
                    }
                    if let Ok(rec) = d.record().map(|r| r.becomes::<B>()).transpose() {
                        d.view_ref_as::<B, _>(rec.as_ref(), |bd| (base.validate[i].1)(bd, errors));
                    }
                }),
            ));
        }
        before_on!(after_validation, Point::AfterValidation);
        before_like!(before_save, before_save, Point::BeforeSave);
        around_write!(around_save, around_save_or_skip, Point::AroundSave);
        before_like!(before_create, before_create, Point::BeforeCreate);
        around_write!(around_create, around_create_or_skip, Point::AroundCreate);
        after_saved!(after_create, after_create_changes, Point::AfterCreate);
        before_like!(before_update, before_update, Point::BeforeUpdate);
        around_write!(around_update, around_update_or_skip, Point::AroundUpdate);
        after_saved!(after_update, after_update_changes, Point::AfterUpdate);
        after_saved!(after_save, after_save_changes, Point::AfterSave);
        after_row!(after_touch, after_touch, Point::AfterTouch);
        for i in 0..base.before_destroy.len() {
            let flag = self.flag(Point::BeforeDestroy, base.name_at(Point::BeforeDestroy, i));
            self.before_destroy_by(move |row: &M, by: bool| {
                if !on(&flag) {
                    return Ok(());
                }
                (base.before_destroy[i])(&row.becomes::<B>()?, by)
            });
        }
        for i in 0..base.around_destroy.len() {
            let flag = self.flag(Point::AroundDestroy, base.name_at(Point::AroundDestroy, i));
            self.around_destroy_or_skip(move |row: &M| {
                if !on(&flag) {
                    return Ok(Yield::Run(
                        Box::new(|_: Option<&M>| Ok(())) as super::Finish<M>
                    ));
                }
                let begun = (base.around_destroy[i])(&row.becomes::<B>()?)?;
                Ok(convert(begun))
            });
        }
        after_row!(after_destroy, after_destroy, Point::AfterDestroy);
        settled!(before_commit, Point::BeforeCommit);
        settled!(after_commit, Point::AfterCommit);
        settled!(after_rollback, Point::AfterRollback);
        self
    }
}

const fn label(point: Point) -> &'static str {
    match point {
        Point::AfterInitialize => "after_initialize",
        Point::AfterFind => "after_find",
        Point::BeforeValidation => "before_validation",
        Point::Validate => "validate",
        Point::AfterValidation => "after_validation",
        Point::BeforeSave => "before_save",
        Point::AroundSave => "around_save",
        Point::BeforeCreate => "before_create",
        Point::AroundCreate => "around_create",
        Point::AfterCreate => "after_create",
        Point::BeforeUpdate => "before_update",
        Point::AroundUpdate => "around_update",
        Point::AfterUpdate => "after_update",
        Point::AfterSave => "after_save",
        Point::AfterTouch => "after_touch",
        Point::BeforeDestroy => "before_destroy",
        Point::AroundDestroy => "around_destroy",
        Point::AfterDestroy => "after_destroy",
        Point::BeforeCommit => "before_commit",
        Point::AfterCommit => "after_commit",
        Point::AfterRollback => "after_rollback",
    }
}
