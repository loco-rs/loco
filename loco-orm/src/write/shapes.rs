//! Rendered text of partial writes (an `INSERT` or `UPDATE` of some of a model's columns),
//! kept per thread and per (model, statement, dialect, columns written).
//!
//! The compile-time text (`StaticSql`) covers only the write of every column. A create that
//! leaves defaulted columns out, or an update of one column, otherwise goes through the AST
//! and the renderer on every call. Here the first statement of each shape is rendered as
//! before and compared with the binds the cached path would send, the way
//! `StaticSql::check` guards the full shape: equal, the text is reused for that shape from
//! then on; different, the shape keeps the rendered path.
//!
//! Per thread, not global: a hit costs a hash lookup and no lock, so concurrent writers on
//! the same model do not meet on a shared cache line.

use std::any::TypeId;
use std::cell::RefCell;
use std::collections::HashMap;

use crate::ast::{Label, SqlText, Statement};
use crate::error::Dialect;
use crate::model::Model;
use crate::types::Bind;

/// Which write a shape is the text of.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Write {
    Insert,
    Update,
}

/// One shape: the model, the write, the dialect and the columns written, as a bit per
/// position in `M::COLUMNS` (the columns are written in that order).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    model: TypeId,
    write: Write,
    dialect: Dialect,
    columns: u64,
}

/// The text of a shape that matched the renderer, shared by every statement of that shape.
pub(super) struct Text {
    sql: SqlText,
    label: Option<&'static Label>,
}

thread_local! {
    /// `None` for a shape whose rendered statement did not match: it is rendered every time.
    static SHAPES: RefCell<HashMap<Key, Option<Text>>> = RefCell::new(HashMap::new());
}

/// The shape of a write of `columns` (in the order the statement writes them), or `None` when
/// it cannot be cached: a column not in `M::COLUMNS`, past the 64th, or out of table order.
pub(super) fn shape<M: Model>(
    write: Write,
    dialect: Dialect,
    columns: impl IntoIterator<Item = &'static str>,
) -> Option<Shape> {
    let mut mask = 0u64;
    let mut last: Option<usize> = None;
    for name in columns {
        let at = M::COLUMNS.iter().position(|c| c.name == name)?;
        if at >= 64 || last.is_some_and(|last| at <= last) {
            return None;
        }
        last = Some(at);
        mask |= 1 << at;
    }
    Some(Shape(Key {
        model: TypeId::of::<M>(),
        write,
        dialect,
        columns: mask,
    }))
}

/// A cacheable write shape (see [`shape`]).
pub(super) struct Shape(Key);

/// What the cache holds for a shape.
pub(super) enum Lookup {
    /// The shape matched the renderer: its text.
    Hit(Text),
    /// The shape did not match: render it.
    Refused,
    /// Not seen yet: render, then [`Shape::check`].
    Miss,
}

impl Text {
    /// The statement of this text with `binds`, as the renderer would have written it.
    pub(super) fn statement(&self, binds: Vec<Bind>) -> Statement {
        Statement {
            local: false,
            sql: self.sql.clone(),
            binds,
            reports: Vec::new(),
            skip_cache: false,
            locked: false,
            internal: false,
            label: self.label,
            asynchronous: false,
        }
    }
}

impl Shape {
    /// What the cache holds for this shape (a hit clones the shared text, no copy).
    pub(super) fn lookup(&self) -> Lookup {
        SHAPES.with_borrow(|shapes| match shapes.get(&self.0) {
            Some(Some(text)) => Lookup::Hit(Text {
                sql: text.sql.clone(),
                label: text.label,
            }),
            Some(None) => Lookup::Refused,
            None => Lookup::Miss,
        })
    }

    /// Remember `rendered`, the renderer's statement for this shape, when its binds are the
    /// `binds` the cached path would send and it carries no flag the cached one would drop.
    pub(super) fn check(self, rendered: &Statement, binds: &[Bind]) {
        let same = rendered.binds == binds
            && rendered.reports.is_empty()
            && !rendered.skip_cache
            && !rendered.locked
            && !rendered.internal
            && !rendered.asynchronous
            && !rendered.local;
        let text = same.then(|| Text {
            sql: rendered.sql.clone(),
            label: rendered.label,
        });
        SHAPES.with_borrow_mut(|shapes| {
            shapes.entry(self.0).or_insert(text);
        });
    }
}
