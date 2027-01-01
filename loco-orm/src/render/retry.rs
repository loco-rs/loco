//! Whether a connection error may be retried for a read (Rails `payload[:allow_retry]`, `Arel::Nodes::SqlLiteral#retryable`
//! and `Arel::Nodes::NamedFunction`): a select built from typed columns, comparisons and the aggregate functions is, one
//! that carries a raw SQL fragment or another SQL function is not (the statement may not be safe to send twice).

use crate::ast::{Func, Node, OrderAst, SelectAst};

const fn aggregate(f: Func) -> bool {
    matches!(
        f,
        Func::Count
            | Func::CountDistinct
            | Func::Sum
            | Func::SumDistinct
            | Func::Avg
            | Func::AvgDistinct
            | Func::Min
            | Func::MinDistinct
            | Func::Max
            | Func::MaxDistinct
            | Func::DecimalSum { .. }
    )
}

fn nodes(list: &[Node]) -> bool {
    list.iter().all(node)
}

fn order(list: &[OrderAst]) -> bool {
    list.iter().all(|o| node(&o.expr))
}

fn node(n: &Node) -> bool {
    match n {
        Node::Fragment { retryable, .. } => *retryable,
        Node::Func(f, args) => aggregate(*f) && nodes(args),
        // Rails `Arel::Nodes::NamedFunction`: a function the caller names is not known to be safe to send twice.
        Node::Call(..) => false,
        Node::Binary(a, _, b) => node(a) && node(b),
        Node::Logic(long) => long.items.iter().all(node),
        Node::Not(a)
        | Node::BitNot(a)
        | Node::Prefix(_, a)
        | Node::IsNull(a)
        | Node::IsNotNull(a)
        | Node::Keyed(a, _)
        | Node::Aliased(a, _)
        | Node::Cast(a, _)
        | Node::Collate(a, _) => node(a),
        Node::StartsWith { expr, .. }
        | Node::EndsWith { expr, .. }
        | Node::Contains { expr, .. } => node(expr),
        _ => predicate(n),
    }
}

/// [`node`] for the predicate nodes.
fn predicate(n: &Node) -> bool {
    match n {
        Node::In { expr, list, .. } => node(expr) && nodes(list),
        Node::Between { expr, low, high } => node(expr) && node(low) && node(high),
        Node::Like { expr, pattern, .. } | Node::Regexp { expr, pattern, .. } => {
            node(expr) && node(pattern)
        }
        Node::Distinct { left, right, .. } => node(left) && node(right),
        _ => compound(n),
    }
}

/// [`node`] for `CASE`, windows, subqueries and lists; any other node is safe.
fn compound(n: &Node) -> bool {
    match n {
        Node::Case {
            operand,
            arms,
            otherwise,
        } => {
            operand.as_deref().is_none_or(node)
                && arms.iter().all(|(c, v)| node(c) && node(v))
                && otherwise.as_deref().is_none_or(node)
        }
        Node::Over { func, .. } => node(func),
        Node::Filter { aggregate, cond } => node(aggregate) && node(cond),
        Node::Exists { query, .. } | Node::Scalar(query) | Node::InQuery { query, .. } => {
            select(query)
        }
        Node::Row(list) | Node::Grouping(_, list) => nodes(list),
        _ => true,
    }
}

/// Whether the select may be retried after a connection error.
#[must_use]
pub fn select(ast: &SelectAst) -> bool {
    nodes(&ast.columns)
        && ast.filter.as_ref().is_none_or(node)
        && nodes(&ast.group_by)
        && ast.having.as_ref().is_none_or(node)
        && order(&ast.order)
        && nodes(&ast.distinct_on)
        && ast
            .joins
            .iter()
            .all(|j| node(&j.on) && j.source.as_deref().is_none_or(select))
        && ast.from.as_deref().is_none_or(select)
        && ast.ctes.iter().all(|c| select(&c.query))
        && ast.set_ops.iter().all(|(_, s)| select(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{BinOp, GroupingKind};

    /// A raw text is not known to be safe to send twice, wherever it stands.
    #[test]
    fn a_raw_text_anywhere_is_not_retried() {
        let raw = |retryable| Node::Fragment {
            text: "now()".to_owned(),
            binds: Vec::new(),
            retryable,
        };
        for retryable in [true, false] {
            let id = || Node::Column {
                table: "posts",
                column: "id",
            };
            let long = (0..300).fold(raw(retryable), |all, _| all.joined(BinOp::And, id()));
            assert!(matches!(long, Node::Logic(_)), "{long:?}");
            for part in [
                long,
                Node::Not(Box::new(raw(retryable))),
                Node::Row(vec![id(), raw(retryable)]),
                Node::Grouping(GroupingKind::Cube, vec![raw(retryable)]),
            ] {
                assert_eq!(node(&part), retryable, "{part:?}");
            }
            let mut ordered = SelectAst::new("posts", vec![id()]);
            assert!(select(&ordered));
            ordered.order.push(OrderAst {
                expr: raw(retryable),
                desc: false,
                nulls: None,
                bare: false,
            });
            assert_eq!(select(&ordered), retryable);
        }
    }
}
