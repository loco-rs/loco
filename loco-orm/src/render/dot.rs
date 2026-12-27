//! Graphviz text of a statement's node tree (Rails `Arel::Visitors::Dot`).
//!
//! Every value becomes a node `<id> [label="<f0>Class|<f1>value"]` and every field of a node an
//! edge `<id> -> <id> [label="field"]`; all nodes are written first, then all edges. Rails numbers
//! nodes by Ruby object id, which is not stable, so the ids here are a counter. The class names
//! are the Arel classes the Loco node corresponds to.

use crate::ast::{
    BinOp, DeleteAst, FrameBound, Func, GroupingKind, InsertAst, Node, OrderAst, SelectAst,
    UpdateAst, WindowAst,
};
use crate::types::Bind;
use std::fmt::Write as _;

/// One node of the graph: its class, its leaf values and its named edges.
pub struct DotNode {
    class: String,
    fields: Vec<String>,
    edges: Vec<(String, Self)>,
}

impl DotNode {
    fn new(class: &str) -> Self {
        Self {
            class: class.to_owned(),
            fields: Vec::new(),
            edges: Vec::new(),
        }
    }

    fn edge(mut self, name: &str, child: Self) -> Self {
        self.edges.push((name.to_owned(), child));
        self
    }
}

fn leaf(class: &str, value: &str) -> DotNode {
    let mut n = DotNode::new(class);
    n.fields.push(value.to_owned());
    n
}

fn nil() -> DotNode {
    leaf("NilClass", "nil")
}

fn string(text: &str) -> DotNode {
    leaf("String", text)
}

fn array(items: Vec<DotNode>) -> DotNode {
    let mut n = DotNode::new("Array");
    for (i, item) in items.into_iter().enumerate() {
        n.edges.push((i.to_string(), item));
    }
    n
}

fn opt(node: Option<DotNode>) -> DotNode {
    node.unwrap_or_else(nil)
}

fn table(name: &str) -> DotNode {
    DotNode::new("Arel::Table").edge("name", string(name))
}

/// A table, or a `TableAlias` over it when it goes by another name.
fn source(name: &str, alias: Option<&str>) -> DotNode {
    match alias {
        Some(alias) => DotNode::new("Arel::Nodes::TableAlias")
            .edge("name", string(alias))
            .edge("relation", table(name)),
        None => table(name),
    }
}

fn attribute(table_name: &str, column: &str) -> DotNode {
    DotNode::new("Arel::Attributes::Attribute")
        .edge("relation", table(table_name))
        .edge("name", string(column))
}

fn bind_value(bind: &Bind) -> DotNode {
    match bind {
        Bind::Null(_) => nil(),
        Bind::Bool(true) => leaf("TrueClass", "true"),
        Bind::Bool(false) => leaf("FalseClass", "false"),
        Bind::I16(v) => leaf("Integer", &v.to_string()),
        Bind::I32(v) => leaf("Integer", &v.to_string()),
        Bind::I64(v) => leaf("Integer", &v.to_string()),
        Bind::F32(v) => leaf("Float", &v.to_string()),
        Bind::F64(v) => leaf("Float", &v.to_string()),
        Bind::Text(v) => string(v),
        other => leaf("Object", &format!("{other:?}")),
    }
}

fn bind_param(bind: &Bind) -> DotNode {
    DotNode::new("Arel::Nodes::BindParam").edge("value", bind_value(bind))
}

/// A limit or offset: Rails holds it as a bind of an `ActiveModel::Attribute::WithCastValue`.
fn cast_bind(n: u64) -> DotNode {
    DotNode::new("Arel::Nodes::BindParam").edge(
        "value",
        DotNode::new("ActiveModel::Attribute::WithCastValue")
            .edge("value_before_type_cast", leaf("Integer", &n.to_string())),
    )
}

fn binary(class: &str, left: DotNode, right: DotNode) -> DotNode {
    DotNode::new(class).edge("left", left).edge("right", right)
}

fn infix(op: &str, left: DotNode, right: DotNode) -> DotNode {
    DotNode::new("Arel::Nodes::InfixOperation")
        .edge("operator", string(op))
        .edge("left", left)
        .edge("right", right)
}

fn flatten<'a>(node: &'a Node, op: BinOp, out: &mut Vec<&'a Node>) {
    match node {
        Node::Binary(l, o, r) if *o == op => {
            flatten(l, op, out);
            flatten(r, op, out);
        }
        Node::Logic(long) if long.op == op => {
            long.items.iter().for_each(|n| flatten(n, op, out));
        }
        other => out.push(other),
    }
}

fn function(class: &str, args: &[Node], distinct: bool) -> DotNode {
    DotNode::new(class)
        .edge("expressions", array(args.iter().map(node).collect()))
        .edge(
            "distinct",
            leaf(
                if distinct { "TrueClass" } else { "FalseClass" },
                if distinct { "true" } else { "false" },
            ),
        )
}

fn func(f: Func, args: &[Node]) -> DotNode {
    let (class, distinct) = match f {
        Func::Count => ("Arel::Nodes::Count", false),
        Func::CountDistinct => ("Arel::Nodes::Count", true),
        Func::Sum => ("Arel::Nodes::Sum", false),
        Func::SumDistinct => ("Arel::Nodes::Sum", true),
        Func::Avg => ("Arel::Nodes::Avg", false),
        Func::AvgDistinct => ("Arel::Nodes::Avg", true),
        Func::Min => ("Arel::Nodes::Min", false),
        Func::MinDistinct => ("Arel::Nodes::Min", true),
        Func::Max => ("Arel::Nodes::Max", false),
        Func::MaxDistinct => ("Arel::Nodes::Max", true),
        _ => {
            return DotNode::new("Arel::Nodes::NamedFunction")
                .edge("name", string(&format!("{f:?}")))
                .edge("expressions", array(args.iter().map(node).collect()))
                .edge("distinct", leaf("FalseClass", "false"));
        }
    };
    function(class, args, distinct)
}

fn bound(b: FrameBound) -> DotNode {
    match b {
        FrameBound::CurrentRow => DotNode::new("Arel::Nodes::CurrentRow"),
        FrameBound::UnboundedPreceding => {
            DotNode::new("Arel::Nodes::Preceding").edge("expr", nil())
        }
        FrameBound::UnboundedFollowing => {
            DotNode::new("Arel::Nodes::Following").edge("expr", nil())
        }
        FrameBound::Preceding(n) => {
            DotNode::new("Arel::Nodes::Preceding").edge("expr", leaf("Integer", &n.to_string()))
        }
        FrameBound::Following(n) => {
            DotNode::new("Arel::Nodes::Following").edge("expr", leaf("Integer", &n.to_string()))
        }
    }
}

fn window(w: &WindowAst) -> DotNode {
    let framing = match &w.frame {
        Some((unit, start, end)) => {
            let class = match unit {
                crate::ast::FrameUnit::Rows => "Arel::Nodes::Rows",
                crate::ast::FrameUnit::Range => "Arel::Nodes::Range",
                crate::ast::FrameUnit::Groups => "Arel::Nodes::Groups",
            };
            let expr = match end {
                Some(e) => DotNode::new("Arel::Nodes::Between")
                    .edge("left", bound(*start))
                    .edge("right", bound(*e)),
                None => bound(*start),
            };
            DotNode::new(class).edge("expr", expr)
        }
        None => nil(),
    };
    DotNode::new("Arel::Nodes::Window")
        .edge("partitions", array(w.partition.iter().map(node).collect()))
        .edge("orders", array(w.order.iter().map(order).collect()))
        .edge("framing", framing)
}

fn order(o: &OrderAst) -> DotNode {
    let class = if o.desc {
        "Arel::Nodes::Descending"
    } else {
        "Arel::Nodes::Ascending"
    };
    DotNode::new(class).edge("expr", node(&o.expr))
}

/// The graph of an expression.
#[allow(clippy::too_many_lines)]
pub fn node(n: &Node) -> DotNode {
    match n {
        Node::Column { table, column } => attribute(table, column),
        Node::Bind(b) => bind_param(b),
        Node::Flat(e) | Node::Keyed(e, _) | Node::Cast(e, _) | Node::Collate(e, _) => node(e),
        Node::Const(b) => leaf(if *b { "TrueClass" } else { "FalseClass" }, &b.to_string()),
        Node::NoRows => DotNode::new("Arel::Nodes::Equality")
            .edge("left", leaf("Integer", "1"))
            .edge("right", leaf("Integer", "0")),
        Node::Fragment { text, .. } => leaf("Arel::Nodes::SqlLiteral", text),
        Node::Call(name, args) => DotNode::new("Arel::Nodes::NamedFunction")
            .edge("name", string(name))
            .edge("expressions", array(args.iter().map(node).collect()))
            .edge("distinct", leaf("FalseClass", "false")),
        Node::CountStar => function("Arel::Nodes::Count", &[], false),
        Node::Key(i) => leaf("Arel::Nodes::SqlLiteral", &format!("__k{i}")),
        Node::Aliased(e, name) => binary(
            "Arel::Nodes::As",
            node(e),
            leaf("Arel::Nodes::SqlLiteral", name),
        ),
        Node::AliasRef(name) => leaf("Arel::Nodes::SqlLiteral", name),
        Node::Star => leaf("Arel::Nodes::SqlLiteral", "*"),
        Node::TableStar(t, _) => leaf("Arel::Nodes::SqlLiteral", &format!("{t}.*")),
        Node::Binary(l, op, r) => binary_node(n, l, *op, r),
        Node::Logic(long) if long.items.len() == 1 => node(&long.items[0]),
        Node::Logic(long) => logic_node(n, long.op),
        Node::TooDeep => leaf("Arel::Nodes::SqlLiteral", ""),
        Node::Not(e) => match &**e {
            // `not_in` / `does_not_match`: Arel has a node of its own for each.
            Node::In {
                expr,
                list,
                negated: false,
            } => binary(
                "Arel::Nodes::NotIn",
                node(expr),
                array(list.iter().map(node).collect()),
            ),
            Node::Like {
                expr,
                pattern,
                negated: false,
                ..
            } => binary("Arel::Nodes::DoesNotMatch", node(expr), node(pattern)),
            other => DotNode::new("Arel::Nodes::Not").edge("expr", node(other)),
        },
        Node::BitNot(e) => DotNode::new("Arel::Nodes::UnaryOperation")
            .edge("operator", leaf("Symbol", "~"))
            .edge("expr", node(e)),
        Node::Prefix(op, e) => DotNode::new("Arel::Nodes::UnaryOperation")
            .edge("operator", string(op))
            .edge("expr", node(e)),
        Node::IsNull(e) => binary("Arel::Nodes::Equality", node(e), nil()),
        Node::IsNotNull(e) => binary("Arel::Nodes::NotEqual", node(e), nil()),
        Node::In {
            expr,
            list,
            negated,
        } => binary(
            if *negated {
                "Arel::Nodes::NotIn"
            } else {
                "Arel::Nodes::In"
            },
            node(expr),
            array(list.iter().map(node).collect()),
        ),
        Node::InQuery {
            expr,
            query,
            negated,
        } => binary(
            if *negated {
                "Arel::Nodes::NotIn"
            } else {
                "Arel::Nodes::In"
            },
            node(expr),
            select(query),
        ),
        Node::Between { expr, low, high } => binary(
            "Arel::Nodes::Between",
            node(expr),
            DotNode::new("Arel::Nodes::And")
                .edge("0", node(low))
                .edge("1", node(high)),
        ),
        Node::Like {
            expr,
            pattern,
            negated,
            ..
        } => binary(
            if *negated {
                "Arel::Nodes::DoesNotMatch"
            } else {
                "Arel::Nodes::Matches"
            },
            node(expr),
            node(pattern),
        ),
        Node::StartsWith { expr, literal }
        | Node::EndsWith { expr, literal }
        | Node::Contains { expr, literal } => {
            binary("Arel::Nodes::Matches", node(expr), string(literal))
        }
        Node::Regexp {
            expr,
            pattern,
            negated,
            case_insensitive,
        } => DotNode::new(if *negated {
            "Arel::Nodes::NotRegexp"
        } else {
            "Arel::Nodes::Regexp"
        })
        .edge("left", node(expr))
        .edge("right", node(pattern))
        .edge(
            "case_sensitive",
            if *case_insensitive {
                leaf("FalseClass", "false")
            } else {
                leaf("TrueClass", "true")
            },
        ),
        Node::Distinct {
            left,
            right,
            negated,
        } => binary(
            if *negated {
                "Arel::Nodes::IsNotDistinctFrom"
            } else {
                "Arel::Nodes::IsDistinctFrom"
            },
            node(left),
            node(right),
        ),
        Node::Exists { query, negated } => {
            let exists = DotNode::new("Arel::Nodes::Exists")
                .edge("expressions", select(query))
                .edge("distinct", leaf("FalseClass", "false"));
            if *negated {
                DotNode::new("Arel::Nodes::Not").edge("expr", exists)
            } else {
                exists
            }
        }
        Node::Case {
            operand,
            arms,
            otherwise,
        } => DotNode::new("Arel::Nodes::Case")
            .edge("case", opt(operand.as_deref().map(node)))
            .edge(
                "conditions",
                array(
                    arms.iter()
                        .map(|(c, v)| binary("Arel::Nodes::When", node(c), node(v)))
                        .collect(),
                ),
            )
            .edge(
                "default",
                opt(otherwise
                    .as_deref()
                    .map(|e| DotNode::new("Arel::Nodes::Else").edge("expr", node(e)))),
            ),
        Node::Func(f, args) => func(*f, args),
        Node::Over { func, window: w } => binary("Arel::Nodes::Over", node(func), window(w)),
        Node::Filter { aggregate, cond } => {
            binary("Arel::Nodes::Filter", node(aggregate), node(cond))
        }
        Node::Row(items) => DotNode::new("Arel::Nodes::Grouping")
            .edge("expr", array(items.iter().map(node).collect())),
        Node::Grouping(kind, items) => DotNode::new(match kind {
            GroupingKind::Cube => "Arel::Nodes::Cube",
            GroupingKind::Rollup => "Arel::Nodes::RollUp",
            GroupingKind::Sets => "Arel::Nodes::GroupingSet",
        })
        .edge("expr", array(items.iter().map(node).collect())),
        Node::Scalar(q) => DotNode::new("Arel::Nodes::Grouping").edge("expr", select(q)),
    }
}

/// The class of a comparison operator, if it is one.
const fn comparison_class(op: BinOp) -> Option<&'static str> {
    match op {
        BinOp::Eq => Some("Arel::Nodes::Equality"),
        BinOp::Ne => Some("Arel::Nodes::NotEqual"),
        BinOp::Gt => Some("Arel::Nodes::GreaterThan"),
        BinOp::Ge => Some("Arel::Nodes::GreaterThanOrEqual"),
        BinOp::Lt => Some("Arel::Nodes::LessThan"),
        BinOp::Le => Some("Arel::Nodes::LessThanOrEqual"),
        _ => None,
    }
}

/// The infix symbol of an arithmetic operator, if it is one.
const fn infix_symbol(op: BinOp) -> Option<&'static str> {
    match op {
        BinOp::Add => Some("+"),
        BinOp::Sub => Some("-"),
        BinOp::Mul => Some("*"),
        BinOp::Div => Some("/"),
        BinOp::Mod => Some("%"),
        BinOp::Concat => Some("||"),
        BinOp::Pg(op) | BinOp::Named(op) => Some(op),
        _ => bit_symbol(op),
    }
}

/// The infix symbol of a bit, array or JSON operator, if it is one.
const fn bit_symbol(op: BinOp) -> Option<&'static str> {
    match op {
        BinOp::BitAnd => Some("&"),
        BinOp::BitOr => Some("|"),
        BinOp::BitXor => Some("^"),
        BinOp::ShiftLeft => Some("<<"),
        BinOp::ShiftRight => Some(">>"),
        BinOp::ArrayContains | BinOp::JsonContains => Some("@>"),
        BinOp::ArrayOverlaps => Some("&&"),
        BinOp::AnyOf => Some("= ANY"),
        BinOp::AllOf => Some("= ALL"),
        _ => None,
    }
}

/// The graph of a binary node `n` (`l op r`).
/// The text of a graph over `conditions`. The graph is made and written with a call per level, so
/// conditions nested deep get a thread with the room for it.
pub fn text<'n>(
    conditions: impl IntoIterator<Item = &'n Node>,
    graph: impl Fn() -> DotNode + Sync,
) -> String {
    const LEVEL: usize = 16 * 1024;
    let levels = conditions.into_iter().map(Node::levels).max().unwrap_or(0);
    if levels <= 32 {
        return write(&graph());
    }
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size((levels + 64) * LEVEL)
            .spawn_scoped(scope, || write(&graph()))
            .ok()
            .and_then(|thread| thread.join().ok())
    })
    // No thread to be had: the graph is only for reading.
    .unwrap_or_default()
}

fn logic_node(n: &Node, op: BinOp) -> DotNode {
    let mut items = Vec::new();
    flatten(n, op, &mut items);
    let class = if op == BinOp::And {
        "Arel::Nodes::And"
    } else {
        "Arel::Nodes::Or"
    };
    let mut d = DotNode::new(class);
    for (i, item) in items.into_iter().enumerate() {
        d.edges.push((i.to_string(), node(item)));
    }
    d
}

fn binary_node(n: &Node, l: &Node, op: BinOp, r: &Node) -> DotNode {
    if matches!(op, BinOp::And | BinOp::Or) {
        return logic_node(n, op);
    }
    if let Some(class) = comparison_class(op) {
        return binary(class, node(l), node(r));
    }
    infix(infix_symbol(op).unwrap_or(""), node(l), node(r))
}

/// The graph of a `SELECT`: a `SelectStatement` over one `SelectCore`.
pub fn select(ast: &SelectAst) -> DotNode {
    let from = DotNode::new("Arel::Nodes::JoinSource")
        .edge("left", source(ast.table, ast.alias))
        .edge(
            "right",
            array(
                ast.joins
                    .iter()
                    .map(|j| {
                        DotNode::new(if j.left {
                            "Arel::Nodes::OuterJoin"
                        } else {
                            "Arel::Nodes::InnerJoin"
                        })
                        .edge("left", source(j.table, j.alias))
                        .edge(
                            "right",
                            DotNode::new("Arel::Nodes::On").edge("expr", node(&j.on)),
                        )
                    })
                    .collect(),
            ),
        );
    let mut wheres = Vec::new();
    if let Some(f) = &ast.filter {
        wheres.push(node(f));
    }
    let core = DotNode::new("Arel::Nodes::SelectCore")
        .edge("source", from)
        .edge("projections", array(ast.columns.iter().map(node).collect()))
        .edge("wheres", array(wheres))
        .edge(
            "windows",
            array(
                ast.windows
                    .iter()
                    .map(|(name, w)| {
                        DotNode::new("Arel::Nodes::NamedWindow")
                            .edge("name", string(name))
                            .edge("window", window(w))
                    })
                    .collect(),
            ),
        )
        .edge(
            "groups",
            array(
                ast.group_by
                    .iter()
                    .map(|by| DotNode::new("Arel::Nodes::Group").edge("expr", node(by)))
                    .collect(),
            ),
        )
        .edge("comment", nil())
        .edge("havings", array(ast.having.iter().map(node).collect()))
        .edge(
            "set_quantifier",
            if ast.distinct {
                DotNode::new("Arel::Nodes::Distinct")
            } else {
                nil()
            },
        )
        .edge("optimizer_hints", nil());
    let with = if ast.ctes.is_empty() {
        nil()
    } else {
        let mut w = DotNode::new("Arel::Nodes::With");
        for (i, cte) in ast.ctes.iter().enumerate() {
            w.edges.push((
                i.to_string(),
                DotNode::new("Arel::Nodes::Cte")
                    .edge("name", string(cte.name))
                    .edge("relation", select(&cte.query)),
            ));
        }
        w
    };
    DotNode::new("Arel::Nodes::SelectStatement")
        .edge("cores", array(vec![core]))
        .edge(
            "limit",
            opt(ast
                .limit
                .map(|n| DotNode::new("Arel::Nodes::Limit").edge("expr", cast_bind(n)))),
        )
        .edge("orders", array(ast.order.iter().map(order).collect()))
        .edge(
            "offset",
            opt(ast
                .offset
                .map(|n| DotNode::new("Arel::Nodes::Offset").edge("expr", cast_bind(n)))),
        )
        .edge(
            "lock",
            if ast.lock.is_some() {
                DotNode::new("Arel::Nodes::Lock")
            } else {
                nil()
            },
        )
        .edge("with", with)
}

/// The graph of an `INSERT`.
pub fn insert(ast: &InsertAst) -> DotNode {
    DotNode::new("Arel::Nodes::InsertStatement")
        .edge("relation", table(ast.table))
        .edge(
            "columns",
            array(
                ast.columns
                    .iter()
                    .map(|c| attribute(ast.table, c))
                    .collect(),
            ),
        )
        .edge(
            "values",
            if ast.rows.is_empty() {
                nil()
            } else {
                DotNode::new("Arel::Nodes::ValuesList").edge(
                    "rows",
                    array(
                        ast.rows
                            .iter()
                            .map(|r| array(r.iter().map(bind_param).collect()))
                            .collect(),
                    ),
                )
            },
        )
        .edge("select", nil())
}

/// The graph of an `UPDATE`.
pub fn update(ast: &UpdateAst) -> DotNode {
    DotNode::new("Arel::Nodes::UpdateStatement")
        .edge("relation", table(ast.table))
        .edge("wheres", array(ast.filter.iter().map(node).collect()))
        .edge(
            "values",
            array(
                ast.sets
                    .iter()
                    .map(|(c, v)| {
                        binary(
                            "Arel::Nodes::Assignment",
                            DotNode::new("Arel::Nodes::UnqualifiedColumn")
                                .edge("expr", attribute(ast.table, c)),
                            node(v),
                        )
                    })
                    .collect(),
            ),
        )
        .edge("orders", array(Vec::new()))
        .edge("limit", nil())
        .edge("offset", nil())
        .edge("key", nil())
}

/// The graph of a `DELETE`.
pub fn delete(ast: &DeleteAst) -> DotNode {
    DotNode::new("Arel::Nodes::DeleteStatement")
        .edge("relation", table(ast.table))
        .edge("wheres", array(ast.filter.iter().map(node).collect()))
        .edge("orders", array(Vec::new()))
        .edge("limit", nil())
        .edge("offset", nil())
        .edge("key", nil())
}

fn escape(text: &str) -> String {
    text.replace('"', "\\\"")
}

fn emit(n: &DotNode, next: &mut usize, nodes: &mut String, edges: &mut String) -> usize {
    *next += 1;
    let id = *next;
    let mut label = format!("<f0>{}", escape(&n.class));
    for (i, field) in n.fields.iter().enumerate() {
        let _ = write!(label, "|<f{}>{}", i + 1, escape(field));
    }
    let _ = writeln!(nodes, "{id} [label=\"{label}\"];");
    for (name, child) in &n.edges {
        let child_id = emit(child, next, nodes, edges);
        let _ = writeln!(edges, "{id} -> {child_id} [label=\"{}\"];", escape(name));
    }
    id
}

/// The Graphviz text of a graph.
fn write(root: &DotNode) -> String {
    let mut nodes = String::new();
    let mut edges = String::new();
    let mut next = 0;
    emit(root, &mut next, &mut nodes, &mut edges);
    format!("digraph \"Arel\" {{\nnode [width=0.375,height=0.25,shape=record];\n{nodes}{edges}}}")
}
