//! S2 tests: the `prec` table against what the writer writes, and the seeded snapshot tests of
//! `expr` (through `DELETE .. WHERE <e>`), INSERT and UPDATE. They were differential tests against
//! sea-query until D142 S7; see `snap.rs`.

use super::*;
use crate::ast::{ConflictAction, ConflictAst, DeleteAst, InsertAst, OrderAst, UpdateAst};
use crate::render::dialect::{Postgres, Sqlite};
use crate::render::dml;
use crate::render::snap::Snap;
use crate::types::Element;

// ---- a small seeded generator ------------------------------------------------------

pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub(crate) fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    pub(crate) fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

pub(crate) const TABLES: [&str; 6] = ["posts", "users", "s.t", "a.b.c", "we\"ird", "t"];
pub(crate) const COLUMNS: [&str; 4] = ["id", "title", "c\"d", "n"];
const LITERALS: [&str; 5] = ["", "a", "it's", "50%_", "ü🦀"];

fn bind(rng: &mut Rng) -> Bind {
    let element = rng.pick(&[
        Element::Bool,
        Element::SmallInt,
        Element::Integer,
        Element::BigInt,
        Element::Double,
        Element::Text,
        Element::Uuid,
    ]);
    match rng.below(25) {
        0 => Bind::Null(LogicalType::Text),
        1 => Bind::Null(LogicalType::Integer),
        2 => Bind::Null(LogicalType::Array(element)),
        3 => Bind::Bool(rng.chance(50)),
        4 => Bind::I16(rng.next() as i16),
        5 => Bind::I32(rng.next() as i32),
        6 | 7 => Bind::I64(rng.next() as i64),
        8 => Bind::F32(if rng.chance(20) { f32::NAN } else { 1.5 }),
        9 => Bind::F64(if rng.chance(20) { f64::NAN } else { -2.25 }),
        10 | 11 => Bind::Text(rng.pick(&LITERALS).to_string()),
        12 => Bind::Bytes(vec![1, 2, 3]),
        13 => Bind::Uuid(uuid::Uuid::from_u128(u128::from(rng.next()))),
        14 => Bind::Json(serde_json::json!({"a": [1, 2]})),
        15 => Bind::Date(chrono::NaiveDate::from_ymd_opt(2020, 2, 29).unwrap_or_default()),
        16 => Bind::Decimal(rust_decimal::Decimal::new(rng.next() as i64 % 100_000, 2)),
        17 => Bind::Unencodable("nope".to_string()),
        18 => Bind::Array(Element::Integer, vec![Bind::I32(1), Bind::I32(2)]),
        19 => Bind::Array(
            Element::Text,
            vec![Bind::Text("a\"b\\c".into()), Bind::Text("d".into())],
        ),
        20 => Bind::Array(element, vec![Bind::Bytes(vec![1])]), // not an element: an error
        21 => Bind::Timestamp(
            chrono::DateTime::from_timestamp(rng.below(2_000_000_000) as i64, 0)
                .unwrap_or_default(),
        ),
        22 => Bind::NaiveDateTime(
            chrono::DateTime::from_timestamp(rng.below(2_000_000_000) as i64, 5)
                .unwrap_or_default()
                .naive_utc(),
        ),
        23 => Bind::Time(
            chrono::NaiveTime::from_hms_opt(rng.below(24) as u32, 5, 6).unwrap_or_default(),
        ),
        _ => Bind::Array(Element::Bool, vec![]),
    }
}

fn leaf(rng: &mut Rng) -> Node {
    match rng.below(10) {
        0..=3 => Node::Column {
            table: rng.pick(&TABLES),
            column: rng.pick(&COLUMNS),
        },
        4..=6 => Node::Bind(bind(rng)),
        7 => Node::Const(rng.chance(50)),
        8 => match rng.below(4) {
            0 => Node::CountStar,
            1 => Node::Star,
            2 => Node::AliasRef(rng.pick(&["total", "we\"ird"])),
            _ => Node::Key(rng.below(120)),
        },
        _ => Node::Bind(Bind::I64(rng.below(10) as i64)),
    }
}

fn boxed(rng: &mut Rng, depth: usize) -> Box<Node> {
    Box::new(node(rng, depth))
}

pub(crate) fn nodes(rng: &mut Rng, depth: usize, max: usize) -> Vec<Node> {
    (0..rng.below(max + 1)).map(|_| node(rng, depth)).collect()
}

const OPS: [BinOp; 22] = [
    BinOp::Eq,
    BinOp::Ne,
    BinOp::Gt,
    BinOp::Ge,
    BinOp::Lt,
    BinOp::Le,
    BinOp::And,
    BinOp::Or,
    BinOp::Add,
    BinOp::Sub,
    BinOp::Mul,
    BinOp::Div,
    BinOp::Concat,
    BinOp::BitAnd,
    BinOp::BitOr,
    BinOp::BitXor,
    BinOp::ShiftLeft,
    BinOp::ShiftRight,
    BinOp::ArrayContains,
    BinOp::ArrayOverlaps,
    BinOp::AnyOf,
    BinOp::JsonContains,
];

const FUNCS: [Func; 19] = [
    Func::Count,
    Func::CountDistinct,
    Func::Sum,
    Func::SumDistinct,
    Func::Avg,
    Func::AvgDistinct,
    Func::Min,
    Func::Max,
    Func::Coalesce,
    Func::Lower,
    Func::Upper,
    Func::Length,
    Func::Abs,
    Func::Round,
    Func::RowNumber,
    Func::Rank,
    Func::DenseRank,
    Func::Lag,
    Func::Lead,
];

fn bound(rng: &mut Rng) -> FrameBound {
    match rng.below(5) {
        0 => FrameBound::UnboundedPreceding,
        1 => FrameBound::Preceding(rng.below(4) as u32),
        2 => FrameBound::CurrentRow,
        3 => FrameBound::Following(rng.below(4) as u32),
        _ => FrameBound::UnboundedFollowing,
    }
}

fn window(rng: &mut Rng, depth: usize) -> WindowAst {
    WindowAst {
        partition: nodes(rng, depth, 2),
        order: (0..rng.below(3))
            .map(|_| OrderAst {
                expr: node(rng, depth),
                desc: rng.chance(50),
                nulls: match rng.below(3) {
                    0 => None,
                    1 => Some(Nulls::First),
                    _ => Some(Nulls::Last),
                },
            })
            .collect(),
        frame: rng.chance(40).then(|| {
            (
                rng.pick(&[FrameUnit::Rows, FrameUnit::Range, FrameUnit::Groups]),
                bound(rng),
                rng.chance(80).then(|| bound(rng)),
            )
        }),
        named: None,
    }
}

/// A random tree, every ported arm reachable, `depth` levels at most.
pub(crate) fn node(rng: &mut Rng, depth: usize) -> Node {
    if depth == 0 || rng.chance(15) {
        return leaf(rng);
    }
    let d = depth - 1;
    match rng.below(26) {
        0..=5 => Node::Binary(boxed(rng, d), rng.pick(&OPS), boxed(rng, d)),
        6 => Node::Not(boxed(rng, d)),
        7 => Node::BitNot(boxed(rng, d)),
        8 => Node::IsNull(boxed(rng, d)),
        9 => Node::IsNotNull(boxed(rng, d)),
        10 => Node::In {
            expr: boxed(rng, d),
            list: nodes(rng, d, 3),
            negated: rng.chance(50),
        },
        11 => Node::Between {
            expr: boxed(rng, d),
            low: boxed(rng, d),
            high: boxed(rng, d),
        },
        12 | 13 => Node::Like {
            expr: boxed(rng, d),
            pattern: boxed(rng, d),
            negated: rng.chance(50),
            case_insensitive: rng.chance(50),
            escape: rng.chance(40).then(|| rng.pick(&['\\', '!', '"'])),
        },
        14 => Node::Contains {
            expr: boxed(rng, d),
            literal: rng.pick(&LITERALS).to_string(),
        },
        15 => Node::StartsWith {
            expr: boxed(rng, d),
            literal: rng.pick(&LITERALS).to_string(),
        },
        16 => Node::EndsWith {
            expr: boxed(rng, d),
            literal: rng.pick(&LITERALS).to_string(),
        },
        17 => Node::Distinct {
            left: boxed(rng, d),
            right: boxed(rng, d),
            negated: rng.chance(50),
        },
        18 => Node::Case {
            operand: rng.chance(50).then(|| boxed(rng, d)),
            arms: (0..1 + rng.below(2))
                .map(|_| (node(rng, d), node(rng, d)))
                .collect(),
            otherwise: rng.chance(50).then(|| boxed(rng, d)),
        },
        19 | 20 => Node::Func(rng.pick(&FUNCS), nodes(rng, d, 3)),
        21 => Node::Over {
            func: boxed(rng, d),
            window: Box::new(window(rng, d)),
        },
        22 => Node::Filter {
            aggregate: boxed(rng, d),
            cond: boxed(rng, d),
        },
        23 => Node::Keyed(boxed(rng, d), rng.below(5)),
        24 => Node::Aliased(boxed(rng, d), "al"),
        _ => Node::Cast(
            boxed(rng, d),
            rng.pick(&[
                LogicalType::BigInt,
                LogicalType::Integer,
                LogicalType::Double,
                LogicalType::Text,
                LogicalType::Json,
            ]),
        ),
    }
}

// ---- comparison --------------------------------------------------------------------

fn delete_of(table: &'static str, filter: Node) -> DeleteAst {
    DeleteAst {
        table,
        filter: Some(filter),
    }
}

fn render_ours(ast: &DeleteAst, dialect: Dialect) -> Result<crate::ast::Statement> {
    dml::delete(ast, dialect)
}

#[test]
fn twenty_thousand_seeded_trees_snapshot() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut snap = Snap::new("expr_delete_trees");
    let (mut rendered, mut errors) = (0usize, 0usize);
    for i in 0..20_000 {
        let tree = node(&mut rng, 5);
        let ast = delete_of(rng.pick(&TABLES), tree);
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            let result = render_ours(&ast, dialect);
            match result {
                Ok(_) => rendered += 1,
                Err(_) => errors += 1,
            }
            snap.statement(i, dialect, &result);
        }
    }
    // The generator must reach both outcomes in volume, or the test proves little.
    assert!(rendered > 10_000, "only {rendered} trees rendered");
    assert!(errors > 1_000, "only {errors} trees errored");
    snap.finish(DIGEST_DELETE);
}

#[test]
fn update_sets_and_returning_snapshot() {
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    let mut snap = Snap::new("expr_update");
    for i in 0..2_000 {
        let ast = UpdateAst {
            table: rng.pick(&TABLES),
            sets: (0..rng.below(4))
                .map(|_| (rng.pick(&COLUMNS), node(&mut rng, 3)))
                .collect(),
            filter: rng.chance(70).then(|| node(&mut rng, 3)),
            returning: (0..rng.below(3)).map(|_| rng.pick(&COLUMNS)).collect(),
        };
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            snap.statement(i, dialect, &dml::update(&ast, dialect));
        }
    }
    snap.finish(DIGEST_UPDATE);
}

// Transcript digests (`snap.rs`). Pinned from the writer after it matched sea-query on these
// seeds (D142 S2-S6, 20,000 trees; the strict-fallback verify before S7).
const DIGEST_DELETE: u64 = 0x4f83485e13ffa15b;
const DIGEST_UPDATE: u64 = 0xf8bf95938bb4bea6;
const DIGEST_INSERT: u64 = 0x4fcb88bef66f2b96;
const DIGEST_INSERT_SELECT: u64 = 0x80b09fa5cf871f9e;

// ---- the prec table ----------------------------------------------------------------

fn col(column: &'static str) -> Node {
    Node::Column { table: "t", column }
}

/// One node of every ported arm and flag combination whose class differs.
fn one_of_each() -> Vec<Node> {
    let b = |n: Node| Box::new(n);
    let text = || Node::Bind(Bind::Text("x".into()));
    let mut out = vec![
        col("a"),
        Node::Bind(Bind::I64(1)),
        Node::Bind(Bind::Array(Element::Integer, vec![Bind::I32(1)])),
        Node::Bind(Bind::Null(LogicalType::Text)),
        Node::Const(true),
        Node::BitNot(b(col("a"))),
        Node::Not(b(col("a"))),
        Node::IsNull(b(col("a"))),
        Node::IsNotNull(b(col("a"))),
        Node::Between {
            expr: b(col("a")),
            low: b(col("b")),
            high: b(col("c")),
        },
        Node::CountStar,
        Node::Star,
        Node::AliasRef("n"),
        Node::Key(3),
        Node::Keyed(b(Node::Binary(b(col("a")), BinOp::Add, b(col("b")))), 1),
        Node::Aliased(b(Node::Not(b(col("a")))), "al"),
        Node::Cast(b(col("a")), LogicalType::Text),
        Node::Over {
            func: b(Node::Func(Func::RowNumber, vec![])),
            window: Box::default(),
        },
        Node::Filter {
            aggregate: b(Node::CountStar),
            cond: b(col("a")),
        },
    ];
    for op in OPS {
        out.push(Node::Binary(b(col("a")), op, b(col("b"))));
    }
    for negated in [false, true] {
        out.push(Node::In {
            expr: b(col("a")),
            list: vec![],
            negated,
        });
        out.push(Node::In {
            expr: b(col("a")),
            list: vec![col("b")],
            negated,
        });
        out.push(Node::Distinct {
            left: b(col("a")),
            right: b(col("b")),
            negated,
        });
        for ci in [false, true] {
            for escape in [None, Some('!')] {
                out.push(Node::Like {
                    expr: b(col("a")),
                    pattern: b(text()),
                    negated,
                    case_insensitive: ci,
                    escape,
                });
            }
        }
    }
    for literal in ["", "x"] {
        out.push(Node::Contains {
            expr: b(col("a")),
            literal: literal.into(),
        });
        out.push(Node::StartsWith {
            expr: b(col("a")),
            literal: literal.into(),
        });
        out.push(Node::EndsWith {
            expr: b(col("a")),
            literal: literal.into(),
        });
    }
    for operand in [false, true] {
        out.push(Node::Case {
            operand: operand.then(|| b(col("a"))),
            arms: vec![(col("b"), col("c"))],
            otherwise: None,
        });
    }
    for func in FUNCS {
        out.push(Node::Func(func, vec![col("a")]));
    }
    out
}

/// The text of `DELETE .. WHERE <filter>` after the table, placeholders blanked to `@`
/// (they renumber under an operator; the differential covers numbering).
fn where_of(dialect: Dialect, filter: Node) -> Option<String> {
    let lone_or = matches!(&filter, Node::Binary(_, BinOp::Or, _));
    let ast = delete_of("t", filter);
    let sql = dml::delete(&ast, dialect).ok()?.sql;
    let sql = sql.strip_prefix("DELETE FROM \"t\" WHERE ")?;
    // A whole condition that is one `OR` is grouped by the writer (Arel's `Grouping`): the table pins
    // the operands, so take that outer pair off.
    let sql = if lone_or {
        sql.strip_prefix('(')?.strip_suffix(')').unwrap_or(sql)
    } else {
        sql
    };
    let mut out = String::new();
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' {
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
            out.push('@');
        } else if c == '?' {
            out.push('@');
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// An outer expression around `node`: how to put it on a side, and which `Op` it is.
struct Outer {
    op: Op,
    left: Option<fn(Node) -> Node>,
    right: Option<fn(Node) -> Node>,
    operand: Option<fn(Node) -> Node>,
}

fn z() -> Box<Node> {
    Box::new(col("z"))
}

fn outers() -> Vec<Outer> {
    let mut out = Vec::new();
    macro_rules! bin {
        ($op:ident, $b:ident) => {
            out.push(Outer {
                op: bin_op(BinOp::$b),
                left: Some(|n| Node::Binary(Box::new(n), BinOp::$b, z())),
                right: Some(|n| Node::Binary(z(), BinOp::$b, Box::new(n))),
                operand: None,
            });
        };
    }
    bin!(eq, Eq);
    bin!(ne, Ne);
    bin!(gt, Gt);
    bin!(ge, Ge);
    bin!(lt, Lt);
    bin!(le, Le);
    bin!(and, And);
    bin!(or, Or);
    bin!(add, Add);
    bin!(sub, Sub);
    bin!(mul, Mul);
    bin!(div, Div);
    bin!(concat, Concat);
    bin!(band, BitAnd);
    bin!(bor, BitOr);
    bin!(shl, ShiftLeft);
    bin!(shr, ShiftRight);
    type Wrap = fn(Node) -> Node;
    let like = |negated| -> (Wrap, Wrap) {
        if negated {
            (
                |n| Node::Like {
                    expr: Box::new(n),
                    pattern: z(),
                    negated: true,
                    case_insensitive: false,
                    escape: None,
                },
                |n| Node::Like {
                    expr: z(),
                    pattern: Box::new(n),
                    negated: true,
                    case_insensitive: false,
                    escape: None,
                },
            )
        } else {
            (
                |n| Node::Like {
                    expr: Box::new(n),
                    pattern: z(),
                    negated: false,
                    case_insensitive: false,
                    escape: None,
                },
                |n| Node::Like {
                    expr: z(),
                    pattern: Box::new(n),
                    negated: false,
                    case_insensitive: false,
                    escape: None,
                },
            )
        }
    };
    for (negated, op) in [(false, Op::Like), (true, Op::NotLike)] {
        let (l, r) = like(negated);
        out.push(Outer {
            op,
            left: Some(l),
            right: Some(r),
            operand: None,
        });
    }
    // `IN` lists are written inside a tuple, so only the operand side is an `IN` operand.
    out.push(Outer {
        op: Op::In,
        left: Some(|n| Node::In {
            expr: Box::new(n),
            list: vec![col("z")],
            negated: false,
        }),
        right: None,
        operand: None,
    });
    out.push(Outer {
        op: Op::NotIn,
        left: Some(|n| Node::In {
            expr: Box::new(n),
            list: vec![col("z")],
            negated: true,
        }),
        right: None,
        operand: None,
    });
    out.push(Outer {
        op: Op::Is,
        left: Some(|n| Node::IsNull(Box::new(n))),
        right: None,
        operand: None,
    });
    out.push(Outer {
        op: Op::IsNot,
        left: Some(|n| Node::IsNotNull(Box::new(n))),
        right: None,
        operand: None,
    });
    out.push(Outer {
        op: Op::Not,
        left: None,
        right: None,
        operand: Some(|n| Node::Not(Box::new(n))),
    });
    out
}

/// Pins `prec` independently of the suite: for every node and every outer operator, the
/// text the writer writes wraps the node exactly when `needs_parens(prec(node), ..)` says so.
#[test]
fn prec_table_matches_written_parenthesisation() {
    let mut checked = 0;
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        for node in one_of_each() {
            // Rendered alone: skip what the dialect rejects.
            let Some(alone) = where_of(dialect, node.clone()) else {
                continue;
            };
            let class = match dialect {
                Dialect::Sqlite => prec::<Sqlite>(&node),
                Dialect::Postgres => prec::<Postgres>(&node),
            };
            let wrapped = format!("({alone})");
            // An integer operand of arithmetic is written into the SQL, not bound (D2510).
            let int_bind = matches!(
                &node,
                Node::Bind(Bind::I16(_) | Bind::I32(_) | Bind::I64(_))
            );
            for outer in outers() {
                if int_bind
                    && matches!(outer.op, Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Mod)
                {
                    continue;
                }
                let sides = [
                    (Side::Left, outer.left, true),
                    (Side::Right, outer.right, false),
                    (Side::Operand, outer.operand, false),
                ];
                for (side, make, at_start) in sides {
                    let Some(make) = make else { continue };
                    let Some(got) = where_of(dialect, make(node.clone())) else {
                        continue;
                    };
                    let (has, bare) = if side == Side::Left {
                        (got.starts_with(&wrapped), got.starts_with(&alone))
                    } else if side == Side::Operand {
                        (
                            got.starts_with(&format!("NOT {wrapped}")),
                            got.starts_with(&format!("NOT {alone}")),
                        )
                    } else {
                        (
                            got.contains(&format!(" {wrapped}")),
                            got.contains(&format!(" {alone}")),
                        )
                    };
                    let _ = at_start;
                    let expect = needs_parens(class, outer.op, side);
                    assert!(
                        (has || bare) && has == expect,
                        "{dialect:?} {node:?} {:?} {side:?}: written `{got}`, class {class:?}, expected parens {expect}",
                        outer.op
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 2_000, "only {checked} cases checked");
}

#[test]
fn needs_parens_pins_the_written_rules() {
    use Prec::*;
    // Atoms never; Custom and Unary always.
    assert!(!needs_parens(Atom, Op::Add, Side::Left));
    assert!(needs_parens(Custom, Op::Add, Side::Left));
    assert!(needs_parens(Unary, Op::And, Side::Right));
    // Arithmetic under a comparison or a logical: dropped; under bit ops: kept.
    assert!(!needs_parens(Binary(Op::Add), Op::Eq, Side::Left));
    assert!(needs_parens(Binary(Op::Add), Op::BitAnd, Side::Left));
    // Comparison under AND: dropped; under `+`: kept.
    assert!(!needs_parens(Binary(Op::Eq), Op::And, Side::Right));
    assert!(needs_parens(Binary(Op::Eq), Op::Add, Side::Right));
    // Left-associative chains drop on the left only.
    assert!(!needs_parens(Binary(Op::Sub), Op::Sub, Side::Left));
    assert!(needs_parens(Binary(Op::Sub), Op::Sub, Side::Right));
    assert!(needs_parens(Binary(Op::BitOr), Op::BitOr, Side::Left));
    assert!(!needs_parens(Binary(Op::And), Op::And, Side::Left));
    // OR under AND is kept (not a comparison class): the SQL needs it.
    assert!(needs_parens(Binary(Op::Or), Op::And, Side::Left));
    // `IS` under AND is dropped; under `=` kept.
    assert!(!needs_parens(Binary(Op::Is), Op::And, Side::Left));
    assert!(needs_parens(Binary(Op::Is), Op::Eq, Side::Left));
    // The ESCAPE pair under LIKE.
    assert!(!needs_parens(Binary(Op::Escape), Op::Like, Side::Right));
    assert!(needs_parens(Binary(Op::Escape), Op::Eq, Side::Right));
    // NOT: Q5, same test.
    assert!(!needs_parens(Binary(Op::Eq), Op::Not, Side::Operand));
    assert!(needs_parens(Binary(Op::BitAnd), Op::Not, Side::Operand));
}

// ---- INSERT (S5) -------------------------------------------------------------------

fn conflict(rng: &mut Rng) -> ConflictAst {
    let target: Vec<&'static str> = (0..rng.below(3)).map(|_| rng.pick(&COLUMNS)).collect();
    let action = if rng.chance(50) {
        ConflictAction::Nothing
    } else {
        ConflictAction::Update {
            sets: (0..rng.below(4))
                .map(|_| (rng.pick(&COLUMNS), node(rng, 3)))
                .collect(),
            filter: rng.chance(40).then(|| node(rng, 3)),
        }
    };
    ConflictAst {
        target_where: rng.chance(35).then(|| node(rng, 3)),
        target_exprs: nodes(rng, 2, 2),
        target,
        action,
    }
}

fn insert_ast(rng: &mut Rng) -> InsertAst {
    let columns: Vec<&'static str> = (0..rng.below(5)).map(|_| rng.pick(&COLUMNS)).collect();
    let rows = (0..rng.below(5))
        .map(|_| {
            // Mostly the right arity; sometimes not (an error both writers must agree on).
            let width = if rng.chance(92) {
                columns.len()
            } else {
                rng.below(6)
            };
            (0..width).map(|_| bind(rng)).collect()
        })
        .collect();
    InsertAst {
        table: rng.pick(&TABLES),
        columns,
        rows,
        conflict: rng.chance(60).then(|| conflict(rng)),
        returning: (0..rng.below(3)).map(|_| rng.pick(&COLUMNS)).collect(),
        returning_exprs: nodes(rng, 2, 2),
    }
}

#[test]
fn insert_shapes_snapshot() {
    let mut rng = Rng(0x51D3_7A11_C0FF_EE01);
    let mut snap = Snap::new("expr_insert");
    let (mut rendered, mut errors, mut upserts, mut multi, mut empty) = (0, 0, 0, 0, 0);
    for i in 0..20_000 {
        let ast = insert_ast(&mut rng);
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            let result = dml::insert(&ast, dialect);
            if result.is_ok() {
                rendered += 1;
                upserts += usize::from(ast.conflict.is_some());
                multi += usize::from(ast.rows.len() > 1 && !ast.columns.is_empty());
                empty += usize::from(ast.columns.is_empty());
            } else {
                errors += 1;
            }
            snap.statement(i, dialect, &result);
        }
    }
    assert!(
        rendered > 10_000 && errors > 1_000,
        "{rendered} ok, {errors} errors"
    );
    assert!(upserts > 3_000 && multi > 3_000 && empty > 1_000);
    snap.finish(DIGEST_INSERT);
}

#[test]
fn insert_quirks_are_pinned() {
    let nothing = InsertAst {
        table: "posts",
        columns: vec!["title"],
        rows: vec![vec![Bind::Text("a".into())], vec![Bind::Text("b".into())]],
        conflict: Some(ConflictAst::ignore()),
        returning: vec!["id"],
        returning_exprs: vec![],
    };
    let sql = |ast: &InsertAst, d| dml::insert(ast, d).ok().unwrap().sql;
    // Q1: two spaces when there is no target.
    assert_eq!(
        sql(&nothing, Dialect::Postgres),
        r#"INSERT INTO "posts" ("title") VALUES ($1), ($2) ON CONFLICT  DO NOTHING RETURNING "id""#
    );
    let mut targeted = nothing.clone();
    targeted.conflict.as_mut().unwrap().target = vec!["title"];
    assert_eq!(
        sql(&targeted, Dialect::Sqlite),
        r#"INSERT INTO "posts" ("title") VALUES (?), (?) ON CONFLICT ("title") DO NOTHING RETURNING "id""#
    );
    // Q2: `DEFAULT VALUES` on both dialects.
    let defaults = InsertAst {
        table: "posts",
        columns: vec![],
        rows: vec![],
        conflict: None,
        returning: vec![],
        returning_exprs: vec![],
    };
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(sql(&defaults, d), r#"INSERT INTO "posts" DEFAULT VALUES"#);
    }
}

#[test]
fn insert_expression_lists_are_pinned() {
    // D278: `RETURNING` expressions after the columns, and an expression conflict target.
    let col = |n: &'static str| Node::Column {
        table: "books",
        column: n,
    };
    let lower = Node::Func(Func::Lower, vec![col("external_id")]);
    let upper = Node::Func(Func::Upper, vec![col("name")]);
    let mut ast = InsertAst {
        table: "books",
        columns: vec!["external_id"],
        rows: vec![vec![Bind::Text("a".into())]],
        conflict: Some(ConflictAst::ignore()),
        returning: vec!["id"],
        returning_exprs: vec![upper.clone()],
    };
    ast.conflict.as_mut().unwrap().target_exprs = vec![lower];
    let sql = |ast: &InsertAst, d| dml::insert(ast, d).ok().unwrap().sql;
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let out = sql(&ast, d);
        assert!(
            out.contains(r#"ON CONFLICT (LOWER("books"."external_id")) DO NOTHING"#),
            "{out}"
        );
        assert!(
            out.ends_with(r#"RETURNING "id", UPPER("books"."name")"#),
            "{out}"
        );
    }
    // Expressions alone (no column list) still open `RETURNING`.
    ast.returning = vec![];
    let out = sql(&ast, Dialect::Postgres);
    assert!(out.ends_with(r#"RETURNING UPPER("books"."name")"#), "{out}");
}

#[test]
fn date_function_is_pinned_per_dialect() {
    // D941: the calendar date of a timestamp.
    let at = Node::Column {
        table: "issues",
        column: "closed_at",
    };
    let filter = Node::Func(Func::Date, vec![at]);
    assert_eq!(
        where_of(Dialect::Sqlite, filter.clone()).as_deref(),
        Some(r#"date("issues"."closed_at")"#)
    );
    assert_eq!(
        where_of(Dialect::Postgres, filter).as_deref(),
        Some(r#"CAST("issues"."closed_at" AS DATE)"#)
    );
}

#[test]
fn date_trunc_is_pinned_per_dialect() {
    // D944: a timestamp cut to the start of its unit.
    let at = Node::Column {
        table: "hits",
        column: "at",
    };
    let hour = Node::Func(
        Func::DateTrunc(crate::ast::TruncUnit::Hour),
        vec![at.clone()],
    );
    assert_eq!(
        where_of(Dialect::Sqlite, hour.clone()).as_deref(),
        Some(r#"strftime('%Y-%m-%d %H:00:00', "hits"."at")"#)
    );
    assert_eq!(
        where_of(Dialect::Postgres, hour).as_deref(),
        Some(r#"date_trunc('hour', "hits"."at")"#)
    );
    let month = Node::Func(Func::DateTrunc(crate::ast::TruncUnit::Month), vec![at]);
    assert_eq!(
        where_of(Dialect::Sqlite, month).as_deref(),
        Some(r#"strftime('%Y-%m-01 00:00:00', "hits"."at")"#)
    );
}

#[test]
fn cast_to_decimal_is_pinned_per_dialect() {
    // D943: a typed cast to Decimal; SQLite has no exact decimal, so it is REAL there.
    let cents = Node::Column {
        table: "products",
        column: "cents",
    };
    let filter = Node::Cast(Box::new(cents), crate::types::LogicalType::Decimal);
    assert_eq!(
        where_of(Dialect::Sqlite, filter.clone()).as_deref(),
        Some(r#"CAST("products"."cents" AS REAL)"#)
    );
    assert_eq!(
        where_of(Dialect::Postgres, filter).as_deref(),
        Some(r#"CAST("products"."cents" AS NUMERIC)"#)
    );
}

fn plain_select(rng: &mut Rng, columns: usize) -> crate::ast::SelectAst {
    let mut select = crate::ast::SelectAst::new(
        rng.pick(&TABLES),
        (0..columns).map(|_| node(rng, 2)).collect(),
    );
    select.filter = rng.chance(60).then(|| node(rng, 3));
    select
}

#[test]
fn insert_select_snapshot() {
    let mut rng = Rng(0xAB1E_5E1E_C700_0003);
    let mut snap = Snap::new("expr_insert_select");
    let (mut ok, mut err, mut spliced) = (0, 0, 0);
    for i in 0..3_000 {
        let columns: Vec<&'static str> = (0..rng.below(4)).map(|_| rng.pick(&COLUMNS)).collect();
        // Right count usually; a mismatch is a configuration error.
        let n = if rng.chance(90) {
            columns.len().max(1)
        } else {
            rng.below(5)
        };
        let select = plain_select(&mut rng, n);
        let plain = columns.len() == select.columns.len().max(1);
        let table = rng.pick(&TABLES);
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            let result = crate::render::insert_select(table, &columns, &select, dialect);
            if result.is_ok() {
                ok += 1;
                spliced += usize::from(plain);
            } else {
                err += 1;
            }
            snap.statement(i, dialect, &result);
        }
    }
    assert!(ok > 1_500 && err > 100, "{ok} ok, {err} errors");
    assert!(
        spliced > 1_500,
        "only {spliced} cases took the spliced path"
    );
    snap.finish(DIGEST_INSERT_SELECT);
}

#[test]
fn insert_subqueries_render() {
    use crate::ast::SelectAst;
    let sub = SelectAst::new(
        "posts",
        vec![Node::Column {
            table: "posts",
            column: "id",
        }],
    );
    let ast = InsertAst {
        table: "posts",
        columns: vec!["title"],
        rows: vec![vec![Bind::Text("a".into())]],
        conflict: Some(ConflictAst {
            target: vec!["title"],
            target_exprs: vec![],
            target_where: None,
            action: ConflictAction::Update {
                sets: vec![("n", Node::Scalar(Box::new(sub)))],
                filter: None,
            },
        }),
        returning: vec![],
        returning_exprs: vec![],
    };
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        // S3 ported the subquery arms: the new writer renders it and agrees with the public entry.
        let ours = dml::insert(&ast, dialect).unwrap_or_else(|e| panic!("{dialect:?}: {e:?}"));
        let public = crate::render::insert(&ast, dialect).expect("render::insert");
        assert_eq!(format!("{ours:?}"), format!("{public:?}"), "{dialect:?}");
    }
}

#[test]
fn modulo_is_an_arithmetic_operator() {
    assert_eq!(Op::Mod.text(), "%");
    assert!(Op::Mod.arithmetic());
    assert!(matches!(bin_op(BinOp::Mod), Op::Mod));
}

#[test]
fn rtrim_renders_on_both_dialects() {
    let filter = Node::Func(
        Func::RTrim,
        vec![Node::Column {
            table: "t",
            column: "a",
        }],
    );
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let sql = dml::delete(
            &delete_of(
                "t",
                filter
                    .clone()
                    .binary(BinOp::Eq, Node::Bind(Bind::Text("x".into()))),
            ),
            d,
        )
        .ok()
        .unwrap()
        .sql;
        assert!(sql.contains("RTRIM(\"t\".\"a\") = "), "{d:?}: {sql}");
    }
}

#[test]
fn ltrim_and_trim_render_on_both_dialects() {
    for (func, name) in [(Func::LTrim, "LTRIM"), (Func::Trim, "TRIM")] {
        let filter = Node::Func(
            func,
            vec![Node::Column {
                table: "t",
                column: "a",
            }],
        );
        for d in [Dialect::Sqlite, Dialect::Postgres] {
            let sql = dml::delete(
                &delete_of(
                    "t",
                    filter
                        .clone()
                        .binary(BinOp::Eq, Node::Bind(Bind::Text("x".into()))),
                ),
                d,
            )
            .ok()
            .unwrap()
            .sql;
            assert!(
                sql.contains(&format!("{name}(\"t\".\"a\") = ")),
                "{d:?}: {sql}"
            );
        }
    }
}

#[test]
fn days_between_renders_per_dialect() {
    let col = |c| Node::Column {
        table: "t",
        column: c,
    };
    let f = Node::Func(Func::DaysBetween, vec![col("a"), col("b")]);
    let sql = |d| {
        dml::delete(
            &delete_of("t", f.clone().binary(BinOp::Eq, Node::Bind(Bind::I64(3)))),
            d,
        )
        .ok()
        .unwrap()
        .sql
    };
    assert!(
        sql(Dialect::Sqlite).contains(
            "CAST(julianday(date(\"t\".\"a\")) - julianday(date(\"t\".\"b\")) AS INTEGER) = "
        ),
        "{}",
        sql(Dialect::Sqlite)
    );
    assert!(
        sql(Dialect::Postgres)
            .contains("(CAST(\"t\".\"a\" AS DATE) - CAST(\"t\".\"b\" AS DATE)) = "),
        "{}",
        sql(Dialect::Postgres)
    );
}

#[test]
fn seconds_between_is_pinned_per_dialect() {
    // D947: whole seconds between two timestamps.
    let a = Node::Column {
        table: "v",
        column: "ended_at",
    };
    let b = Node::Column {
        table: "v",
        column: "started_at",
    };
    let node = Node::Func(Func::SecondsBetween, vec![a, b]);
    assert_eq!(
        where_of(Dialect::Sqlite, node.clone()).as_deref(),
        Some(
            r#"CAST(ROUND((julianday("v"."ended_at") - julianday("v"."started_at")) * 86400000.0) / 1000 AS INTEGER)"#
        )
    );
    assert_eq!(
        where_of(Dialect::Postgres, node).as_deref(),
        Some(r#"CAST(FLOOR(EXTRACT(EPOCH FROM ("v"."ended_at" - "v"."started_at"))) AS BIGINT)"#)
    );
}

#[test]
fn add_days_is_pinned_per_dialect() {
    // D948: a date moved by whole days.
    let d = Node::Column {
        table: "v",
        column: "day",
    };
    let plus = Node::Func(Func::AddDays(1), vec![d.clone()]);
    let minus = Node::Func(Func::AddDays(-3), vec![d]);
    assert_eq!(
        where_of(Dialect::Sqlite, plus.clone()).as_deref(),
        Some(r#"date("v"."day", '+1 day')"#)
    );
    assert_eq!(
        where_of(Dialect::Sqlite, minus.clone()).as_deref(),
        Some(r#"date("v"."day", '-3 day')"#)
    );
    assert_eq!(
        where_of(Dialect::Postgres, plus).as_deref(),
        Some(r#"CAST("v"."day" + INTERVAL '1 day' AS DATE)"#)
    );
    assert_eq!(
        where_of(Dialect::Postgres, minus).as_deref(),
        Some(r#"CAST("v"."day" + INTERVAL '-3 day' AS DATE)"#)
    );
}

#[test]
fn greatest_and_least_are_plain_calls_per_dialect() {
    // KPI 8 (r08): `LEAST`/`GREATEST` take no `DISTINCT` and, on SQLite, are scalar `MIN`/`MAX`.
    let args = vec![col("a"), col("b")];
    for (func, sqlite, pg) in [
        (Func::Least, "MIN", "LEAST"),
        (Func::Greatest, "MAX", "GREATEST"),
    ] {
        let node = Node::Func(func, args.clone());
        for (d, name) in [(Dialect::Sqlite, sqlite), (Dialect::Postgres, pg)] {
            let got = where_of(d, node.clone()).unwrap();
            assert!(got.starts_with(&format!("{name}(")), "{got}");
            assert!(!got.contains("DISTINCT"), "{got}");
        }
    }
}
