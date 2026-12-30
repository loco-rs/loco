//! A long `AND` / `OR`, written with a list of what is left to write instead of a call per level.

use std::collections::VecDeque;

use super::{expr, needs_parens, prec, Op, Prec, Side, R};
use crate::ast::{BinOp, Logic, Node};
use crate::error::Dialect;
use crate::render::dialect::SqlDialect;
use crate::render::sql::Sink;

/// SQLite reads `a OR b OR c` as a tree one level deeper per term and refuses one deeper than
/// 1000. A longer chain is written there in parenthesised groups of this many.
const GROUP: usize = 256;

enum Step<'a> {
    Text(&'static str),
    /// A node as the operand of an `OR`: `1=0` has no parentheses there.
    Branch(&'a Node),
    Node(&'a Node),
    /// Terms `from..to` of a chain.
    Terms(&'a VecDeque<Node>, BinOp, usize, usize),
}

/// The class a chain is parenthesised by.
pub(super) fn logic_prec<D: SqlDialect>(long: &Logic) -> Prec {
    match long.items.front() {
        Some(only) if long.items.len() == 1 => prec::<D>(only),
        _ => Prec::Binary(outer(long.op)),
    }
}

const fn outer(op: BinOp) -> Op {
    if matches!(op, BinOp::And) {
        Op::And
    } else {
        Op::Or
    }
}

/// `node` as an operand of `op`, on the list back to front.
fn operand<'a, D: SqlDialect>(todo: &mut Vec<Step<'a>>, node: &'a Node, op: Op, side: Side) {
    let step = if op == Op::Or {
        Step::Branch(node)
    } else {
        Step::Node(node)
    };
    if needs_parens(prec::<D>(node), op, side) {
        todo.extend([Step::Text(")"), step, Step::Text("(")]);
    } else {
        todo.push(step);
    }
}

const fn joint(op: BinOp) -> &'static str {
    if matches!(op, BinOp::And) {
        " AND "
    } else {
        " OR "
    }
}

/// Terms `from..to` of a chain, back to front; in groups when there are too many for SQLite.
fn terms<'a, D: SqlDialect>(
    todo: &mut Vec<Step<'a>>,
    items: &'a VecDeque<Node>,
    op: BinOp,
    (from, to): (usize, usize),
) {
    if D::DIALECT == Dialect::Sqlite && to - from > GROUP {
        let mut size = GROUP;
        while (to - from).div_ceil(size) > GROUP {
            size *= GROUP;
        }
        for start in (from..to).step_by(size).rev() {
            todo.extend([
                Step::Text(")"),
                Step::Terms(items, op, start, to.min(start + size)),
                Step::Text("("),
            ]);
            if start > from {
                todo.push(Step::Text(joint(op)));
            }
        }
        return;
    }
    for at in (from..to).rev() {
        let side = if at == 0 { Side::Left } else { Side::Right };
        operand::<D>(todo, &items[at], outer(op), side);
        if at > from {
            todo.push(Step::Text(joint(op)));
        }
    }
}

pub(super) fn long<D: SqlDialect, S: Sink>(logic: &Logic, out: &mut S) -> R {
    let plain = |item: &Node| !item.nests() && !matches!(item, Node::NoRows);
    if logic.items.len() <= GROUP && logic.items.iter().all(plain) {
        for (at, item) in logic.items.iter().enumerate() {
            if at > 0 {
                out.push(joint(logic.op));
            }
            // The side matters to an `AND` in an `AND` only, and there is none here.
            let parens = needs_parens(prec::<D>(item), outer(logic.op), Side::Right);
            super::operand(out, parens, |out| expr::<D, S>(item, out))?;
        }
        return Ok(());
    }
    let mut todo = Vec::new();
    whole::<D>(&mut todo, logic);
    while let Some(step) = todo.pop() {
        let node = match step {
            Step::Text(text) => {
                out.push(text);
                continue;
            }
            Step::Terms(items, op, from, to) => {
                terms::<D>(&mut todo, items, op, (from, to));
                continue;
            }
            Step::Branch(Node::NoRows) => {
                out.push("1=0");
                continue;
            }
            Step::Branch(node) | Step::Node(node) => node,
        };
        match node {
            Node::Logic(inner) => whole::<D>(&mut todo, inner),
            Node::Binary(left, op @ (BinOp::And | BinOp::Or), right) => {
                operand::<D>(&mut todo, right, outer(*op), Side::Right);
                todo.push(Step::Text(joint(*op)));
                operand::<D>(&mut todo, left, outer(*op), Side::Left);
            }
            Node::Flat(inner) => todo.push(Step::Node(inner)),
            Node::Not(inner) => {
                operand::<D>(&mut todo, inner, Op::Not, Side::Operand);
                todo.push(Step::Text("NOT "));
            }
            leaf => expr::<D, S>(leaf, out)?,
        }
    }
    Ok(())
}

fn whole<'a, D: SqlDialect>(todo: &mut Vec<Step<'a>>, logic: &'a Logic) {
    match logic.items.front() {
        Some(only) if logic.items.len() == 1 => todo.push(Step::Node(only)),
        _ => terms::<D>(todo, &logic.items, logic.op, (0, logic.items.len())),
    }
}
