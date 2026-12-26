//! `AND` and `OR` of any length.
//!
//! `a.or(b).or(c)` is a tree with one level per condition, and what reads a tree calls itself once
//! per level: some thousand conditions, which a request may well name, would run a thread out of
//! stack and end the process. So a chain of [`LONG`] terms becomes one flat list, a [`Logic`]. What
//! cannot be flat (`((a OR b) AND c) OR d ..`) is counted, and past [`DEEPEST`] levels it is
//! [`Node::TooDeep`], an error when the query is written.

use std::collections::VecDeque;

use loco_orm_macros::SharedClone;

use super::{BinOp, Node};

/// The terms from which a chain is kept as a list. A shorter one is a tree of [`Node::Binary`].
const LONG: usize = 32;

/// The levels a right operand may have and stay as it was given, in parentheses of its own.
const NESTED: usize = 16;

/// The deepest nesting of `AND`, `OR` and `NOT` that is written; also what SQLite reads.
pub(crate) const DEEPEST: usize = 1000;

/// `items[0] op items[1] op ..`, `op` being `And` or `Or`. A first item is written as a left operand
/// is, the others as right ones. One item alone is that item.
#[derive(SharedClone, Debug, PartialEq)]
pub struct Logic {
    pub op: BinOp,
    pub items: VecDeque<Node>,
    /// The levels of `AND`, `OR` and `NOT` in it, itself included.
    depth: usize,
}

/// How many levels of logic `node` has. It counts `budget` down by the nodes it visits, and a
/// budget it used up says the answer is not the whole one.
fn depth(node: &Node, budget: &mut usize) -> usize {
    let children = match node {
        Node::Logic(long) => return long.depth,
        Node::Binary(a, BinOp::And | BinOp::Or, b) => [Some(a), Some(b)],
        Node::Not(a) | Node::Flat(a) => [Some(a), None],
        _ => return 0,
    };
    if *budget == 0 {
        return 0;
    }
    *budget -= 1;
    let mut deepest = 0;
    for child in children.into_iter().flatten() {
        deepest = deepest.max(depth(child, budget));
    }
    deepest + 1
}

/// The levels of a node that is no longer than [`Node::joined`] and [`Node::negate`] leave one.
fn depth_of(node: &Node) -> usize {
    depth(node, &mut (4 * LONG))
}

impl Logic {
    const fn new(op: BinOp) -> Self {
        Self {
            op,
            items: VecDeque::new(),
            depth: 1,
        }
    }

    fn push(&mut self, item: Node) {
        self.depth = self.depth.max(1 + depth_of(&item));
        self.items.push_back(item);
    }

    /// The left operand of a chain: its own terms when it is one.
    fn push_left(&mut self, mut node: Node) {
        let mut rights = Vec::new();
        loop {
            match node {
                Node::Binary(left, op, right) if op == self.op => {
                    rights.push(*right);
                    node = *left;
                }
                Node::Logic(long) if long.op == self.op => {
                    self.append(*long);
                    break;
                }
                other => {
                    self.push(other);
                    break;
                }
            }
        }
        for right in rights.into_iter().rev() {
            self.push_right(right);
        }
    }

    /// A right operand: its terms when it is a long chain or on its way to one, else as it is.
    fn push_right(&mut self, node: Node) {
        match node {
            Node::Logic(long) if long.op == self.op => self.append(*long),
            Node::Binary(left, op, right)
                if op == self.op && 1 + depth_of(&left).max(depth_of(&right)) >= NESTED =>
            {
                self.push_right(*left);
                self.push_right(*right);
            }
            other => self.push(other),
        }
    }

    /// The terms of `other` after these, moving the shorter list.
    fn append(&mut self, mut other: Self) {
        self.depth = self.depth.max(other.depth);
        if self.items.len() < other.items.len() {
            while let Some(item) = self.items.pop_back() {
                other.items.push_front(item);
            }
            self.items = other.items;
        } else {
            self.items.append(&mut other.items);
        }
    }

    /// The same terms, each through `f`; `None` when it has no answer for one.
    pub(super) fn try_map(&self, f: impl Fn(&Node) -> Option<Node>) -> Option<Self> {
        Some(Self {
            op: self.op,
            items: self.items.iter().map(f).collect::<Option<_>>()?,
            depth: self.depth,
        })
    }
}

impl Node {
    /// `a AND b` or `a OR b`.
    pub(crate) fn joined(self, op: BinOp, other: Self) -> Self {
        if matches!(self, Self::TooDeep) || matches!(other, Self::TooDeep) {
            return Self::TooDeep;
        }
        let same = |node: &Self| matches!(node, Self::Logic(long) if long.op == op);
        if !same(&self) && !same(&other) {
            let mut budget = LONG;
            let deepest = depth(&self, &mut budget).max(depth(&other, &mut budget));
            if budget > 0 {
                return if deepest < DEEPEST {
                    Self::Binary(Box::new(self), op, Box::new(other))
                } else {
                    Self::TooDeep
                };
            }
        }
        let mut long = Logic::new(op);
        long.push_left(self);
        long.push_right(other);
        Self::long(long)
    }

    /// `NOT a` as a node.
    pub(super) fn not(self) -> Self {
        if matches!(self, Self::TooDeep) {
            return self;
        }
        let mut budget = LONG;
        let deepest = depth(&self, &mut budget);
        if budget > 0 {
            return if deepest < DEEPEST {
                Self::Not(Box::new(self))
            } else {
                Self::TooDeep
            };
        }
        let mut long = Logic::new(BinOp::And);
        long.push(Self::Not(Box::new(self)));
        Self::long(long)
    }

    fn long(long: Logic) -> Self {
        if long.depth > DEEPEST {
            Self::TooDeep
        } else {
            Self::Logic(Box::new(long))
        }
    }

    /// The levels of `AND`, `OR` and `NOT` in a condition.
    pub(crate) fn levels(&self) -> usize {
        depth_of(self)
    }

    /// Whether the node is an `op` of several conditions.
    pub(crate) fn is_logic(&self, op: BinOp) -> bool {
        match self {
            Self::Binary(_, own, _) => *own == op,
            Self::Logic(long) => long.op == op && long.items.len() > 1,
            _ => false,
        }
    }
}
