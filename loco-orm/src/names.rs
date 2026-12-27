//! Reading the columns of an answer by name.
//!
//! A record is decoded by position, which is right for a select list this crate wrote. SQL the
//! caller wrote, and the `"table".*` of a `select_star` model, answer with whatever columns they
//! have, in their own order. [`Names`] finds the wanted columns by name, once for a whole result,
//! and gives each row the positions: decoding stays as it is.
//!
//! As in Rails, names are compared as written, and of two columns with one name the last is read.

use std::sync::Arc;

use crate::ast::Node;
use crate::driver::Row;
use crate::error::Result;
use crate::model::{ColumnInfo, Model};
use crate::raw::FromRow;

/// The position of a wanted column the answer does not have; decoding it is an error that names it
/// ([`Row::lacks`]).
pub(crate) const MISSING: usize = usize::MAX;

/// Where the wanted columns stand among `names`.
type Find = fn(names: &[String]) -> Result<Vec<usize>>;

#[derive(Clone, Copy)]
enum Wanted {
    /// The columns of a `select_star` model.
    Star(&'static [ColumnInfo]),
    /// What a raw row type reads.
    Raw(Find),
}

enum Places {
    /// No row has come yet.
    Unread,
    /// The answer has the wanted columns first, in the wanted order.
    AsBuilt,
    /// Each wanted column's position.
    At(Arc<[usize]>),
}

/// The columns one result is read by.
pub(crate) struct Names {
    /// `None`: by position.
    wanted: Option<Wanted>,
    places: Places,
}

impl Names {
    const fn new(wanted: Option<Wanted>) -> Self {
        Self {
            wanted,
            places: Places::Unread,
        }
    }

    /// A list this crate wrote.
    pub(crate) const fn listed() -> Self {
        Self::new(None)
    }

    /// The rows of a raw statement read as `T`.
    pub(crate) fn raw<T: FromRow>() -> Self {
        Self::new(T::NAMED.then_some(Wanted::Raw(T::__places)))
    }

    /// The whole rows of `M`: `"table".*` or `RETURNING *` when it is a `select_star` model.
    pub(crate) const fn whole<M: Model>() -> Self {
        Self::new(match M::STAR_COLUMNS {
            Some(columns) => Some(Wanted::Star(columns)),
            None => None,
        })
    }

    /// The rows of a select list: by name when it is the `"table".*` of a `select_star` model.
    pub(crate) fn of_list(columns: &[Node]) -> Self {
        Self::new(match columns {
            [Node::TableStar(_, Some(columns))] => Some(Wanted::Star(columns)),
            _ => None,
        })
    }

    /// Forget what the names of an earlier answer were: the statement is sent again, perhaps
    /// because its table changed.
    pub(crate) fn restart(&mut self) {
        self.places = Places::Unread;
    }

    /// The row, to be read by the wanted columns' order. The first one of a result tells the names.
    #[inline]
    pub(crate) fn row(&mut self, row: Row) -> Result<Row> {
        let Some(wanted) = self.wanted else {
            return Ok(row);
        };
        if matches!(self.places, Places::Unread) {
            self.places = places(wanted, &row.column_names())?;
        }
        let row = match wanted {
            Wanted::Raw(_) => row.written(),
            Wanted::Star(_) => row,
        };
        Ok(match &self.places {
            Places::At(places) => row.listed(Arc::clone(places)),
            Places::Unread | Places::AsBuilt => row,
        })
    }

    /// [`Names::row`] for every row of an answer.
    pub(crate) fn rows(mut self, rows: Vec<Row>) -> Result<Vec<Row>> {
        if self.wanted.is_none() {
            return Ok(rows);
        }
        rows.into_iter().map(|row| self.row(row)).collect()
    }
}

fn places(wanted: Wanted, names: &[String]) -> Result<Places> {
    let at = match wanted {
        Wanted::Raw(find) => find(names)?,
        Wanted::Star(columns) => {
            let mut at: Vec<usize> = columns.iter().map(|c| last(names, c.name)).collect();
            // A preload finds the keys of a link by name, and the model may not know them.
            let rest: Vec<usize> = (0..names.len()).filter(|i| !at.contains(i)).collect();
            at.extend(rest);
            at
        }
    };
    Ok(if at.iter().enumerate().all(|(i, at)| i == *at) {
        Places::AsBuilt
    } else {
        Places::At(at.into())
    })
}

/// The position of the last column called `name`, or [`MISSING`].
pub(crate) fn last(names: &[String], name: &str) -> usize {
    names
        .iter()
        .rposition(|known| known == name)
        .unwrap_or(MISSING)
}
