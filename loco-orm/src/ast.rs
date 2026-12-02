//! Loco's own query representation. `render` turns it into SQL; nothing here names
//! sea-query or sqlx (SPEC §1.3).

use crate::types::{Bind, LogicalType};

/// A binary operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    And,
    Or,
    Add,
    Sub,
    Mul,
    Div,
}

/// A SQL function Loco renders itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Count,
    CountDistinct,
    Sum,
    Avg,
    Min,
    Max,
    Coalesce,
    Lower,
    Upper,
    Length,
    Abs,
}

/// An expression node.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Column { table: &'static str, column: &'static str },
    Bind(Bind),
    Const(bool),
    Binary(Box<Node>, BinOp, Box<Node>),
    Not(Box<Node>),
    IsNull(Box<Node>),
    IsNotNull(Box<Node>),
    In { expr: Box<Node>, list: Vec<Node>, negated: bool },
    Between { expr: Box<Node>, low: Box<Node>, high: Box<Node> },
    Like { expr: Box<Node>, pattern: Box<Node>, negated: bool, case_insensitive: bool },
    StartsWith { expr: Box<Node>, literal: String },
    EndsWith { expr: Box<Node>, literal: String },
    Contains { expr: Box<Node>, literal: String },
    Func(Func, Vec<Node>),
    CountStar,
    Exists { query: Box<SelectAst>, negated: bool },
    /// `CAST(expr AS type)`; only the types `render` knows are cast.
    Cast(Box<Node>, LogicalType),
}

impl Node {
    /// `a AND b`, folding constants.
    pub fn and(self, other: Node) -> Node {
        match (self, other) {
            (Node::Const(true), b) => b,
            (a, Node::Const(true)) => a,
            (Node::Const(false), _) | (_, Node::Const(false)) => Node::Const(false),
            (a, b) => Node::Binary(Box::new(a), BinOp::And, Box::new(b)),
        }
    }

    /// `a OR b`, folding constants.
    pub fn or(self, other: Node) -> Node {
        match (self, other) {
            (Node::Const(false), b) => b,
            (a, Node::Const(false)) => a,
            (Node::Const(true), _) | (_, Node::Const(true)) => Node::Const(true),
            (a, b) => Node::Binary(Box::new(a), BinOp::Or, Box::new(b)),
        }
    }

    /// `NOT a`, folding constants.
    pub fn negate(self) -> Node {
        match self {
            Node::Const(b) => Node::Const(!b),
            other => Node::Not(Box::new(other)),
        }
    }

    /// A binary comparison or arithmetic node.
    pub fn binary(self, op: BinOp, other: Node) -> Node {
        Node::Binary(Box::new(self), op, Box::new(other))
    }

    /// A column reference.
    pub fn column(table: &'static str, column: &'static str) -> Node {
        Node::Column { table, column }
    }
}

/// NULL placement in an ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nulls {
    First,
    Last,
}

/// One `ORDER BY` term.
#[derive(Clone, Debug, PartialEq)]
pub struct OrderAst {
    pub expr: Node,
    pub desc: bool,
    pub nulls: Option<Nulls>,
}

/// One join.
#[derive(Clone, Debug, PartialEq)]
pub struct JoinAst {
    pub left: bool,
    pub table: &'static str,
    pub on: Node,
}

/// A `SELECT`.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectAst {
    pub table: &'static str,
    pub columns: Vec<Node>,
    pub joins: Vec<JoinAst>,
    pub filter: Option<Node>,
    pub group_by: Vec<Node>,
    pub having: Option<Node>,
    pub order: Vec<OrderAst>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
    pub distinct: bool,
}

impl SelectAst {
    /// `SELECT <columns> FROM <table>`.
    pub fn new(table: &'static str, columns: Vec<Node>) -> Self {
        Self {
            table,
            columns,
            joins: Vec::new(),
            filter: None,
            group_by: Vec::new(),
            having: None,
            order: Vec::new(),
            limit: None,
            offset: None,
            distinct: false,
        }
    }

    /// Add a condition with `AND`.
    pub fn and_filter(&mut self, node: Node) {
        self.filter = Some(match self.filter.take() {
            Some(existing) => existing.and(node),
            None => node,
        });
    }

    /// Add a `HAVING` condition with `AND`.
    pub fn and_having(&mut self, node: Node) {
        self.having = Some(match self.having.take() {
            Some(existing) => existing.and(node),
            None => node,
        });
    }

    /// True when the filter is the constant false: the statement can return nothing,
    /// so it is not sent.
    pub fn is_empty_set(&self) -> bool {
        matches!(self.filter, Some(Node::Const(false))) || self.limit == Some(0)
    }
}

/// `INSERT INTO table (columns) VALUES (values) RETURNING returning`.
#[derive(Clone, Debug, PartialEq)]
pub struct InsertAst {
    pub table: &'static str,
    pub columns: Vec<&'static str>,
    pub values: Vec<Bind>,
    pub returning: Vec<&'static str>,
}

/// `UPDATE table SET sets WHERE filter RETURNING returning`.
#[derive(Clone, Debug, PartialEq)]
pub struct UpdateAst {
    pub table: &'static str,
    pub sets: Vec<(&'static str, Node)>,
    pub filter: Option<Node>,
    pub returning: Vec<&'static str>,
}

/// `DELETE FROM table WHERE filter`.
#[derive(Clone, Debug, PartialEq)]
pub struct DeleteAst {
    pub table: &'static str,
    pub filter: Option<Node>,
}

/// Rendered SQL and its binds.
#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    pub sql: String,
    pub binds: Vec<Bind>,
}
