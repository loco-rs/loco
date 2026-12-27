//! `INSERT INTO table (columns) SELECT …`: one statement copies the rows a
//! typed select returns into a model's table.

use std::marker::PhantomData;

use crate::ast::{Node, SelectAst, Statement};
use crate::error::{Dialect, Error, Result};
use crate::exec::{Executor, Suits};
use crate::model::{Column, Model};
use crate::query::Select;
use crate::types::{Bind, Nullability, SqlType};

/// The columns an `INSERT … SELECT` fills: one column, or a tuple of up to eight, all
/// of the model `M`. `Row` is what the select must return for them: one value of each
/// column's type, `Option` where the column is nullable. The types must match exactly,
/// so a select that does not fit the columns does not compile.
#[doc(hidden)]
pub trait InsertColumns<M: Model> {
    /// The row type the select has to return.
    type Row;
    #[doc(hidden)]
    fn names(self, out: &mut Vec<&'static str>);
}

impl<M: Model, C: Column<Model = M>> InsertColumns<M> for C {
    type Row = <C::Null as Nullability>::Wrap<C::Type>;

    fn names(self, out: &mut Vec<&'static str>) {
        out.push(C::NAME);
    }
}

macro_rules! insert_columns_tuple {
    ($($c:ident),+) => {
        impl<M: Model, $($c: Column<Model = M>),+> InsertColumns<M> for ($($c,)+) {
            type Row = ($(<$c::Null as Nullability>::Wrap<$c::Type>,)+);

            fn names(self, out: &mut Vec<&'static str>) {
                $(out.push($c::NAME);)+
            }
        }
    };
}

insert_columns_tuple!(C1, C2);
insert_columns_tuple!(C1, C2, C3);
insert_columns_tuple!(C1, C2, C3, C4);
insert_columns_tuple!(C1, C2, C3, C4, C5);
insert_columns_tuple!(C1, C2, C3, C4, C5, C6);
insert_columns_tuple!(C1, C2, C3, C4, C5, C6, C7);
insert_columns_tuple!(C1, C2, C3, C4, C5, C6, C7, C8);

/// An `INSERT … SELECT` waiting to run. Built by `Model::insert_select`.
#[must_use = "an insert_select does nothing until `.run()` is awaited"]
pub struct InsertSelect<M> {
    columns: Vec<&'static str>,
    select: SelectAst,
    ignore: bool,
    _marker: PhantomData<fn() -> M>,
}

#[loco_orm_macros::terminals]
impl<M: Model> InsertSelect<M> {
    #[doc(hidden)]
    pub fn new<C, S, T>(columns: C, query: Select<S, T>) -> Self
    where
        C: InsertColumns<M, Row = T>,
    {
        let mut names = Vec::new();
        columns.names(&mut names);
        Self {
            columns: names,
            select: query.into_ast(),
            ignore: false,
            _marker: PhantomData,
        }
    }

    /// Skip the rows that hit a unique constraint: `ON CONFLICT DO NOTHING`. `run` returns
    /// the rows that went in.
    pub const fn on_conflict_ignore(mut self) -> Self {
        self.ignore = true;
        self
    }

    /// The statement for `dialect`, with the managed timestamps that are not among the
    /// columns bound to `now`; `None` when the select can return nothing.
    fn statement(&self, dialect: Dialect, now: &Bind) -> Result<Option<Statement>> {
        if let Some(name) = self
            .columns
            .iter()
            .enumerate()
            .find_map(|(at, name)| self.columns[..at].contains(name).then_some(name))
        {
            return Err(Error::Configuration(format!(
                "insert_select names the column `{name}` twice"
            )));
        }
        if self.select.answers_nothing() {
            return Ok(None);
        }
        let (mut columns, mut select) = (self.columns.clone(), self.select.clone());
        // A type of a shared table writes its own discriminator, as `insert_all` does.
        let mut own = Vec::new();
        crate::write::sti_type::<M>(&mut own);
        for (column, bind) in own {
            if !columns.contains(&column) {
                columns.push(column);
                select.columns.push(Node::Bind(bind));
            }
        }
        for managed in M::CREATED_AT.iter().chain(M::UPDATED_AT).copied() {
            if M::RECORD_TIMESTAMPS && !columns.contains(&managed) {
                columns.push(managed);
                select.columns.push(Node::Bind(now.clone()));
            }
        }
        if self.ignore {
            crate::render::insert_select_ignore(M::TABLE, &columns, &select, dialect).map(Some)
        } else {
            crate::render::insert_select(M::TABLE, &columns, &select, dialect).map(Some)
        }
    }

    /// The SQL `run` sends, for logs and tests. Binds stay placeholders; a statement
    /// that returns nothing is the empty string.
    pub fn to_sql(&self, dialect: Dialect) -> Result<String> {
        let now = chrono::Utc::now().to_bind();
        Ok(self
            .statement(dialect, &now)?
            .map_or_else(String::new, |s| s.sql.into()))
    }

    /// Run the statement: the number of rows inserted. A model's managed timestamps
    /// that are not among the columns are set to the clock's now, like `insert`.
    pub async fn run<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        match self.statement(db.dialect(), &db.now().to_bind())? {
            Some(statement) => db.__execute(statement).await,
            None => Ok(0),
        }
    }
}
