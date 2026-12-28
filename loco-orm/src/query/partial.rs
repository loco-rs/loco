//! Partially loaded records (Rails `select(:id, :body)`).
//!
//! Rails fills only the selected attributes of a model and raises `MissingAttributeError` when
//! another one is read. [`Query::select_partial`] reads the same way: the rows are
//! [`Partial<M>`] values that know which columns they carry ([`attribute_names`](Partial::attribute_names),
//! [`has`](Partial::has)) and read one at its own type ([`get`](Partial::get)); a column that was
//! not selected is [`Error::MissingAttribute`], not a `None`. [`set`](Partial::set) writes one in memory, selected or not (Rails `topic[:title] = ..`); it never touches the database.

use std::marker::PhantomData;

use super::{Query, Select};
use crate::ast::Node;
use crate::driver::Row;
use crate::error::{Error, Result};
use crate::exec::Executor;
use crate::inspect::StandIn;
use crate::load::LoadSet;
use crate::model::{Column, ColumnInfo, Keyed, Model};
use crate::types::{Bind, Nullability, SqlType};

/// A row read with a column list of its own (`select_partial`). Typed reads only.
#[derive(Clone)]
pub struct Partial<M> {
    cells: Vec<(&'static str, Option<Bind>)>,
    _marker: PhantomData<fn() -> M>,
}

impl<M: Model> Partial<M> {
    /// Rails `Model.instantiate(attributes)`: a record built from a row's values with no query,
    /// carrying only the columns the shape sets, in call order; reading any other column is
    /// [`Error::MissingAttribute`], as Rails' `MissingAttributeError`.
    #[must_use]
    pub fn instantiate<R: crate::write::PartialRow<M>>(row: R) -> Self {
        let mut values = row.__partial();
        crate::password::settle_here::<M, _>(&mut values);
        Self {
            cells: values
                .into_iter()
                .map(|(name, bind)| (name, Some(bind)))
                .collect(),
            _marker: PhantomData,
        }
    }

    /// The cells, in select order.
    #[cfg(feature = "msgpack")]
    pub(crate) fn cells(&self) -> &[(&'static str, Option<Bind>)] {
        &self.cells
    }

    /// A row of these cells.
    #[cfg(feature = "msgpack")]
    pub(crate) const fn of_cells(cells: Vec<(&'static str, Option<Bind>)>) -> Self {
        Self {
            cells,
            _marker: PhantomData,
        }
    }

    /// The selected columns, in select order (Rails `attributes.keys`).
    #[must_use]
    pub fn attribute_names(&self) -> Vec<&'static str> {
        // A `#[transient]` attribute's column is `~name`; it is known as `name`.
        self.cells
            .iter()
            .map(|(name, _)| name.strip_prefix('~').unwrap_or(name))
            .collect()
    }

    /// How many columns the row carries (Rails `attributes.size`).
    #[must_use]
    pub const fn len(&self) -> usize {
        self.cells.len()
    }

    /// True when no column was selected.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Rails' `inspect` of a partially loaded record: the attributes
    /// [`Model::attributes_for_inspect`] lists that the query selected (`#<Topic id: 1>` for
    /// `select(:id)`), else every selected column in select order. A model's own
    /// [`Inspect`](crate::inspect::Inspect) holds here too.
    #[must_use]
    pub fn inspect(&self) -> String {
        let own = self.stand_in();
        own.whole().unwrap_or_else(|| {
            let listed = crate::inspect::listed::<M>();
            crate::inspect::text::<M>(&self.inspect_lines(&own, listed.as_deref()))
        })
    }

    /// The record a model's own `Inspect` is asked on.
    fn stand_in(&self) -> StandIn<M> {
        StandIn::of(&|name| {
            let cell = self.cells.iter().find(|(c, _)| *c == name)?;
            cell.1.clone()
        })
    }

    /// Rails' `full_inspect`: every selected column, in select order.
    #[must_use]
    pub fn full_inspect(&self) -> String {
        crate::inspect::text::<M>(&self.inspect_lines(&self.stand_in(), None))
    }

    /// Ruby's `PP.pp` of the record (see [`Model::pretty_print`]).
    #[must_use]
    pub fn pretty_print(&self) -> String {
        let own = self.stand_in();
        if let Some(text) = own.whole() {
            return format!("{text}\n");
        }
        let lines = self.inspect_lines(&own, crate::inspect::listed::<M>().as_deref());
        crate::inspect::pretty::<M>(std::ptr::from_ref(self) as usize, &lines)
    }

    fn inspect_lines(
        &self,
        own: &StandIn<M>,
        only: Option<&[&'static str]>,
    ) -> Vec<(&'static str, String)> {
        let shown = |(name, bind): &(&'static str, Option<Bind>)| {
            let field = crate::model::column_info(M::COLUMNS, name).map_or(*name, |c| c.field);
            let text = bind.as_ref().map_or_else(
                || "nil".to_owned(),
                |b| crate::inspect::attribute::<M>(field, b),
            );
            // A `#[transient]` attribute's column is `~name`; it shows as `name`.
            let shown: &'static str = name;
            let shown = shown.strip_prefix('~').unwrap_or(shown);
            match own.own() {
                Some(own) => (shown, own.own_text(shown, text)),
                None => (shown, text),
            }
        };
        match only {
            None => self.cells.iter().map(shown).collect(),
            Some(names) => names
                .iter()
                .filter_map(|n| self.cells.iter().find(|(c, _)| c == n))
                .map(shown)
                .collect(),
        }
    }

    /// Rails `has_attribute?`: was the column selected?
    #[must_use]
    pub fn has<C: Column<Model = M>>(&self, _column: C) -> bool {
        self.cells.iter().any(|(name, _)| *name == C::NAME)
    }

    /// Rails `read_attribute` on a partial record: the value of a selected column; a column the
    /// query did not select reads as `None`, as `nil`, with no error (only the attribute reader
    /// and `[]` raise `MissingAttributeError`). `None` is also NULL.
    #[must_use]
    pub fn read<C: Column<Model = M>>(&self, _column: C) -> Option<C::Type> {
        self.cells
            .iter()
            .find(|(name, _)| *name == C::NAME)
            .and_then(|cell| cell.1.as_ref())
            .and_then(<C::Type as SqlType>::from_bind)
    }

    /// Rails `attribute_present?` on a partial record: false for NULL, an empty value and a
    /// column the query did not select (no error).
    #[must_use]
    pub fn present<C: Column<Model = M>>(&self, column: C) -> bool {
        self.read(column)
            .is_some_and(|v| crate::present::Attribute::present(&v))
    }

    /// Rails `write_attribute` on a partial record: store `value` for the column, whether or not
    /// the query selected it (no `MissingAttributeError` on a write). The row now carries the
    /// column. In memory only.
    #[allow(clippy::needless_pass_by_value)] // reason: the argument is consumed by value as in Rails; the taker does not need ownership.
    pub fn set<C: Column<Model = M>>(&mut self, _column: C, value: C::Type) {
        let bind = Some(<C::Type as SqlType>::to_bind(&value));
        match self.cells.iter_mut().find(|(name, _)| *name == C::NAME) {
            Some(cell) => cell.1 = bind,
            None => self.cells.push((C::NAME, bind)),
        }
    }

    /// The rows a relation reaches from the selected columns (Rails `Client.select(:id).first.firm`), read when the
    /// answer is run. A NULL link reaches nothing.
    ///
    /// # Errors
    /// `MissingAttribute` when a column the relation reads on this row was not selected, as Rails'
    /// `MissingAttributeError`.
    pub fn related<R: crate::load::Relation<Source = M>>(
        &self,
        _relation: R,
    ) -> Result<<R::Card as crate::load::Cardinality>::Rows<R::Target>> {
        use crate::load::Cardinality;
        if let Some(first) = R::hops().first() {
            for column in first.source_cols() {
                if !self.cells.iter().any(|(name, _)| *name == column) {
                    return Err(Error::MissingAttribute {
                        model: M::NAME,
                        column,
                    });
                }
            }
        }
        let held: Vec<_> = self
            .cells
            .iter()
            .filter_map(|(name, bind)| Some((*name, bind.clone()?)))
            .collect();
        Ok(R::Card::rows(super::related_query_of_values::<R>(&held)))
    }

    /// The value of a selected column, at the column's own type (`Option<T>` for a nullable
    /// column). A column the query did not select is [`Error::MissingAttribute`].
    ///
    /// # Errors
    /// `MissingAttribute` when the column was not selected; `Decode` when the stored value is NULL
    /// for a column typed NOT NULL.
    pub fn get<C: Column<Model = M>>(
        &self,
        _column: C,
    ) -> Result<<C::Null as Nullability>::Wrap<C::Type>> {
        let cell = self.cells.iter().find(|(name, _)| *name == C::NAME).ok_or(
            Error::MissingAttribute {
                model: M::NAME,
                column: C::NAME,
            },
        )?;
        let value = cell.1.as_ref().and_then(<C::Type as SqlType>::from_bind);
        <C::Null as Nullability>::wrap(value).ok_or_else(|| Error::Decode {
            model: M::NAME,
            column: C::NAME.to_owned(),
            message: "NULL in a column typed NOT NULL".to_owned(),
        })
    }
}

/// The text of [`inspect`](Partial::inspect), every selected column listed.
impl<M: Model> std::fmt::Debug for Partial<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = self.stand_in().whole();
        write!(
            f,
            "Partial({})",
            text.unwrap_or_else(|| self.full_inspect())
        )
    }
}

/// A column of the model `M`, an expression read as one ([`ReadAs`]), or a tuple of them: what
/// [`Query::select_partial`] takes.
#[doc(hidden)]
pub trait PartialColumns<M: Model> {
    #[doc(hidden)]
    fn nodes(self, out: &mut Vec<Node>);
    #[doc(hidden)]
    fn decode(
        row: &Row,
        index: &mut usize,
        out: &mut Vec<(&'static str, Option<Bind>)>,
    ) -> Result<()>;
}

fn one<C: Column>(
    row: &Row,
    index: &mut usize,
    out: &mut Vec<(&'static str, Option<Bind>)>,
) -> Result<()> {
    let value = if <C::Null as Nullability>::NULLABLE {
        <C::Type as SqlType>::decode_optional(row, *index)?
    } else {
        <C::Type as SqlType>::decode(row, *index)?
    };
    *index += 1;
    out.push((C::NAME, value.map(|v| v.to_bind())));
    Ok(())
}

const fn node<C: Column>() -> Node {
    Node::Column {
        table: <C::Model as Model>::TABLE,
        column: C::NAME,
    }
}

impl<M: Model, C: Column<Model = M>> PartialColumns<M> for C {
    fn nodes(self, out: &mut Vec<Node>) {
        out.push(node::<C>());
    }
    fn decode(
        row: &Row,
        index: &mut usize,
        out: &mut Vec<(&'static str, Option<Bind>)>,
    ) -> Result<()> {
        one::<C>(row, index, out)
    }
}

/// An expression read into a [`Partial`] row under an attribute of the model (Rails
/// `select("1 AS virtual_field")` read as records): `val(1).read_as(Topic::virtual_field)`, where the
/// attribute is a `#[transient]` field (or a column) of the expression's type. The row carries it
/// under the attribute's name, and `inspect` lists it.
pub struct ReadAs<X, C> {
    expr: X,
    _column: PhantomData<fn() -> C>,
}

/// `.read_as(Model::attribute)` on every expression; see [`ReadAs`].
pub trait ReadAsAttribute: crate::expr::IntoExpr {
    /// Read this expression as the attribute `column` of the row.
    fn read_as<C: Column<Type = Self::Type>>(self, _column: C) -> ReadAs<Self, C> {
        ReadAs {
            expr: self,
            _column: PhantomData,
        }
    }
}

impl<X: crate::expr::IntoExpr> ReadAsAttribute for X {}

impl<M: Model, X: crate::expr::IntoExpr, C: Column<Model = M, Type = X::Type>> PartialColumns<M>
    for ReadAs<X, C>
{
    fn nodes(self, out: &mut Vec<Node>) {
        let name = C::NAME.strip_prefix('~').unwrap_or(C::NAME);
        out.push(Node::Aliased(Box::new(self.expr.into_node()), name));
    }
    fn decode(
        row: &Row,
        index: &mut usize,
        out: &mut Vec<(&'static str, Option<Bind>)>,
    ) -> Result<()> {
        one::<C>(row, index, out)
    }
}

macro_rules! partial_columns {
    ($($c:ident . $at:tt),+) => {
        impl<M: Model, $($c: PartialColumns<M>),+> PartialColumns<M> for ($($c,)+) {
            fn nodes(self, out: &mut Vec<Node>) {
                $(self.$at.nodes(out);)+
            }
            fn decode(
                row: &Row,
                index: &mut usize,
                out: &mut Vec<(&'static str, Option<Bind>)>,
            ) -> Result<()> {
                $($c::decode(row, index, out)?;)+
                Ok(())
            }
        }
    };
}

partial_columns!(A.0);
partial_columns!(A.0, B.1);
partial_columns!(A.0, B.1, C.2);
partial_columns!(A.0, B.1, C.2, D.3);
partial_columns!(A.0, B.1, C.2, D.3, E.4);
partial_columns!(A.0, B.1, C.2, D.3, E.4, F.5);
partial_columns!(A.0, B.1, C.2, D.3, E.4, F.5, G.6);
partial_columns!(A.0, B.1, C.2, D.3, E.4, F.5, G.6, H.7);

fn decode_partial<M: Model, P: PartialColumns<M>>(
    row: &Row,
    index: &mut usize,
    scoped: &[ColumnInfo],
) -> Result<Partial<M>> {
    let mut cells = Vec::new();
    for column in scoped {
        cells.push((column.name, (column.read.0)(row, *index, column.nullable)?));
        *index += 1;
    }
    P::decode(row, index, &mut cells)?;
    // A name read twice is one attribute with the last value, as in Rails: a scope's column gives way to an
    // expression read under it.
    let mut kept: Vec<(&'static str, Option<Bind>)> = Vec::with_capacity(cells.len());
    for (name, value) in cells {
        match kept.iter_mut().find(|(seen, _)| *seen == name) {
            Some(cell) => cell.1 = value,
            None => kept.push((name, value)),
        }
    }
    let mut cells = kept;
    // Rails: a record read without its key still has the attribute, as nil (`select(:name).first.id`).
    if let Some(key) = M::SINGLE_KEY.filter(|key| !cells.iter().any(|(name, _)| name == key)) {
        cells.push((key, None));
    }
    Ok(Partial {
        cells,
        _marker: PhantomData,
    })
}

/// The columns of `M` in the select list `scope`, but for the ones `own` names again.
fn scoped_columns<M: Model>(scope: &[Node], own: &[Node]) -> Vec<ColumnInfo> {
    let named = |node: &Node| match node {
        Node::Column { table, column } if *table == M::TABLE => Some(*column),
        _ => None,
    };
    scope
        .iter()
        .filter_map(named)
        .filter(|name| !own.iter().any(|node| named(node) == Some(*name)))
        .filter_map(|name| {
            M::COLUMNS
                .iter()
                .find(|column| column.name == name)
                .copied()
        })
        .collect()
}

impl<M: Model, S, L> Query<M, S, L> {
    /// Rails `select(:id, :body)` read as records: a [`Partial`] per row, carrying only the
    /// named columns of `M`. An expression is read as one of them,
    /// `upper(Post::title).read_as(Post::title)`; a column of another model or a name does not
    /// compile; use [`select`](Self::select) for a typed tuple. The relations of an `includes`,
    /// `preload` or `eager_load` are not loaded onto such a row, as with `select`.
    ///
    /// When the query reads an include through a join (`eager_load`, or `includes` with `references` or its own `joins`),
    /// the row has its key first, as in Rails.
    ///
    /// The columns a scope narrowed the query to ([`narrow_select`](Self::narrow_select)) stay, before these; an
    /// expression in that list has no attribute to be read under and is left out.
    pub fn select_partial<P>(self, columns: P) -> Select<S, Partial<M>>
    where
        P: PartialColumns<M>,
        L: LoadSet<M>,
    {
        let joined = self.eager_loading();
        let mut ast = self.resolved().ast;
        ast.refined();
        let mut nodes = Vec::new();
        columns.nodes(&mut nodes);
        let mut scoped = Vec::new();
        if joined {
            scoped.extend(M::COLUMNS.iter().filter(|c| c.primary_key).copied());
        }
        if ast.narrowed {
            scoped.extend(scoped_columns::<M>(&ast.columns, &nodes));
        }
        ast.columns = scoped
            .iter()
            .map(|column| Node::column(M::TABLE, column.name))
            .chain(nodes)
            .collect();
        ast.narrowed = false;
        Select {
            ast,
            decode: std::sync::Arc::new(move |row: &Row, index: &mut usize| {
                decode_partial::<M, P>(row, index, &scoped)
            }),
            _marker: PhantomData,
        }
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed, S> Select<S, Partial<M>> {
    /// The rows with these keys (Rails `select(:title).find([4, 2, 5])`), by the rules of
    /// [`Query::find_many`]: the primary key joins the select list when it is not in it, a repeated
    /// key counts once, no keys is no rows, a key with no row is `Error::NotFound`, and without an
    /// order the rows are in the order of the keys.
    pub async fn find_many<E, K, I>(mut self, wanted: I, db: &E) -> Result<Vec<Partial<M>>>
    where
        E: Executor,
        K: Into<M::Key>,
        I: IntoIterator<Item = K>,
    {
        let mut seen = std::collections::HashSet::new();
        let mut keys: Vec<M::Key> = wanted
            .into_iter()
            .map(Into::into)
            .filter(|key: &M::Key| seen.insert(key.clone()))
            .collect();
        let ordered = self.ast.order.is_empty();
        if ordered {
            let window = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
            let skip = self.ast.offset.take().map_or(0, window);
            let take = self.ast.limit.take().map_or(usize::MAX, window);
            keys = keys.into_iter().skip(skip).take(take).collect();
        }
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let conditions = super::conditions_text_of(&self.ast, db);
        let key_at = self.ast.columns.len();
        self.ast
            .columns
            .extend(crate::model::key_select_columns::<M>());
        let decode = self.decode;
        let keyed = Select::<S, (M::Key, Partial<M>)> {
            ast: self.ast,
            decode: std::sync::Arc::new(move |row, index| {
                let mut partial = decode(row, index)?;
                let key = <M::Key as SqlType>::decode(row, key_at)?
                    .ok_or_else(|| Error::decode(key_at, "NULL primary key"))?;
                let parts = match key.to_bind() {
                    Bind::Row(parts) => parts,
                    one => vec![one],
                };
                for (name, bind) in M::KEY_COLUMNS.iter().zip(parts) {
                    match partial.cells.iter_mut().find(|(cell, _)| cell == name) {
                        Some(cell) => cell.1 = Some(bind),
                        None => partial.cells.push((name, Some(bind))),
                    }
                }
                Ok((key, partial))
            }),
            _marker: PhantomData,
        };
        let not_found = |found| {
            let asked: Vec<&M::Key> = keys.iter().collect();
            crate::model::key_not_found_where::<M>(&asked, found, conditions.clone())
        };
        if !ordered {
            let expected =
                super::expected_rows(keys.len() as u64, keyed.ast.offset, keyed.ast.limit);
            let mut keyed = keyed;
            keyed.ast.and_filter(crate::model::keys_filter::<M>(&keys));
            let rows = keyed.__in_all(db).await?;
            if rows.len() as u64 != expected {
                return Err(not_found(rows.len()));
            }
            return Ok(rows.into_iter().map(|(_, row)| row).collect());
        }
        let mut rows = Vec::with_capacity(keys.len());
        for chunk in keys.chunks(crate::model::keys_per_statement::<M>(keys.len())) {
            let mut part = keyed.clone();
            part.ast.and_filter(crate::model::keys_filter::<M>(chunk));
            rows.append(&mut part.__in_all(db).await?);
        }
        let found = rows.len();
        if found != keys.len() {
            return Err(not_found(found));
        }
        let mut by_key: std::collections::HashMap<M::Key, Partial<M>> = rows.into_iter().collect();
        keys.iter()
            .map(|key| by_key.remove(key).ok_or_else(|| not_found(found)))
            .collect()
    }
}
