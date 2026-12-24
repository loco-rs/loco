//! `disable_joins`: a `through` relation read one statement per link.
//!
//! A relation declared `disable_joins` builds a query whose [`SelectAst::disabled`] holds its
//! links. The terminal methods that send a select call [`resolve`] first: it reads every link but
//! the last (Rails `DisableJoinsAssociationScope`), then turns the last into the query's own
//! `WHERE <key> IN (<ids>)`, so what the caller added (`filter`, `order`, `limit`, `count`,
//! `pluck`) applies to the target as on any query.

use crate::ast::Node;
use crate::ast::SelectAst;
use crate::error::Result;
use crate::exec::Executor;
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
}

impl InMemory {
    /// `rows` ordered by the position of their key among the ids, a group of one key in the
    /// order it was read, then offset and limit.
    #[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
    pub(crate) fn arrange<M: Model>(&self, rows: Vec<M>) -> Vec<M> {
        self.arrange_by(rows, &|row, column| crate::model::bind_of(row, column))
    }

    /// [`arrange`](Self::arrange) for rows whose columns `bind` reads.
    #[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
    pub(crate) fn arrange_by<M>(
        &self,
        rows: Vec<M>,
        bind: &dyn Fn(&M, &str) -> Option<Bind>,
    ) -> Vec<M> {
        let key_of = |row: &M| -> Option<Bind> {
            let mut parts: Vec<Bind> = self
                .key_cols
                .iter()
                .filter_map(|c| bind(row, c))
                .collect();
            if parts.len() == 1 {
                parts.pop()
            } else {
                Some(Bind::Row(parts))
            }
        };
        let mut slots: Vec<Vec<M>> = self.ids.iter().map(|_| Vec::new()).collect();
        for row in rows {
            if let Some(at) =
                key_of(&row).and_then(|k| self.ids.iter().position(|i| same_key(i, &k)))
            {
                slots[at].push(row);
            }
        }
        let mut out: Vec<M> = slots.into_iter().flatten().collect();
        let skip = self.offset.unwrap_or(0) as usize;
        if skip > 0 {
            out.drain(..skip.min(out.len()));
        }
        if let Some(n) = self.limit {
            out.truncate(n as usize);
        }
        out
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

/// Order `ast` by the position of its key among `ids`, as the in-memory order does.
#[allow(clippy::cast_possible_wrap, reason = "count or index, far below max")]
fn order_by_ids(ast: &mut SelectAst, key_cols: &[&'static str], ids: &[Bind]) {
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
    ast.order.push(crate::ast::OrderAst {
        expr: Node::Case {
            operand: None,
            arms,
            otherwise: None,
        },
        desc: false,
        nulls: None,
        bare: false,
    });
}

/// What a terminal does with the order, limit and offset of an ordered-link chain.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// The terminal reads rows: they are put in the order of the ids and cut in memory.
    Memory,
    /// The terminal counts, tests or plucks: the window stays in the statement, which bounds the
    /// result and does not depend on the order of the rows.
    Sql,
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
    if window == Window::Sql {
        // Rows are not read, but a `limit` or `offset` still picks rows: order them by the
        // position of their key among the ids, as the in-memory order does, so the window holds
        // the same rows as Rails' (which loads, orders by the ids, then cuts).
        order_by_ids(ast, &last.key_cols, &ids);
        return Ok(None);
    }
    let shape = InMemory {
        ids,
        key_cols: last.key_cols.clone(),
        limit: ast.limit.take(),
        offset: ast.offset.take(),
    };
    ast.order.clear();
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

/// The keys `owner` reaches by following each layer's `(from, to)` pairs in turn.
fn walk_layers(owner: &Bind, layers: &[Vec<(Bind, Bind)>]) -> Vec<Bind> {
    let mut ids = vec![owner.clone()];
    for layer in layers {
        let mut next: Vec<Bind> = Vec::new();
        for (from, to) in layer {
            if has(&ids, from) && !has(&next, to) {
                next.push(to.clone());
            }
        }
        ids = next;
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
    let (layers, rows) =
        read_preload(hops, keys, filter, order, t, &crate::exec::Erased::new(db)).await?;
    let mut targets: Vec<(R::Target, Bind)> = Vec::with_capacity(rows.len());
    for (row, key) in rows {
        targets.push((<R::Target as Model>::__found(&row, 0)?, key));
    }
    let mut out = Vec::new();
    for owner in keys {
        let ids = walk_layers(owner, &layers);
        let owner_key = <R::Key as SqlType>::from_bind(owner);
        for (target, key) in &targets {
            if has(&ids, key) {
                out.push((target.clone(), owner_key.clone()));
            }
        }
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
    let mut columns = t.columns_nodes();
    columns.extend(last.key_cols.iter().map(|c| Node::column(last.table, c)));
    let mut ast = SelectAst::new(t.table, columns);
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
