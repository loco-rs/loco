//! `disable_joins`: a `through` relation read one statement per link.
//!
//! A relation declared `disable_joins` builds a query whose [`SelectAst::disabled`] holds its
//! links. The terminal methods that send a select call [`resolve`] first: it reads every link but
//! the last (Rails `DisableJoinsAssociationScope`), then turns the last into the query's own
//! `WHERE <key> IN (<ids>)`, so what the caller added (`filter`, `order`, `limit`, `count`,
//! `pluck`) applies to the target as on any query.

use crate::ast::{Func, Node, SelectAst};
use crate::error::Result;
use crate::exec::{Dialect, Executor};
use crate::load::in_keys;
use crate::model::Model;
use crate::types::Bind;

/// Rows the last statement returned in no order the relation defined: put them in the order of
/// the ids (Rails `DisableJoinsAssociationRelation#load`), then apply the limit and offset.
pub struct InMemory {
    ids: Vec<Bind>,
    key_cols: Vec<&'static str>,
    limit: Option<u64>,
    offset: Option<u64>,
    /// See [`DisabledJoins::tail`](crate::ast::DisabledJoins::tail).
    tail: Option<(u64, u64)>,
}

impl InMemory {
    /// `rows` ordered by the position of their key among the ids, a group of one key in the
    /// order it was read, then offset and limit.
    pub(crate) fn arrange<M: Model>(&self, rows: Vec<M>) -> Vec<M> {
        self.arrange_by(rows, &|row, column| crate::model::bind_of(row, column))
    }

    /// [`arrange`](Self::arrange) for rows whose columns `bind` reads.
    pub(crate) fn arrange_by<M>(
        &self,
        mut rows: Vec<M>,
        bind: &dyn Fn(&M, &str) -> Option<Bind>,
    ) -> Vec<M> {
        let swaps = self.swaps(rows.len(), &|at, column| bind(&rows[at], column));
        for (at, from) in swaps.iter().enumerate() {
            rows.swap(at, *from);
        }
        rows.truncate(swaps.len());
        rows
    }

    /// The exchanges that put `len` rows in order: the row for place `n` is found at `swaps[n]`
    /// once the exchanges before it are made. A row past the last exchange is not in the result.
    fn swaps(&self, len: usize, bind: &dyn Fn(usize, &str) -> Option<Bind>) -> Vec<usize> {
        let order = self.order(len, bind);
        // Which row is at a place, and where a row is.
        let mut row_at: Vec<usize> = (0..len).collect();
        let mut place_of = row_at.clone();
        let mut swaps = Vec::with_capacity(order.len());
        for (at, row) in order.into_iter().enumerate() {
            let from = place_of[row];
            let moved = row_at[at];
            row_at.swap(at, from);
            place_of[moved] = from;
            place_of[row] = at;
            swaps.push(from);
        }
        swaps
    }

    /// The rows of the result by their index, in its order.
    #[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
    fn order(&self, len: usize, bind: &dyn Fn(usize, &str) -> Option<Bind>) -> Vec<usize> {
        let mut slots: Vec<Vec<usize>> = self.ids.iter().map(|_| Vec::new()).collect();
        for row in 0..len {
            let mut parts: Vec<Bind> = self.key_cols.iter().filter_map(|c| bind(row, c)).collect();
            let key = if parts.len() == 1 {
                parts.pop()
            } else {
                Some(Bind::Row(parts))
            };
            if let Some(at) = key.and_then(|k| self.ids.iter().position(|i| same_key(i, &k))) {
                slots[at].push(row);
            }
        }
        let window = slots
            .into_iter()
            .flatten()
            .skip(self.offset.unwrap_or(0) as usize)
            .take(self.limit.map_or(usize::MAX, |n| n as usize));
        match self.tail {
            None => window.collect(),
            Some((n, skip)) => {
                let mut rows: Vec<usize> = window.collect();
                rows.reverse();
                rows.into_iter()
                    .skip(skip as usize)
                    .take(n as usize)
                    .collect()
            }
        }
    }
}

/// Two key values are the same: integers of any width compare by value (a `SMALLINT`, `INTEGER`
/// and `BIGINT` key read from a column and from a statement agree).
fn same_key(a: &Bind, b: &Bind) -> bool {
    let int = |bind: &Bind| match bind {
        Bind::I16(v) => Some(i64::from(*v)),
        Bind::I32(v) => Some(i64::from(*v)),
        Bind::I64(v) => Some(*v),
        _ => None,
    };
    match (a, b) {
        (Bind::Row(x), Bind::Row(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(l, r)| same_key(l, r))
        }
        _ => match (int(a), int(b)) {
            (Some(l), Some(r)) => l == r,
            _ => a == b,
        },
    }
}

/// Integers by value, text and uuids as written; anything else keeps its place.
fn compare_keys(a: &Bind, b: &Bind) -> std::cmp::Ordering {
    let int = |bind: &Bind| match bind {
        Bind::I16(v) => Some(i64::from(*v)),
        Bind::I32(v) => Some(i64::from(*v)),
        Bind::I64(v) => Some(*v),
        _ => None,
    };
    match (a, b) {
        (Bind::Text(x), Bind::Text(y)) => x.cmp(y),
        (Bind::Uuid(x), Bind::Uuid(y)) => x.cmp(y),
        (Bind::Row(x), Bind::Row(y)) => x
            .iter()
            .zip(y)
            .map(|(l, r)| compare_keys(l, r))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal),
        _ => match (int(a), int(b)) {
            (Some(l), Some(r)) => l.cmp(&r),
            _ => std::cmp::Ordering::Equal,
        },
    }
}

fn has(list: &[Bind], bind: &Bind) -> bool {
    list.iter().any(|item| same_key(item, bind))
}

/// `key IN (ids)`, `key = id` for one.
fn key_filter(cols: &[&'static str], table: &'static str, ids: &[Bind]) -> Node {
    let nodes: Vec<Node> = cols.iter().map(|c| Node::column(table, c)).collect();
    let first = if nodes.len() == 1 {
        nodes.into_iter().next().unwrap_or(Node::Const(false))
    } else {
        Node::Row(nodes)
    };
    if (ids.len(), matches!(first, Node::Row(_))) == (1, false) {
        return crate::load::eq_key(first, ids[0].clone());
    }
    in_keys(first, ids.iter().cloned())
}

/// The row's key at `from..from + width` as one bind (a `Row` for a composite key); `None` when
/// a part is `NULL`.
fn key_bind_at(row: &crate::driver::Row, from: usize, width: usize) -> Result<Option<Bind>> {
    let mut parts = Vec::with_capacity(width);
    for at in from..from + width {
        match row.get_key(at)? {
            Some(bind) => parts.push(bind),
            None => return Ok(None),
        }
    }
    Ok(Some(if width == 1 {
        parts.remove(0)
    } else {
        Bind::Row(parts)
    }))
}

/// The distinct keys the link reads from the rows whose key is in `ids`, in key order when the
/// link has no order of its own.
async fn next_ids<E: Executor>(
    link: &crate::ast::DisabledLink,
    ids: &[Bind],
    db: &E,
) -> Result<Vec<Bind>> {
    let mut step = SelectAst::new(
        link.table,
        link.next_cols
            .iter()
            .map(|c| Node::column(link.table, c))
            .collect(),
    );
    step.and_filter(key_filter(&link.key_cols, link.table, ids));
    if let Some(filter) = &link.filter {
        step.and_filter(filter.clone());
    }
    step.order = link.order.clone();
    step.distinct = link.distinct;
    let rows = db
        .__fetch(crate::render::select(&step, db.dialect())?)
        .await?;
    let width = link.next_cols.len();
    let mut next: Vec<Bind> = Vec::with_capacity(rows.len());
    for row in &rows {
        if let Some(bind) = key_bind_at(row, 0, width)?
            && !next.contains(&bind)
        {
            next.push(bind);
        }
    }
    if link.order.is_empty() {
        // No order was asked for: the ids go in key order, so the next statement does not
        // depend on the order the database happened to return the rows in.
        next.sort_by(compare_keys);
    }
    Ok(next)
}

/// Order `ast` by the position of its key among `ids`, as the in-memory order does: before the
/// order it has when it reads rows or a window of them (`leading`), else after it.
#[allow(clippy::cast_possible_wrap, reason = "count or index, far below max")]
fn order_by_ids(ast: &mut SelectAst, key_cols: &[&'static str], ids: &[Bind], leading: bool) {
    let arms: Vec<(Node, Node)> = ids
        .iter()
        .enumerate()
        .map(|(at, id)| {
            let parts = match id {
                Bind::Row(parts) => parts.clone(),
                one => vec![one.clone()],
            };
            let test = key_cols
                .iter()
                .zip(parts)
                .map(|(c, b)| {
                    Node::column(ast.table, c).binary(crate::ast::BinOp::Eq, Node::Bind(b))
                })
                .reduce(Node::and)
                .unwrap_or(Node::Const(false));
            (test, Node::Bind(Bind::I64(at as i64 + 1)))
        })
        .collect();
    let by_id = crate::ast::OrderAst {
        expr: Node::Case {
            operand: None,
            arms,
            otherwise: None,
        },
        desc: false,
        nulls: None,
        bare: false,
    };
    let at = if leading { 0 } else { ast.order.len() };
    ast.order.insert(at, by_id);
}

/// `SELECT DISTINCT a .. ORDER BY b` as `SELECT a .. GROUP BY a ORDER BY MIN(b)`: PostgreSQL orders a distinct list only
/// by what is in it, and the order of the ids is not.
fn group_distinct(ast: &mut SelectAst) {
    let plain = ast.columns.iter().all(|c| matches!(c, Node::Column { .. }));
    if !ast.distinct || !plain || !ast.group_by.is_empty() || !ast.set_ops.is_empty() {
        return;
    }
    ast.distinct = false;
    ast.group_by.clone_from(&ast.columns);
    for order in &mut ast.order {
        if ast.columns.contains(&order.expr) {
            continue;
        }
        let first = if order.desc { Func::Max } else { Func::Min };
        let expr = std::mem::replace(&mut order.expr, Node::Const(false));
        order.expr = Node::Func(first, vec![expr]);
    }
}

/// What a terminal does with the order, limit and offset of an ordered-link chain.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// The terminal reads rows: they are put in the order of the ids and cut in memory.
    Memory,
    /// The terminal counts, tests or plucks: the window stays in the statement, which bounds the
    /// result and does not depend on the order of the rows.
    Sql,
    /// The terminal reads values (`pluck`): as `Sql`, and a distinct list is cut in the order of the ids.
    List,
    /// A bulk write: as `Sql`, and with no window there is nothing to order.
    Write,
    /// A calculation: one value for all the rows, or for each group, in no order.
    Value,
    /// The terminal reads rows joined to others (`eager_load`): they are ordered in the statement.
    Ordered,
}

/// Read the links before the last and rewrite `ast` to read the last. `None` when the query is
/// not a `disable_joins` read, or the rows keep the order SQL gave them (or `window` is `Sql`).
pub async fn resolve<E: Executor>(
    ast: &mut SelectAst,
    db: &E,
    window: Window,
) -> Result<Option<InMemory>> {
    let Some(disabled) = ast.disabled.take() else {
        return Ok(None);
    };
    let Some((last, before)) = disabled.links.split_last() else {
        return Ok(None);
    };
    let mut ids = vec![disabled.owner.clone()];
    for link in before {
        // Boxed: inline, this fetch would size the future of every count, exists and read.
        let next = Box::pin(next_ids(link, &ids, db)).await?;
        if next.is_empty() {
            // Rails: `where(key: [])` is `none`: the last statement is not sent.
            ast.and_filter(Node::Const(false));
            return Ok(None);
        }
        ids = next;
    }
    let mut keyed = key_filter(&last.key_cols, ast.table, &ids);
    if let Some(filter) = &last.filter {
        keyed = keyed.and(filter.clone());
    }
    ast.filter = Some(match ast.filter.take() {
        Some(own) => keyed.and(own),
        None => keyed,
    });
    if !disabled.memory_order {
        return Ok(None);
    }
    if window != Window::Memory {
        // Rows are not read, but a `limit` or `offset` still picks rows: order them by the
        // position of their key among the ids, as the in-memory order does, so the window holds
        // the same rows as Rails' (which loads, orders by the ids, then cuts).
        let leading = window == Window::Ordered || ast.limit.is_some() || ast.offset.is_some();
        // A distinct list with no window keeps the order asked for (Rails plucks without the ids' order).
        let listed = leading || (window != Window::Write && !ast.distinct);
        if window != Window::Value && listed {
            order_by_ids(ast, &last.key_cols, &ids, leading);
        }
        if window == Window::List && leading && db.dialect() == Dialect::Postgres {
            group_distinct(ast);
        }
        return Ok(None);
    }
    let shape = InMemory {
        ids,
        key_cols: last.key_cols.clone(),
        limit: ast.limit.take(),
        offset: ast.offset.take(),
        tail: disabled.tail,
    };
    Ok(Some(shape))
}

/// One `before` link of a preload: the `(from, to)` key pairs of the rows whose key is in
/// `current`, and the distinct `to` keys.
async fn read_layer<E: Executor>(
    link: &crate::ast::DisabledLink,
    current: &[Bind],
    db: &E,
) -> Result<(Vec<(Bind, Bind)>, Vec<Bind>)> {
    let width = link.key_cols.len();
    let mut columns: Vec<Node> = link
        .key_cols
        .iter()
        .map(|c| Node::column(link.table, c))
        .collect();
    columns.extend(link.next_cols.iter().map(|c| Node::column(link.table, c)));
    let mut step = SelectAst::new(link.table, columns);
    step.and_filter(key_filter(&link.key_cols, link.table, current));
    if let Some(f) = &link.filter {
        step.and_filter(f.clone());
    }
    step.order = link.order.clone();
    for note in &link.notes {
        step.annotate(note);
    }
    let rows = db
        .__fetch(crate::render::select(&step, db.dialect())?)
        .await?;
    let mut pairs: Vec<(Bind, Bind)> = Vec::new();
    let mut next: Vec<Bind> = Vec::new();
    for row in &rows {
        let (Some(from), Some(to)) = (
            key_bind_at(row, 0, width)?,
            key_bind_at(row, width, link.next_cols.len())?,
        ) else {
            continue;
        };
        if !has(&next, &to) {
            next.push(to.clone());
        }
        pairs.push((from, to));
    }
    Ok((pairs, next))
}

/// The keys `owner` reaches by following each layer's `(from, to)` pairs in turn: one for each
/// path, in the order the links were read (Rails `through_records.flat_map`).
fn walk_layers(owner: &Bind, layers: &[Vec<(Bind, Bind)>]) -> Vec<Bind> {
    let mut ids = vec![owner.clone()];
    for layer in layers {
        ids = ids
            .iter()
            .flat_map(|id| layer.iter().filter(move |(from, _)| same_key(from, id)))
            .map(|(_, to)| to.clone())
            .collect();
    }
    ids
}

/// The `(target, owner key)` pairs a preload of a `disable_joins` relation reads for `keys`
/// (the owners' values of the first link's column): one statement per link, the last link
/// reading the targets (Rails `Author.preload(:no_joins_comments)`: the owners, then a
/// statement per link). The owners are matched to targets by composing the links' key pairs.
pub async fn preload_rows<R: crate::load::Relation, E: Executor>(
    keys: &[Bind],
    filter: Option<&Node>,
    order: &[crate::ast::OrderAst],
    deleted: Option<crate::load::Deleted>,
    db: &E,
) -> Result<Vec<(R::Target, Option<R::Key>)>> {
    use crate::types::SqlType;
    let mut hops = R::hops();
    crate::load::apply_deleted(&mut hops, deleted);
    let t = crate::query::TargetMeta::of::<R::Target>();
    let last = hops.last().map(|hop| &hop.scope);
    let once = last.is_some_and(|scope| scope.distinct);
    let ordered = !order.is_empty() || last.is_some_and(|scope| !scope.order.is_empty());
    let (layers, rows) =
        read_preload(hops, keys, filter, order, t, &crate::exec::Erased::new(db)).await?;
    let mut targets: Vec<(R::Target, Bind)> = Vec::with_capacity(rows.len());
    for (row, key) in rows {
        targets.push((<R::Target as Model>::__found(&row, 0)?, key));
    }
    let mut out = Vec::new();
    for owner in keys {
        let mut ids = walk_layers(owner, &layers);
        if once {
            let mut seen: Vec<Bind> = Vec::new();
            ids.retain(|id| {
                !has(&seen, id) && {
                    seen.push(id.clone());
                    true
                }
            });
        }
        let owner_key = <R::Key as SqlType>::from_bind(owner);
        let mut reached: Vec<usize> = ids
            .iter()
            .flat_map(|id| {
                let rows = targets.iter().enumerate();
                rows.filter(move |(_, (_, key))| same_key(key, id))
            })
            .map(|(at, _)| at)
            .collect();
        if ordered {
            // The order of the last statement, over all the links' rows.
            reached.sort_unstable();
        }
        out.extend(
            reached
                .into_iter()
                .map(|at| (targets[at].0.clone(), owner_key.clone())),
        );
    }
    Ok(out)
}

/// The statements of a `disable_joins` preload: the key pairs of each link before the last,
/// and the last link's target rows with the key each carries.
async fn read_preload<E: Executor>(
    hops: Vec<crate::load::Hop>,
    keys: &[Bind],
    filter: Option<&Node>,
    order: &[crate::ast::OrderAst],
    t: crate::query::TargetMeta,
    db: &E,
) -> Result<(Vec<Vec<(Bind, Bind)>>, Vec<(crate::driver::Row, Bind)>)> {
    let none = || Ok((Vec::new(), Vec::new()));
    let disabled = crate::load::disabled_joins(&hops, Bind::Bool(true));
    let Some((last, before)) = disabled.links.split_last() else {
        return none();
    };
    let mut layers: Vec<Vec<(Bind, Bind)>> = Vec::new();
    let mut current: Vec<Bind> = Vec::new();
    for key in keys {
        if !has(&current, key) {
            current.push(key.clone());
        }
    }
    for link in before {
        if current.is_empty() {
            return none();
        }
        let (pairs, next) = read_layer(link, &current, db).await?;
        layers.push(pairs);
        current = next;
    }
    if current.is_empty() {
        return none();
    }
    let width = t.columns.len();
    let mut columns = t.named_nodes();
    columns.extend(last.key_cols.iter().map(|c| Node::column(last.table, c)));
    let mut ast = SelectAst::new(t.table, columns);
    ast.model = hops.last().and_then(|hop| hop.model);
    ast.and_filter(key_filter(&last.key_cols, last.table, &current));
    if let Some(f) = &last.filter {
        ast.and_filter(f.clone());
    }
    if let Some(f) = filter {
        ast.and_filter(f.clone());
    }
    ast.order = last.order.clone();
    ast.distinct = last.distinct;
    ast.order.extend(order.iter().cloned());
    for note in &last.notes {
        ast.annotate(note);
    }
    if ast.is_empty_set() {
        return none();
    }
    let rows = db
        .__fetch(crate::render::select(&ast, db.dialect())?)
        .await?;
    let mut targets = Vec::with_capacity(rows.len());
    for row in rows {
        if let Some(bind) = key_bind_at(&row, width, last.key_cols.len())? {
            targets.push((row, bind));
        }
    }
    Ok((layers, targets))
}

#[cfg(test)]
mod tests {
    use super::{Bind, InMemory};

    fn arranged(ids: &[i64], keys: &[i64], offset: Option<u64>, limit: Option<u64>) -> Vec<String> {
        let shape = InMemory {
            ids: ids.iter().map(|id| Bind::I64(*id)).collect(),
            key_cols: vec!["key"],
            limit,
            offset,
            tail: None,
        };
        let rows = keys
            .iter()
            .enumerate()
            .map(|(at, key)| (*key, format!("{key}{}", (b'a' + at as u8) as char)))
            .collect();
        shape
            .arrange_by(rows, &|row: &(i64, String), _| Some(Bind::I64(row.0)))
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }

    #[test]
    fn rows_come_in_the_order_of_the_ids_and_of_their_reading() {
        assert_eq!(
            arranged(&[3, 1, 4, 2], &[1, 2, 3, 3, 9, 1, 2], None, None),
            ["3c", "3d", "1a", "1f", "2b", "2g"]
        );
        // Each row one place on, and the reverse.
        assert_eq!(
            arranged(&[4, 1, 2, 3], &[1, 2, 3, 4], None, None),
            ["4d", "1a", "2b", "3c"]
        );
        assert_eq!(
            arranged(&[4, 3, 2, 1], &[1, 2, 3, 4], None, None),
            ["4d", "3c", "2b", "1a"]
        );
    }

    #[test]
    fn the_window_counts_the_arranged_rows() {
        let keys = [1, 2, 3, 3, 1];
        assert_eq!(
            arranged(&[3, 1, 2], &keys, Some(1), Some(3)),
            ["3d", "1a", "1e"]
        );
        assert_eq!(arranged(&[3, 1, 2], &keys, Some(9), None), [""; 0]);
        assert_eq!(arranged(&[3, 1, 2], &keys, None, Some(0)), [""; 0]);
    }
}
