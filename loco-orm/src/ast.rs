//! Loco's own query representation. `render` turns it into SQL; nothing here names
//! sea-query or sqlx.

use loco_orm_macros::SharedClone;

use crate::types::{Bind, LogicalType};

pub mod ddl;
mod logic;

pub use logic::Logic;
pub use logic::{DEEPEST, TALLEST};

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
    /// `%`, the remainder.
    Mod,
    /// Text concatenation, `||`.
    Concat,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
    /// `array @> array`: the left holds every element of the right (PostgreSQL).
    ArrayContains,
    /// `array && array`: the two share an element (PostgreSQL).
    ArrayOverlaps,
    /// `value = ANY(array)`: the value is an element of the array (PostgreSQL).
    AnyOf,
    /// `value = ALL(array)`: every element of the array equals the value (PostgreSQL).
    AllOf,
    /// `jsonb @> jsonb`: the left document contains the right one (PostgreSQL).
    JsonContains,
    /// A PostgreSQL-only operator of a range, `hstore`, geometric or network type, written
    /// as given.
    Pg(&'static str),
    /// An operator the caller names (`sql::infix`), written as given on both dialects.
    Named(&'static str),
}

impl BinOp {
    /// The comparison that holds where this one does not, a NULL aside.
    const fn opposite(self) -> Option<Self> {
        Some(match self {
            Self::Eq => Self::Ne,
            Self::Ne => Self::Eq,
            Self::Gt => Self::Le,
            Self::Le => Self::Gt,
            Self::Lt => Self::Ge,
            Self::Ge => Self::Lt,
            _ => return None,
        })
    }
}

/// A SQL function Loco renders itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Count,
    CountDistinct,
    Sum,
    SumDistinct,
    Avg,
    AvgDistinct,
    Min,
    MinDistinct,
    Max,
    MaxDistinct,
    /// `SUM(column)`, or `SUM(DISTINCT column)`, of a `decimal(p, s)` column: written as any other sum. SQLite adds the
    /// values as floats, so what a select list reads is rounded to `scale` ([`Node::sum_scale`]).
    DecimalSum {
        distinct: bool,
        scale: u32,
    },
    Coalesce,
    Greatest,
    Least,
    Lower,
    Upper,
    RTrim,
    LTrim,
    Trim,
    Length,
    Abs,
    /// `ROUND(expr, digits)`: the second argument is an `i32` bind.
    Round,
    /// `args[0]` is a JSON document, the rest text keys naming a path into it: the value there
    /// as a number (NULL unless it is a JSON number).
    JsonNumberAt,
    /// Like [`Func::JsonNumberAt`], the value as text (NULL unless it is a JSON string).
    JsonTextAt,
    /// Like [`Func::JsonNumberAt`], the value as a boolean (NULL unless it is a JSON `true` or `false`).
    JsonBoolAt,
    /// The calendar date of a timestamp or date: `date(x)` on SQLite, `CAST(x AS DATE)` on PostgreSQL.
    Date,
    RowNumber,
    Rank,
    DenseRank,
    Lag,
    Lead,
    /// `LAG(expr, offset [, default])`.
    LagBy,
    /// `LEAD(expr, offset [, default])`.
    LeadBy,
    /// `expr` rounded to `digits` places by a [`RoundMode`] other than half away from zero
    /// (one argument).
    RoundMode(RoundMode, i32),
    /// `FIRST_VALUE(expr)` over a window.
    FirstValue,
    /// `LAST_VALUE(expr)` over a window.
    LastValue,
    /// `NTILE(n)`: the bucket 1..=n a row falls in, over a window.
    Ntile,
    /// `EXTRACT(<part> FROM expr)`.
    Extract(DatePart),
    /// `later - earlier` in whole days (two arguments).
    DaysBetween,
    /// A timestamp cut down to the start of its unit: `date_trunc('<unit>', x)` on PostgreSQL,
    /// `strftime(..)` of the unit's fields on SQLite.
    DateTrunc(TruncUnit),
    /// Whole seconds from the second argument to the first.
    SecondsBetween,
    /// A date moved by a whole number of days.
    AddDays(i32),
    /// A named PostgreSQL function (`lower(range)`, `isempty(range)`): PostgreSQL only.
    Pg(&'static str),
    /// A PostgreSQL full-text function whose first argument is the text search configuration
    /// (`to_tsvector('english', doc)`): sent as `name(CAST(config AS regconfig), ..)`.
    TsConfig(&'static str),
    /// `setweight(vector, 'A')` (PostgreSQL only); the weight letter is `A`..`D`.
    TsSetWeight(char),
    /// `CASE WHEN x IS NULL THEN NULL ELSE ARRAY(SELECT unnest(x)) END`: a multirange read as an
    /// array of ranges, because sqlx cannot describe a multirange type.
    MultirangeRead,
    /// The value of a `SET` for a 16 or 32 bit integer column. SQLite would store a result past
    /// the column's range, and the row would no longer load; there the statement fails instead.
    Narrow {
        low: i32,
        high: i32,
    },
}

/// Rails' counter update, `COALESCE(col, 0) + 1`, by a small step. On an `i32` column it keeps
/// Rails' SQL: the counter would have to stand within one step of two billion to leave its range.
fn is_counter_step(node: &Node) -> bool {
    let Node::Binary(lhs, BinOp::Add | BinOp::Sub, rhs) = node else {
        return false;
    };
    let step = match **rhs {
        Node::Bind(Bind::I32(n)) => i64::from(n),
        Node::Bind(Bind::I64(n)) => n,
        _ => return false,
    };
    matches!(&**lhs, Node::Func(Func::Coalesce, _)) && step.unsigned_abs() < 1 << 16
}

/// [`Func::Narrow`] around every expression `sets` gives an `i16` or `i32` column. A bind has the
/// column's own type already; raw SQL is left as written.
pub fn narrow(sets: &mut [(&'static str, Node)], columns: &'static [crate::model::ColumnInfo]) {
    for (name, node) in sets {
        if matches!(
            node,
            Node::Bind(_) | Node::Column { .. } | Node::Fragment { .. }
        ) {
            continue;
        }
        let (low, high) = match crate::model::column_info(columns, name).map(|c| c.logical) {
            Some(LogicalType::SmallInt) => (i32::from(i16::MIN), i32::from(i16::MAX)),
            Some(LogicalType::Integer) if !is_counter_step(node) => (i32::MIN, i32::MAX),
            _ => continue,
        };
        let value = std::mem::replace(node, Node::NoRows);
        *node = Node::Func(Func::Narrow { low, high }, vec![value]);
    }
}

/// How `Func::RoundMode` settles the digits it drops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundMode {
    /// Ties go toward zero (2.5 -> 2, -2.5 -> -2).
    HalfDown,
    /// Ties go to the even neighbour, the banker's rounding (2.5 -> 2, 3.5 -> 4).
    HalfEven,
    /// Cut the dropped digits (toward zero).
    TowardZero,
    /// Toward negative infinity.
    Floor,
    /// Toward positive infinity.
    Ceiling,
}

/// The unit `Func::DateTrunc` cuts a timestamp to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TruncUnit {
    /// Truncate to the hour.
    Hour,
    /// Truncate to the day.
    Day,
    /// Truncate to the month.
    Month,
    /// Truncate to the year.
    Year,
}

/// The field `EXTRACT` reads from a date or timestamp (Arel's `Attribute#extract`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatePart {
    /// The year.
    Year,
    /// The month, 1 to 12.
    Month,
    /// The day of the month.
    Day,
    /// The hour, 0 to 23.
    Hour,
    /// The minute, 0 to 59.
    Minute,
    /// The second, including fractions.
    Second,
    /// The day of the week, 0 (Sunday) to 6.
    DayOfWeek,
    /// The day of the year.
    DayOfYear,
    /// Seconds since the Unix epoch.
    Epoch,
    /// Arel's `extract("date")`, `EXTRACT(DATE FROM x)`: PostgreSQL has no such field and refuses it, and
    /// on SQLite, where it is `date(x)`, the value is no integer.
    #[deprecated(
        since = "0.1.0",
        note = "PostgreSQL has no `DATE` field: use `date(x)`; removed in loco-rs 3.0"
    )]
    Date,
}

/// The unit of a window frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameUnit {
    Rows,
    Range,
    Groups,
}

/// One end of a window frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameBound {
    UnboundedPreceding,
    Preceding(u32),
    CurrentRow,
    Following(u32),
    UnboundedFollowing,
}

/// `OVER (PARTITION BY … ORDER BY … frame)`.
#[derive(SharedClone, Debug, PartialEq, Default)]
pub struct WindowAst {
    pub partition: Vec<Node>,
    pub order: Vec<OrderAst>,
    /// `unit start` (no end: `ROWS 5 PRECEDING`) or `unit BETWEEN start AND end`.
    pub frame: Option<(FrameUnit, FrameBound, Option<FrameBound>)>,
    /// A reference to a window the select defines (`OVER "w"`); the `bool` is whether the name
    /// is written as an identifier (quoted) or as given. When set, the other fields are unused.
    pub named: Option<(&'static str, bool)>,
}

/// Which multi-dimensional grouping a [`Node::Grouping`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupingKind {
    /// `CUBE (..)`.
    Cube,
    /// `ROLLUP (..)`.
    Rollup,
    /// `GROUPING SETS (..)`.
    Sets,
}

/// An expression node.
#[derive(SharedClone, Debug, PartialEq)]
pub enum Node {
    Column {
        table: &'static str,
        column: &'static str,
    },
    Bind(Bind),
    Const(bool),
    /// The condition `none` adds (Rails `1=0`): false like `Const(false)`, but kept as a term
    /// so a statement printed with `to_sql` still shows the other conditions.
    NoRows,
    /// A raw SQL fragment with `?` placeholders and their binds (Rails
    /// `where("a = ?", v)`). Rendered with the dialect's own placeholders.
    Fragment {
        text: String,
        binds: Vec<Bind>,
        /// Rails `Arel.sql(text, retryable: true)`: the read may be retried after a connection error.
        retryable: bool,
    },
    /// A function the caller names, written as given with its arguments (Rails `Arel::Nodes::NamedFunction`).
    Call(String, Vec<Self>),
    Binary(Box<Self>, BinOp, Box<Self>),
    /// A long chain of `AND` or `OR`, which [`Node::and`] and [`Node::or`] make of many conditions.
    Logic(Box<Logic>),
    /// Conditions or arithmetic nested deeper than a statement can be; an error when it is written.
    TooDeep,
    Not(Box<Self>),
    /// Bitwise complement, `~expr`.
    BitNot(Box<Self>),
    /// An operator the caller names in front of its operand (`sql::prefix`), written as given.
    Prefix(&'static str, Box<Self>),
    IsNull(Box<Self>),
    IsNotNull(Box<Self>),
    In {
        expr: Box<Self>,
        list: Vec<Self>,
        negated: bool,
    },
    Between {
        expr: Box<Self>,
        low: Box<Self>,
        high: Box<Self>,
    },
    Like {
        expr: Box<Self>,
        pattern: Box<Self>,
        negated: bool,
        case_insensitive: bool,
        /// The `ESCAPE` character, when the pattern names one.
        escape: Option<char>,
    },
    /// POSIX regular-expression match: `~`, `~*`, `!~`, `!~*` (PostgreSQL only).
    Regexp {
        expr: Box<Self>,
        pattern: Box<Self>,
        negated: bool,
        case_insensitive: bool,
    },
    StartsWith {
        expr: Box<Self>,
        literal: String,
    },
    EndsWith {
        expr: Box<Self>,
        literal: String,
    },
    Contains {
        expr: Box<Self>,
        literal: String,
    },
    /// `left IS DISTINCT FROM right`, or `IS NOT DISTINCT FROM` when `negated`.
    Distinct {
        left: Box<Self>,
        right: Box<Self>,
        negated: bool,
    },
    /// `CASE WHEN cond THEN value … [ELSE otherwise] END`; with an `operand`,
    /// `CASE operand WHEN candidate THEN value …`.
    Case {
        operand: Option<Box<Self>>,
        arms: Vec<(Self, Self)>,
        otherwise: Option<Box<Self>>,
    },
    Func(Func, Vec<Self>),
    /// `func OVER (window)`.
    Over {
        func: Box<Self>,
        window: Box<WindowAst>,
    },
    /// `aggregate FILTER (WHERE cond)`.
    Filter {
        aggregate: Box<Self>,
        cond: Box<Self>,
    },
    CountStar,
    /// A select-list entry named `__k<n>`, readable from an enclosing select.
    Keyed(Box<Self>, usize),
    /// The `__k<n>` column of the derived table.
    Key(usize),
    /// A select-list entry with a name of its own: `expr AS name` in a select list,
    /// the bare expression anywhere else.
    Aliased(Box<Self>, &'static str),
    /// The select-list entry called `name`, by that name (for `ORDER BY`).
    AliasRef(&'static str),
    Exists {
        query: Box<SelectAst>,
        negated: bool,
    },
    /// `CAST(expr AS type)`; only the types `render` knows are cast.
    Cast(Box<Self>, LogicalType),
    /// `expr COLLATE collation` (an expression collation).
    Collate(Box<Self>, crate::ast::ddl::CollationDef),
    /// `*`: every column of a derived table.
    Star,
    /// `"table".*`: every column the table has, read by name. It holds the columns of the
    /// `select_star` model it is read as; without them (a through hop's middle table) a reader
    /// finds the ones it wants itself.
    TableStar(&'static str, Option<&'static [crate::model::ColumnInfo]>),
    /// `(a, b, ..)`: a row value (a composite key, Rails `where([:a, :b] => [[..]])`).
    Row(Vec<Self>),
    /// An operand of an `OR` written without parentheses of its own (`a AND b OR c AND d`, as Arel writes the two sides of
    /// `WhereClause#or`). It is the node it holds, to every reader but the renderer.
    Flat(Box<Self>),
    /// `CUBE (a, (b, c))`, `ROLLUP (..)` or `GROUPING SETS (..)` (PostgreSQL): a
    /// `GROUP BY` element. A [`Node::Row`] among the items is one parenthesised dimension.
    Grouping(GroupingKind, Vec<Self>),
    /// `(SELECT …)` as a value: a scalar subquery.
    Scalar(Box<SelectAst>),
    /// `expr [NOT] IN (SELECT …)`.
    InQuery {
        expr: Box<Self>,
        query: Box<SelectAst>,
        negated: bool,
    },
}

impl Node {
    /// A text with nothing in it (`raw_expr("")`), which Rails' `compact_blank` drops from a list.
    pub fn is_blank(&self) -> bool {
        matches!(self, Self::Fragment { text, .. } if text.trim().is_empty())
    }

    /// `expr IN (list)`, or `NOT IN` when `negated`.
    pub(crate) fn within(expr: Self, list: Vec<Self>, negated: bool) -> Self {
        Self::In {
            expr: Box::new(expr),
            list,
            negated,
        }
    }

    /// An aggregate call (not a window function), possibly cast, named or filtered.
    #[must_use]
    pub fn is_aggregate(&self) -> bool {
        match self {
            Self::CountStar => true,
            Self::Func(func, _) => matches!(
                func,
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
            ),
            Self::Cast(inner, _) | Self::Aliased(inner, _) | Self::Keyed(inner, _) => {
                inner.is_aggregate()
            }
            Self::Filter { aggregate, .. } => aggregate.is_aggregate(),
            _ => false,
        }
    }

    /// The scale a value read at this node is rounded to on `SQLite`: that of the decimal column it sums. A sum with a
    /// filter, a window, a name or a fallback, and sums added to or taken from each other, keep it.
    #[must_use]
    pub fn sum_scale(&self) -> Option<u32> {
        match self {
            Self::Func(Func::DecimalSum { scale, .. }, _) => Some(*scale),
            Self::Aliased(inner, _)
            | Self::Keyed(inner, _)
            | Self::Filter {
                aggregate: inner, ..
            }
            | Self::Over { func: inner, .. } => inner.sum_scale(),
            Self::Binary(a, BinOp::Add | BinOp::Sub, b) => Some(a.sum_scale()?.max(b.sum_scale()?)),
            Self::Func(Func::Coalesce, args) => {
                let (sum, rest) = args.split_first()?;
                rest.iter().try_fold(sum.sum_scale()?, |scale, arg| {
                    Some(scale.max(match arg {
                        Self::Bind(Bind::Decimal(v)) => v.scale(),
                        other => other.sum_scale()?,
                    }))
                })
            }
            _ => None,
        }
    }

    /// What a statement that reads this aggregate is called (Rails `Book Sum`).
    #[must_use]
    pub fn calculation(&self) -> Option<StatementKind> {
        match self {
            Self::CountStar => Some(StatementKind::Count),
            Self::Func(func, _) => match func {
                Func::Count | Func::CountDistinct => Some(StatementKind::Count),
                Func::Sum | Func::SumDistinct | Func::DecimalSum { .. } => Some(StatementKind::Sum),
                Func::Avg | Func::AvgDistinct => Some(StatementKind::Average),
                Func::Min | Func::MinDistinct => Some(StatementKind::Minimum),
                Func::Max | Func::MaxDistinct => Some(StatementKind::Maximum),
                _ => None,
            },
            Self::Cast(inner, _) | Self::Aliased(inner, _) | Self::Keyed(inner, _) => {
                inner.calculation()
            }
            Self::Filter { aggregate, .. } => aggregate.calculation(),
            _ => None,
        }
    }

    /// Whether the value of an expression may be computed over all rows.
    fn may_aggregate(&self) -> bool {
        let any = |nodes: &[Self]| nodes.iter().any(Self::may_aggregate);
        self.is_aggregate()
            || match self {
                Self::Fragment { text, .. } => text.contains('('),
                Self::Call(..) => true,
                Self::Func(_, args) | Self::Row(args) => any(args),
                Self::Binary(a, _, b)
                | Self::Distinct {
                    left: a, right: b, ..
                } => a.may_aggregate() || b.may_aggregate(),
                Self::Logic(long) => long.items.iter().any(Self::may_aggregate),
                Self::Not(a)
                | Self::BitNot(a)
                | Self::Prefix(_, a)
                | Self::IsNull(a)
                | Self::IsNotNull(a)
                | Self::Flat(a)
                | Self::Cast(a, _)
                | Self::Aliased(a, _)
                | Self::Keyed(a, _)
                | Self::Collate(a, _)
                | Self::StartsWith { expr: a, .. }
                | Self::EndsWith { expr: a, .. }
                | Self::Contains { expr: a, .. } => a.may_aggregate(),
                Self::Like { expr, pattern, .. } | Self::Regexp { expr, pattern, .. } => {
                    expr.may_aggregate() || pattern.may_aggregate()
                }
                Self::In { expr, list, .. } => expr.may_aggregate() || any(list),
                Self::Between { expr, low, high } => {
                    expr.may_aggregate() || low.may_aggregate() || high.may_aggregate()
                }
                Self::Case {
                    operand,
                    arms,
                    otherwise,
                } => {
                    [operand, otherwise]
                        .into_iter()
                        .flatten()
                        .any(|n| n.may_aggregate())
                        || arms
                            .iter()
                            .any(|(when, then)| when.may_aggregate() || then.may_aggregate())
                }
                _ => false,
            }
    }

    /// Apply `wrap` to the function call inside the casts and names around it, so
    /// `CAST(SUM(x) AS BIGINT)` becomes `CAST(SUM(x) OVER (…) AS BIGINT)`.
    #[must_use]
    pub fn map_call(self, wrap: impl FnOnce(Self) -> Self) -> Self {
        match self {
            Self::Cast(inner, to) => Self::Cast(Box::new(inner.map_call(wrap)), to),
            Self::Aliased(inner, name) => Self::Aliased(Box::new(inner.map_call(wrap)), name),
            other => wrap(other),
        }
    }

    /// `a AND b`, folding constants.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match (self.truth(), other.truth()) {
            (Some(true), _) | (_, Some(false)) => other,
            (Some(false), _) | (_, Some(true)) => self,
            (None, None) => self.joined(BinOp::And, other),
        }
    }

    /// This condition with every column of `from` read under the name `to` (a relation scope
    /// joined under an alias: `welcome_posts_authors.title = ..`). `None` for a condition this
    /// does not rewrite (a function call, a subquery, ..): the caller refuses it.
    #[must_use]
    pub fn retable(&self, from: &str, to: &'static str) -> Option<Self> {
        let sub = |n: &Self| n.retable(from, to).map(Box::new);
        Some(match self {
            Self::Column { table, column } if *table == from => Self::Column { table: to, column },
            Self::Column { .. } | Self::Bind(_) | Self::Const(_) | Self::CountStar => self.clone(),
            Self::Func(f, args) => Self::Func(
                *f,
                args.iter()
                    .map(|n| n.retable(from, to))
                    .collect::<Option<_>>()?,
            ),
            Self::Binary(l, op, r) => Self::Binary(sub(l)?, *op, sub(r)?),
            Self::Logic(long) => Self::Logic(Box::new(long.try_map(|n| n.retable(from, to))?)),
            Self::Not(e) => Self::Not(sub(e)?),
            Self::IsNull(e) => Self::IsNull(sub(e)?),
            Self::IsNotNull(e) => Self::IsNotNull(sub(e)?),
            _ => return self.retable_pattern(from, to),
        })
    }

    /// [`Self::retable`] for `IN`, `BETWEEN`, `LIKE` and `REGEXP`.
    fn retable_pattern(&self, from: &str, to: &'static str) -> Option<Self> {
        let sub = |n: &Self| n.retable(from, to).map(Box::new);
        Some(match self {
            Self::In {
                expr,
                list,
                negated,
            } => Self::In {
                expr: sub(expr)?,
                list: list
                    .iter()
                    .map(|n| n.retable(from, to))
                    .collect::<Option<_>>()?,
                negated: *negated,
            },
            Self::Between { expr, low, high } => Self::Between {
                expr: sub(expr)?,
                low: sub(low)?,
                high: sub(high)?,
            },
            Self::Like {
                expr,
                pattern,
                negated,
                case_insensitive,
                escape,
            } => Self::Like {
                expr: sub(expr)?,
                pattern: sub(pattern)?,
                negated: *negated,
                case_insensitive: *case_insensitive,
                escape: *escape,
            },
            Self::Regexp {
                expr,
                pattern,
                negated,
                case_insensitive,
            } => Self::Regexp {
                expr: sub(expr)?,
                pattern: sub(pattern)?,
                negated: *negated,
                case_insensitive: *case_insensitive,
            },
            _ => return self.retable_literal(from, to),
        })
    }

    /// [`Self::retable`] for `STARTS WITH`, `ENDS WITH` and `CONTAINS`.
    fn retable_literal(&self, from: &str, to: &'static str) -> Option<Self> {
        let sub = |n: &Self| n.retable(from, to).map(Box::new);
        Some(match self {
            Self::StartsWith { expr, literal } => Self::StartsWith {
                expr: sub(expr)?,
                literal: literal.clone(),
            },
            Self::EndsWith { expr, literal } => Self::EndsWith {
                expr: sub(expr)?,
                literal: literal.clone(),
            },
            Self::Contains { expr, literal } => Self::Contains {
                expr: sub(expr)?,
                literal: literal.clone(),
            },
            _ => return None,
        })
    }

    /// This condition without its top-level `AND` terms that test `table.column` (Rails
    /// `unscope(where: :column)`): comparisons, `IN`, `BETWEEN`, `IS NULL`, `LIKE`,
    /// and the negations of those. An `OR` is one term; it goes when every branch tests the
    /// column (`where(title: [a, nil])`), else it stays.
    pub fn without_conditions_on(self, table: &str, column: &str) -> Option<Self> {
        match self {
            Self::Binary(left, BinOp::And, right) => {
                match (
                    left.without_conditions_on(table, column),
                    right.without_conditions_on(table, column),
                ) {
                    (Some(a), Some(b)) => Some(a.joined(BinOp::And, b)),
                    (a, b) => a.or(b),
                }
            }
            Self::Logic(long) if long.op == BinOp::And => long
                .items
                .into_iter()
                .filter_map(|n| n.without_conditions_on(table, column))
                .reduce(|a, b| a.joined(BinOp::And, b)),
            other if other.tests_column(table, column) => None,
            other => Some(other),
        }
    }

    fn tests_column(&self, table: &str, column: &str) -> bool {
        fn is_col(node: &Node, table: &str, column: &str) -> bool {
            match node {
                Node::Column {
                    table: t,
                    column: c,
                } => *t == table && *c == column,
                Node::Row(items) => items.iter().any(|i| is_col(i, table, column)),
                _ => false,
            }
        }
        let is = |node: &Self| is_col(node, table, column);
        match self {
            Self::Binary(left, op, right) if !matches!(op, BinOp::And | BinOp::Or) => {
                is(left) || is(right)
            }
            Self::Not(inner) => inner.tests_column(table, column),
            Self::IsNull(expr)
            | Self::IsNotNull(expr)
            | Self::In { expr, .. }
            | Self::InQuery { expr, .. }
            | Self::Between { expr, .. }
            | Self::Like { expr, .. }
            | Self::Regexp { expr, .. }
            | Self::StartsWith { expr, .. }
            | Self::EndsWith { expr, .. }
            | Self::Contains { expr, .. } => is(expr),
            Self::Distinct { left, right, .. } => is(left) || is(right),
            Self::Binary(left, BinOp::Or, right) => {
                left.tests_column(table, column) && right.tests_column(table, column)
            }
            Self::Logic(long) if long.op == BinOp::Or || long.items.len() == 1 => {
                long.items.iter().all(|n| n.tests_column(table, column))
            }
            _ => false,
        }
    }

    /// The condition without the top-level `AND` term equal to `term` (soft delete's
    /// `deleted_at IS NULL`).
    #[must_use]
    pub fn without_term(self, term: &Self) -> Option<Self> {
        Self::from_terms(self.terms().into_iter().filter(|t| t != term).collect())
    }

    /// The top-level `AND` terms of a condition (a condition that is not an `AND` is one term).
    #[must_use]
    pub fn terms(self) -> Vec<Self> {
        match self {
            Self::Binary(left, BinOp::And, right) => {
                let mut all = left.terms();
                all.extend(right.terms());
                all
            }
            Self::Logic(long) if long.op == BinOp::And => {
                long.items.into_iter().flat_map(Self::terms).collect()
            }
            other => vec![other],
        }
    }

    /// The terms joined by `AND`; `None` for no term.
    #[must_use]
    pub fn from_terms(terms: Vec<Self>) -> Option<Self> {
        terms.into_iter().reduce(Self::and)
    }

    /// What a term is about, the way Rails' `WhereClause#extract_attributes` reads it:
    /// the one column every part of the term tests, or, for `expr = value`, the expression.
    /// `None` when the term mixes columns (`a.x = b.y`) or reads none.
    #[must_use]
    pub fn subject(&self) -> Option<Self> {
        if let Self::Binary(left, BinOp::Eq, right) = self
            && right.columns_of().is_empty()
            && !left.columns_of().is_empty()
        {
            return Some((**left).clone());
        }
        let mut seen = self.columns_of();
        seen.dedup();
        match seen.as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        }
    }

    /// Every column reference inside this node, in order, without descending into subqueries.
    pub(crate) fn columns_of(&self) -> Vec<Self> {
        let mut out = Vec::new();
        self.collect_columns(&mut out);
        out
    }

    fn collect_columns(&self, out: &mut Vec<Self>) {
        match self {
            Self::Column { .. } => out.push(self.clone()),
            Self::Binary(a, _, b) => {
                a.collect_columns(out);
                b.collect_columns(out);
            }
            Self::Logic(long) => long.items.iter().for_each(|n| n.collect_columns(out)),
            Self::Not(a)
            | Self::BitNot(a)
            | Self::Prefix(_, a)
            | Self::IsNull(a)
            | Self::IsNotNull(a) => {
                a.collect_columns(out);
            }
            Self::In { expr, list, .. } => {
                expr.collect_columns(out);
                for n in list {
                    n.collect_columns(out);
                }
            }
            Self::Between { expr, low, high } => {
                expr.collect_columns(out);
                low.collect_columns(out);
                high.collect_columns(out);
            }
            Self::Like { expr, pattern, .. } | Self::Regexp { expr, pattern, .. } => {
                expr.collect_columns(out);
                pattern.collect_columns(out);
            }
            Self::StartsWith { expr, .. }
            | Self::EndsWith { expr, .. }
            | Self::Contains { expr, .. }
            | Self::InQuery { expr, .. } => expr.collect_columns(out),
            Self::Distinct { left, right, .. } => {
                left.collect_columns(out);
                right.collect_columns(out);
            }
            Self::Func(_, args) => args.iter().for_each(|n| n.collect_columns(out)),
            Self::Cast(a, _) | Self::Aliased(a, _) => a.collect_columns(out),
            _ => {}
        }
    }

    /// `a OR b`, folding constants.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        match (self.truth(), other.truth()) {
            (Some(false), _) | (_, Some(true)) => other,
            (Some(true), _) | (_, Some(false)) => self,
            (None, None) => self.joined(BinOp::Or, other),
        }
    }

    /// `a OR b` as Rails' `WhereClause#or` writes it: an `AND` side is not parenthesised.
    #[must_use]
    pub fn or_flat(self, other: Self) -> Self {
        let flat = |n: Self| {
            if n.is_logic(BinOp::And) {
                Self::Flat(Box::new(n))
            } else {
                n
            }
        };
        match (self.truth(), other.truth()) {
            (None, None) => flat(self).joined(BinOp::Or, flat(other)),
            _ => self.or(other),
        }
    }

    /// `NOT a`: a constant is folded, and a condition whose operator has an opposite takes it (Rails `invert`:
    /// `!title.eq("x")` is `title <> 'x'`), which means the same for every row, one with a NULL included.
    #[must_use]
    pub fn negate(self) -> Self {
        match self {
            Self::Const(b) => Self::Const(!b),
            Self::In {
                expr,
                list,
                negated,
            } => Self::In {
                expr,
                list,
                negated: !negated,
            },
            Self::IsNull(expr) => Self::IsNotNull(expr),
            Self::IsNotNull(expr) => Self::IsNull(expr),
            // The other side is a value or a column: `a = ANY(list)` is not turned by `<>`.
            Self::Binary(left, op, right)
                if matches!(*right, Self::Bind(_) | Self::Column { .. }) =>
            {
                match op.opposite() {
                    Some(op) => Self::Binary(left, op, right),
                    None => Self::Binary(left, op, right).not(),
                }
            }
            other => other.not(),
        }
    }

    /// The value of a condition that reads no row: `Cond::always()` / `never()`
    /// (`TRUE` / `FALSE`), or a list condition over an empty list (`1 = 0` for
    /// `IN ()`, `1 = 1` for `NOT IN ()`, as Rails writes them).
    #[must_use]
    pub const fn truth(&self) -> Option<bool> {
        match self {
            Self::Const(value) => Some(*value),
            Self::In { list, negated, .. } if list.is_empty() => Some(*negated),
            _ => None,
        }
    }

    /// True when one of the `AND`ed terms is a constant false or [`Node::NoRows`]: the statement
    /// returns nothing whatever the other terms say.
    #[must_use]
    pub fn matches_nothing(&self) -> bool {
        match self {
            Self::Const(false) | Self::NoRows => true,
            Self::Binary(left, BinOp::And, right) => {
                left.matches_nothing() || right.matches_nothing()
            }
            Self::Logic(long) if long.op == BinOp::And => {
                long.items.iter().any(Self::matches_nothing)
            }
            _ => self.truth() == Some(false),
        }
    }

    /// Whether a condition can tell one row from another: false for one every row passes
    /// (`Cond::always()`, an absent `Option`, `all_of([])`, `!never()`, and an `AND` / `OR` of such
    /// parts) and for one that reads no row at all (`1 = 1`). A condition no row passes does.
    pub(crate) fn narrows(&self) -> bool {
        self.narrows_when(true)
    }

    /// [`narrows`](Self::narrows) of the condition itself, or of its `NOT` when `holds` is false.
    fn narrows_when(&self, holds: bool) -> bool {
        match self {
            Self::NoRows => holds,
            Self::Flat(inner) => inner.narrows_when(holds),
            Self::Not(inner) => inner.narrows_when(!holds),
            Self::Binary(a, op @ (BinOp::And | BinOp::Or), b) => {
                let (a, b) = (a.narrows_when(holds), b.narrows_when(holds));
                // `NOT (a AND b)` is `NOT a OR NOT b`.
                if matches!(op, BinOp::And) == holds {
                    a || b
                } else {
                    a && b
                }
            }
            Self::Logic(long) => {
                let mut items = long.items.iter();
                if matches!(long.op, BinOp::And) == holds {
                    items.any(|n| n.narrows_when(holds))
                } else {
                    items.all(|n| n.narrows_when(holds))
                }
            }
            _ => self
                .truth()
                .map_or_else(|| self.reads_the_row(), |truth| truth != holds),
        }
    }

    /// Whether the value of an expression may differ from row to row. Anything but a constant, a
    /// bound value and what is computed from them alone counts, raw text included.
    fn reads_the_row(&self) -> bool {
        match self {
            Self::Const(_) | Self::NoRows | Self::Bind(_) => false,
            Self::Binary(a, _, b) => a.reads_the_row() || b.reads_the_row(),
            Self::Logic(long) => long.items.iter().any(Self::reads_the_row),
            Self::Distinct { left, right, .. } => left.reads_the_row() || right.reads_the_row(),
            Self::Not(a)
            | Self::BitNot(a)
            | Self::Prefix(_, a)
            | Self::IsNull(a)
            | Self::IsNotNull(a)
            | Self::Flat(a)
            | Self::Cast(a, _)
            | Self::StartsWith { expr: a, .. }
            | Self::EndsWith { expr: a, .. }
            | Self::Contains { expr: a, .. } => a.reads_the_row(),
            Self::Like { expr, pattern, .. } | Self::Regexp { expr, pattern, .. } => {
                expr.reads_the_row() || pattern.reads_the_row()
            }
            Self::In { expr, list, .. } => {
                expr.reads_the_row() || list.iter().any(Self::reads_the_row)
            }
            Self::Between { expr, low, high } => {
                expr.reads_the_row() || low.reads_the_row() || high.reads_the_row()
            }
            _ => true,
        }
    }

    /// A binary comparison or arithmetic node.
    #[must_use]
    pub fn binary(self, op: BinOp, other: Self) -> Self {
        if matches!(self, Self::TooDeep) || matches!(other, Self::TooDeep) {
            return Self::TooDeep;
        }
        if !matches!(op, BinOp::And | BinOp::Or) && self.height().max(other.height()) >= TALLEST {
            return Self::TooDeep;
        }
        Self::Binary(Box::new(self), op, Box::new(other))
    }

    /// A column reference.
    #[must_use]
    pub const fn column(table: &'static str, column: &'static str) -> Self {
        Self::Column { table, column }
    }
}

/// NULL placement in an ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nulls {
    First,
    Last,
}

/// One `ORDER BY` term.
#[derive(SharedClone, Debug, PartialEq)]
pub struct OrderAst {
    pub expr: Node,
    pub desc: bool,
    pub nulls: Option<Nulls>,
    /// A raw text term (Rails `order("title DESC")` or `order(Arel.sql(..))`, a `String` rather than an `Ordering`):
    /// reversing it rewrites the text, where a sorted term flips its direction.
    pub bare: bool,
}

/// One join.
#[derive(SharedClone, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct JoinAst {
    pub left: bool,
    /// `FULL JOIN` (both sides keep their unmatched rows); `left` is false when set.
    pub full: bool,
    /// `RIGHT JOIN` (the joined table keeps its unmatched rows); `left` and `full` are false when set.
    pub right: bool,
    pub table: &'static str,
    /// `table AS alias`: the name the joined table goes by.
    pub alias: Option<&'static str>,
    /// A select joined as a derived table (`JOIN (select) AS alias`): `alias` names it and
    /// `table` is unused.
    pub source: Option<Box<SelectAst>>,
    /// `JOIN LATERAL (select) AS alias`: the derived table may read the tables before it.
    pub lateral: bool,
    /// The plural name of the relation this join follows, as Rails' `reflection.plural_name`
    /// (`None` for an explicit `join_on`); an alias for a taken table is built from it.
    pub assoc: Option<&'static str>,
    pub on: Node,
    /// A `joins` or `left_joins` asked for it; `unscope_joins` takes that back.
    pub asked: bool,
    /// An `eager_load` reads its rows; `unscope_loads` takes that back. One join can be both.
    pub eager: bool,
    /// What it joins, when it follows a relation.
    pub link: Option<JoinLink>,
}

/// The place of a join in the relation it follows (Rails' `JoinDependency`): two joins are one when
/// they come from the same association, whatever their tables and conditions are.
#[derive(SharedClone, Debug, PartialEq, Eq)]
pub struct JoinLink {
    /// The name the table the relation starts from is read under.
    pub start: &'static str,
    /// The associations of the links from there to this one.
    pub path: Vec<std::any::TypeId>,
    /// The target of the relation, not a table a `through` passes.
    pub target: bool,
    /// Made by an outer join: another one that passes the same links reads this table.
    pub shared: bool,
}

/// The strength of a row lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockStrength {
    Update,
    NoKeyUpdate,
    Share,
    KeyShare,
}

/// What a row lock does when a row is already locked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockWait {
    Wait,
    Nowait,
    SkipLocked,
}

/// `FOR UPDATE` and its relatives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockAst {
    pub strength: LockStrength,
    pub wait: LockWait,
}

/// A set operator between two selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetOp {
    Union,
    UnionAll,
    Intersect,
    Except,
}

/// A common table expression: `name (columns) AS (query)`.
#[derive(SharedClone, Debug, PartialEq)]
pub struct CteAst {
    pub name: &'static str,
    pub columns: Vec<&'static str>,
    pub query: SelectAst,
    pub recursive: bool,
    /// `AS MATERIALIZED (..)` (`Some(true)`) / `AS NOT MATERIALIZED (..)` (`Some(false)`); `None` leaves it to the planner.
    pub materialized: Option<bool>,
    /// The name is SQL text written as is (Rails `table.project(..).as("expr1")` in `includes`), with no column list.
    pub text_named: bool,
    /// The body is SQL text written as is, in place of `query`.
    pub raw_body: Option<String>,
}

/// The model an `eager_load` reads, and how many of the statement's joins cannot repeat its rows.
#[derive(Clone, Copy)]
pub struct EagerParent {
    pub(crate) model: &'static crate::facts::Facts,
    single: usize,
}

impl EagerParent {
    /// The nodes of the model's primary key; none for a model without one.
    pub(crate) fn key(self) -> Vec<Node> {
        self.model
            .columns
            .iter()
            .filter(|c| c.primary_key)
            .map(|c| Node::column(self.model.table, c.name))
            .collect()
    }
}

impl std::fmt::Debug for EagerParent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("EagerParent")
            .field(&self.model.name)
            .field(&self.single)
            .finish()
    }
}

impl PartialEq for EagerParent {
    fn eq(&self, other: &Self) -> bool {
        self.model.type_id == other.model.type_id && self.single == other.single
    }
}

/// A `SELECT`.
#[derive(SharedClone, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct SelectAst {
    pub table: &'static str,
    /// The model the select reads for, so its statement is named for it (`Book Load`).
    pub model: Option<&'static str>,
    /// The verb the statement is named with (`Load` unless a terminal says otherwise).
    pub kind: StatementKind,
    /// When set, the rows come from this select, aliased as `table`.
    pub from: Option<Box<Self>>,
    /// When set (and `from` is not), the rows come from this table (a common table) read under
    /// the name `table`: `FROM "posts_with_tags" AS "posts"`.
    pub from_table: Option<&'static str>,
    /// When set (and neither `from` nor `from_table` is), this source text is written after
    /// `FROM` as it is (`Edge.from("edges /*! USE INDEX(i) */")`).
    pub from_raw: Option<String>,
    /// The model's table is read under this name (Rails `Relation.create(Model, table:
    /// arel_table.alias(..))`): `FROM "developers" AS "omg_developers"`. Every column the
    /// statement names reads through the alias; the rewrite happens when the statement renders,
    /// so a condition added after `from_alias` is covered too.
    pub alias: Option<&'static str>,
    pub columns: Vec<Node>,
    /// The select has no projection at all (Arel's `SELECT FROM ..`): `columns` is not read.
    pub bare: bool,
    pub joins: Vec<JoinAst>,
    /// Joins written as SQL text (Rails `joins("LEFT JOIN a ON ..")`), after the typed joins; blank text is dropped.
    pub raw_joins: Vec<String>,
    pub filter: Option<Node>,
    pub group_by: Vec<Node>,
    pub having: Option<Node>,
    /// `WINDOW "name" AS (..)` definitions, in the order given.
    pub windows: Vec<(&'static str, WindowAst)>,
    pub order: Vec<OrderAst>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
    /// Rows per batch for `in_batches`, `find_in_batches` and `find_each` (Rails `batch_size:`, 1000 unless set). Never rendered.
    pub batch_size: Option<u64>,
    pub distinct: bool,
    /// `DISTINCT ON (..)` (PostgreSQL only).
    pub distinct_on: Vec<Node>,
    /// `delete_all`/`update_all` may run without a filter.
    pub all_rows: bool,
    /// `FOR UPDATE`, `FOR SHARE`, …
    pub lock: Option<LockAst>,
    /// Further selects combined with this one; their order and limit are their own.
    pub set_ops: Vec<(SetOp, Self)>,
    /// `WITH` clauses.
    pub ctes: Vec<CteAst>,
    /// `SELECT <columns>` with no `FROM`; `table` is not read.
    pub tableless: bool,
    /// A construct the builder accepted but cannot express; rendering reports it as
    /// `Error::Unsupported` (e.g. `reverse_order` with no order and no key).
    pub pending: Option<&'static str>,
    /// `reverse_order` found no order and no key to fall back on: the model's name, reported at render
    /// as `Error::IrreversibleOrder` (Rails `IrreversibleOrderError`).
    pub irreversible: Option<&'static str>,
    /// A raw order text `reverse_order` could not reverse (`Error::IrreversibleOrderText`).
    pub irreversible_text: Option<String>,
    /// The model of a query that eager-loads a relation: a record its joins repeat is counted and read once
    /// (Rails counts `DISTINCT` primary keys of an eager-loading relation). See [`SelectAst::repeated`].
    pub eager_parent: Option<EagerParent>,
    /// Tables named with `references` (Rails `references_values`); the others are read from the conditions and order.
    pub references: Vec<String>,
    /// The polymorphic references a `preload` keeps out of the statement.
    pub separate: Vec<&'static str>,
    /// The joins a grouped `sum`, `average`, `minimum` or `maximum` adds for the includes of the query (Rails
    /// `has_include?`), or why it cannot.
    pub value_joins: Option<Box<(Vec<JoinAst>, Option<String>)>>,
    /// The model's implicit order (what `reverse_order` reverses when the query has none), kept when the
    /// query becomes a `Select`, with the model's name.
    pub reverse_fallback: Option<(&'static str, Vec<OrderAst>)>,
    /// Columns that lead an `EagerLoad` select ahead of the model's own (`select(..).eager_load(..)`): they keep
    /// their own names, only the columns after them get Rails' `tN_rM` aliases.
    pub eager_lead: usize,
    /// Rails `extending_values`: the names of the extensions the query was extended with, in the
    /// order given, each once (`extending!` is `|=`); a merge unions the other side's.
    pub extending: Vec<&'static str>,
    /// `reorder` was called: a merge replaces the order instead of extending it.
    pub reordering: bool,
    /// Rails `readonly_value`: `Some(true)` after `readonly`, `Some(false)` after `readonly(false)`
    /// (`ReadonlyQuery::writable`), `None` when never said. A merge takes the other side's when set.
    pub readonly: Option<bool>,
    /// `none` was called (Rails `@none`): the query matches nothing and sends no SQL.
    /// A flag, not a filter term, so `invert_where` and `unscope(Where)` cannot lift it; a merge
    /// carries it, `or` keeps it only when both sides have it.
    pub none: bool,
    /// The query was built wrongly (`or` over structurally different queries);
    /// rendering reports `Error::Configuration` with this text.
    pub invalid: Option<String>,
    /// The query is the association itself of a strict-loading record, nothing added (Rails
    /// `StrictLoadingViolationError`): the model and the association; running it reports
    /// `Error::StrictLoading` and no statement is sent. See [`SelectAst::refined`].
    pub strict_violation: Option<(&'static str, &'static str, &'static str)>,
    /// An explicit `joins` / `left_joins` followed a collection relation: an eager load under
    /// a limit windows the parents' keys then, as Rails' `limited_ids_for`.
    pub joins_collection: bool,
    /// The query cache is bypassed for this select (Rails' `skip_query_cache!`).
    pub skip_cache: bool,
    /// Deprecated associations the query joins or reads through.
    pub reports: Vec<AssociationUse>,
    /// `annotate` comments (Rails `annotate_values`): written as `/* .. */` after the
    /// select's own clauses, before `ORDER BY`, in the order given and without repeats.
    pub annotations: Vec<&'static str>,
    /// `optimizer_hints` (Rails `optimizer_hints_values`): written as `/*+ .. */` right after
    /// `SELECT`, in the order given and without repeats.
    pub optimizer_hints: Vec<&'static str>,
    /// The select list was narrowed by a scope (Rails `default_scope { select(:id) }`): the
    /// query still reads its model, but not whole rows; `all`/`first` report an error, the
    /// aggregates count the one column, `select`/`reselect` read it as Rails does.
    pub narrowed: bool,
    /// The model's columns a narrowed list took the place of: `unscope(Clause::Select)` puts them back.
    pub narrowed_from: Vec<Node>,
    /// An existence probe (Rails `exists?`): an empty select list is `1 AS one`.
    pub probe: bool,
    /// The clauses `unscope` took off (Rails `unscope_values`): a merge applies them to the
    /// query it merges into.
    pub unscoped: Vec<Clause>,
    /// The `(table, column)` pairs whose conditions `unscope(column)` took off: a relation's
    /// scope applies them to the target's default scope (Rails `unscope(where: :name)`).
    pub unscoped_columns: Vec<(&'static str, &'static str)>,
    /// A `through` relation read without a join (`disable_joins`): the links before the
    /// last are read one statement each when the query runs, and the last becomes this
    /// query's `WHERE <key> IN (<ids>)`.
    pub disabled: Option<Box<DisabledJoins>>,
    /// What a row created through this query needs besides its own columns.
    pub create_via: crate::write::CreateVia,
}

/// One link of a `disable_joins` chain: the rows of `table` whose `key_cols` are among the ids
/// the link before it produced.
#[derive(SharedClone, Debug, PartialEq)]
pub struct DisabledLink {
    pub table: &'static str,
    /// The columns compared with the ids (the link's `to` side).
    pub key_cols: Vec<&'static str>,
    /// The columns read for the next link (its `from` side); empty on the last link.
    pub next_cols: Vec<&'static str>,
    /// The polymorphic type tests and the relation scope's condition, in the order Rails writes.
    pub filter: Option<Node>,
    /// The scope's order: applied to the statement that reads this link.
    pub order: Vec<OrderAst>,
    pub distinct: bool,
    /// The scope's `annotate` notes: written by a preload (Rails' read of one owner has none).
    pub notes: Vec<&'static str>,
}

/// The links of a `disable_joins` relation and the owner's key (see [`SelectAst::disabled`]).
#[derive(SharedClone, Debug, PartialEq)]
pub struct DisabledJoins {
    pub links: Vec<DisabledLink>,
    /// The owner's value of the first link's column.
    pub owner: Bind,
    /// The link before the last is ordered and the last is not: the last statement has no limit
    /// or offset, and the rows it reads are put in the order of the ids in memory, those of one id
    /// in the order the statement gave them (Rails' `DisableJoinsAssociationRelation`).
    pub memory_order: bool,
    /// `last` of such rows: from the end of the ordered rows, how many to read and how many to
    /// pass over. They come back last one first.
    pub tail: Option<(u64, u64)>,
}

/// A clause of a query that `Query::unscope` can remove.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clause {
    /// Every condition.
    Where,
    /// The ordering.
    Order,
    /// `LIMIT`.
    Limit,
    /// `OFFSET`.
    Offset,
    /// `SELECT DISTINCT`.
    Distinct,
    /// `FOR UPDATE` and its relatives.
    Lock,
    /// `GROUP BY` (Rails `unscope(:group)`).
    Group,
    /// `HAVING` (of a grouped query).
    Having,
    /// The `annotate` comments.
    Annotate,
    /// The `WITH` common table expressions.
    With,
    /// The `optimizer_hints` comment.
    OptimizerHints,
    /// The row source `from_raw` or `from_table` set (Rails `unscope(:from)`): the model's
    /// table again.
    From,
    /// The select list `narrow_select` set, a scope's included (Rails `unscope(:select)`): whole records again.
    Select,
}

/// Add an `annotate` note or an optimizer hint to `notes` unless it is there already. A blank one is
/// dropped (Rails `compact_blank!`), so it never writes an empty comment.
pub fn add_note(notes: &mut Vec<&'static str>, note: &'static str) {
    if !note.trim().is_empty() && !notes.contains(&note) {
        notes.push(note);
    }
}

impl SelectAst {
    /// This select with its table read under [`alias`](Self::alias): every column of the model's
    /// table renamed to the alias, `FROM "table" AS "alias"`. `None` when a clause holds an
    /// expression `Node::retable` does not rewrite (a subquery, say).
    #[must_use]
    pub fn under_alias(&self) -> Option<Self> {
        let alias = self.alias?;
        let from = self.table;
        let sub = |n: &Node| n.retable(from, alias);
        let mut out = self.clone();
        out.alias = None;
        out.from_table = Some(self.from_table.unwrap_or(from));
        out.table = alias;
        out.columns = self.columns.iter().map(sub).collect::<Option<_>>()?;
        out.narrowed_from = self.narrowed_from.iter().map(sub).collect::<Option<_>>()?;
        out.filter = match &self.filter {
            Some(n) => Some(sub(n)?),
            None => None,
        };
        out.having = match &self.having {
            Some(n) => Some(sub(n)?),
            None => None,
        };
        out.group_by = self.group_by.iter().map(sub).collect::<Option<_>>()?;
        for (o, n) in out.order.iter_mut().zip(&self.order) {
            o.expr = sub(&n.expr)?;
        }
        for (j, n) in out.joins.iter_mut().zip(&self.joins) {
            j.on = sub(&n.on)?;
        }
        Some(out)
    }

    /// `SELECT <columns> FROM <table>`.
    pub const fn new(table: &'static str, columns: Vec<Node>) -> Self {
        Self {
            table,
            model: None,
            kind: StatementKind::Load,
            from: None,
            from_table: None,
            from_raw: None,
            alias: None,
            columns,
            bare: false,
            joins: Vec::new(),
            raw_joins: Vec::new(),
            filter: None,
            group_by: Vec::new(),
            having: None,
            windows: Vec::new(),
            order: Vec::new(),
            limit: None,
            offset: None,
            batch_size: None,
            distinct: false,
            distinct_on: Vec::new(),
            all_rows: false,
            lock: None,
            set_ops: Vec::new(),
            ctes: Vec::new(),
            tableless: false,
            probe: false,
            narrowed: false,
            narrowed_from: Vec::new(),
            unscoped: Vec::new(),
            unscoped_columns: Vec::new(),
            disabled: None,
            create_via: crate::write::CreateVia::Values,
            pending: None,
            irreversible: None,
            irreversible_text: None,
            eager_parent: None,
            references: Vec::new(),
            separate: Vec::new(),
            value_joins: None,
            reverse_fallback: None,
            eager_lead: 0,
            extending: Vec::new(),
            reordering: false,
            readonly: None,
            none: false,
            invalid: None,
            strict_violation: None,
            joins_collection: false,
            skip_cache: false,
            reports: Vec::new(),
            annotations: Vec::new(),
            optimizer_hints: Vec::new(),
        }
    }

    /// Add an `optimizer_hints` entry unless it is there already.
    pub fn optimizer_hint(&mut self, hint: &'static str) {
        add_note(&mut self.optimizer_hints, hint);
    }

    /// Add an `annotate` note unless it is there already.
    pub fn annotate(&mut self, note: &'static str) {
        add_note(&mut self.annotations, note);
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
        // Rails `having("")` / `having([])`: a blank condition adds no `HAVING`.
        if matches!(node, Node::Const(true)) {
            return;
        }
        self.having = Some(match self.having.take() {
            Some(existing) => existing.and(node),
            None => node,
        });
    }

    /// True when the filter is the constant false: the statement can return nothing,
    /// so it is not sent.
    pub fn is_empty_set(&self) -> bool {
        // A read that strict loading refuses is refused, though it would find nothing.
        if self.none && self.strict_violation.is_some() {
            return false;
        }
        self.none
            || self.limit == Some(0)
            || (self.set_ops.is_empty() && self.filter.as_ref().is_some_and(Node::matches_nothing))
    }

    /// True when the statement returns no row, so it need not be sent: the filter lets none
    /// through and the select list holds no aggregate. One has a row whatever the filter
    /// (`SELECT COUNT(*) .. WHERE 1=0` is `0`), and SQL text with a `(` may be one. A plain column
    /// beside it says there is none (Rails `possible_aggregation?`).
    pub fn answers_nothing(&self) -> bool {
        let one_row = !self.none
            && self.limit != Some(0)
            && self.group_by.is_empty()
            && self.columns.iter().any(Node::may_aggregate)
            && self
                .columns
                .iter()
                .all(|c| c.may_aggregate() || !c.reads_the_row());
        self.is_empty_set() && !one_row
    }

    /// Match nothing. Kept as a term beside the others (Rails `where("1=0")`): `to_sql` shows
    /// the whole statement and the query still sends nothing.
    pub fn match_nothing(&mut self) {
        self.none = true;
        self.filter = Some(match self.filter.take() {
            Some(existing) if existing.matches_nothing() => existing,
            Some(existing) => existing.joined(BinOp::And, Node::NoRows),
            None => Node::NoRows,
        });
    }

    /// Keep at most `n` rows without widening a limit the caller already set.
    pub fn cap(&mut self, n: u64) {
        self.limit = Some(self.limit.map_or(n, |own| own.min(n)));
    }

    /// [`cap`](Self::cap), except for a select that is one group by construction
    /// (only aggregates, no `GROUP BY`, no set operation): it returns at most one
    /// row, so the cap would only add a `LIMIT` to the statement.
    pub fn cap_rows(&mut self, n: u64) {
        let one_group = self.group_by.is_empty()
            && self.set_ops.is_empty()
            && !self.columns.is_empty()
            && self.columns.iter().all(Node::is_aggregate);
        if !one_group {
            self.cap(n);
        }
    }

    /// The joins of an `eager_load` of `model` were added after the first `before`; `many` when
    /// one of them can match several rows. A load that shares the join the query already asked for
    /// adds none, and the query's records are still counted once each.
    pub(crate) fn eager_joined(
        &mut self,
        model: &'static crate::facts::Facts,
        before: usize,
        many: bool,
    ) {
        let added = self.join_count() - before;
        let single = self.eager_parent.map_or(0, |parent| parent.single);
        self.eager_parent = Some(EagerParent {
            model,
            single: single + if many { 0 } else { added },
        });
    }

    /// A query that eager-loads for `parent` is merged in, `added` joins of it; `repeats` when they
    /// can match several rows. Another model's eager load is only joins here.
    pub(crate) fn eager_merged(&mut self, parent: EagerParent, added: usize, repeats: bool) {
        if parent.model.table == self.table {
            let own = self.eager_parent.map_or(0, |own| own.single);
            self.eager_parent = Some(EagerParent {
                model: parent.model,
                single: own + if repeats { 0 } else { added },
            });
        }
    }

    pub(crate) const fn join_count(&self) -> usize {
        self.joins.len() + self.raw_joins.len()
    }

    /// The names the select reads tables under so far: its own table, its joins, and the tables its join text names
    /// (Rails' `AliasTracker` counts them), which a join to the same table has to step aside for.
    pub(crate) fn names_read(&self) -> Vec<&'static str> {
        let mut names = vec![self.table];
        names.extend(self.alias);
        names.extend(self.joins.iter().map(|j| j.alias.unwrap_or(j.table)));
        names.extend(self.raw_joins.iter().flat_map(|text| joined_names(text)));
        names
    }

    /// The model whose rows an eager-loading select repeats: one of its joins can match several
    /// rows of another table. `None` when each row is a record of its own.
    pub(crate) fn repeated(&self) -> Option<EagerParent> {
        self.eager_parent
            .filter(|parent| self.join_count() > parent.single)
    }

    /// [`repeated`](Self::repeated), or an eager load over a source of the query's own (`from_text`, `from_query`), which can
    /// hold a row twice.
    pub(crate) fn counted_once(&self) -> Option<EagerParent> {
        let own_source = self.from.is_some() || self.from_raw.is_some();
        self.repeated()
            .or_else(|| self.eager_parent.filter(|_| own_source))
    }

    /// Put `COUNT(<last column>)` of this select's rows in place of the select (Rails
    /// `build_count_subquery`, which names the last selected value).
    pub(crate) fn counted_last(mut self, distinct: bool) -> Self {
        let counted = match self.columns.last_mut() {
            Some(Node::Aliased(_, name)) => Node::AliasRef(name),
            Some(last) => {
                let inner = std::mem::replace(last, Node::Star);
                *last = Node::Keyed(Box::new(inner), 0);
                Node::Key(0)
            }
            None => Node::Star,
        };
        let func = if distinct {
            Func::CountDistinct
        } else {
            Func::Count
        };
        self.counted_as(Node::Func(func, vec![counted]))
    }

    /// `SELECT <count> FROM (self) AS "__counted"`, the optimizer hints on the outer select (Rails
    /// `build_subquery`: `except(:optimizer_hints)` inside, the hints on the counting statement).
    pub(crate) fn counted_as(mut self, count: Node) -> Self {
        let hints = std::mem::take(&mut self.optimizer_hints);
        let mut outer = self.wrapped("__counted", vec![count]);
        outer.optimizer_hints = hints;
        outer
    }

    /// `SELECT COUNT(<first column>) FROM …` for a select without a window, else
    /// `SELECT COUNT(__k0) FROM (SELECT <first column> AS __k0 …) AS __counted`: the
    /// rows of this select whose first column is not NULL.
    pub fn counted_values(mut self) -> Self {
        let windowed = self.limit.is_some() || self.offset.is_some();
        if !windowed && self.set_ops.is_empty() && self.group_by.is_empty() && self.having.is_none()
        {
            // No window: the column is counted in place, `COUNT(col)` or, over a
            // DISTINCT select, `COUNT(DISTINCT col)` (what Rails sends).
            if let Some(first) = self.columns.first().cloned() {
                let func = if self.distinct {
                    Func::CountDistinct
                } else {
                    Func::Count
                };
                self.columns = vec![Node::Func(func, vec![first])];
                self.distinct = false;
                self.order.clear();
                return self;
            }
        }
        if let Some(first) = self.columns.first_mut() {
            *first = Node::Keyed(Box::new(first.clone()), 0);
        }
        self.columns.truncate(1);
        // Rails `build_count_subquery`: the inner select is `except(:optimizer_hints)` and the
        // hints go on the counting select.
        let hints = std::mem::take(&mut self.optimizer_hints);
        let mut outer = self.wrapped(
            "__counted",
            vec![Node::Func(Func::Count, vec![Node::Key(0)])],
        );
        outer.optimizer_hints = hints;
        outer
    }

    /// A builder method was called: the query is a relation built on the association (Rails
    /// `AssociationRelation`), which a strict record may read. Only the load of the association
    /// itself is refused (Rails `Association#find_target`).
    pub const fn refined(&mut self) {
        self.strict_violation = None;
    }

    /// `SELECT <columns> FROM (self) AS <alias>`.
    pub fn wrapped(self, alias: &'static str, columns: Vec<Node>) -> Self {
        let mut outer = Self::new(alias, columns);
        outer.strict_violation = self.strict_violation;
        outer.skip_cache = self.skip_cache;
        outer.model = self.model;
        outer.from = Some(Box::new(self));
        outer
    }
}

impl Nulls {
    /// The opposite placement.
    pub const fn flipped(self) -> Self {
        match self {
            Self::First => Self::Last,
            Self::Last => Self::First,
        }
    }
}

impl OrderAst {
    /// The term that sorts in the opposite direction, NULL placement included.
    pub fn reversed(self) -> Self {
        Self {
            expr: self.expr,
            desc: !self.desc,
            nulls: self.nulls.map(Nulls::flipped),
            bare: self.bare,
        }
    }
}

/// `INSERT INTO table (columns) VALUES (row), (row) [ON CONFLICT …]
/// [RETURNING returning]`. Every row has one bind per column; with no columns the
/// statement is `DEFAULT VALUES` and inserts one row.
#[derive(Clone, Debug, PartialEq)]
pub struct InsertAst {
    pub table: &'static str,
    pub columns: Vec<&'static str>,
    pub rows: InsertRows,
    pub conflict: Option<ConflictAst>,
    pub returning: Vec<&'static str>,
    /// Expressions after the `returning` columns (`RETURNING "id", UPPER("name")`).
    pub returning_exprs: Vec<Node>,
}

/// The rows of an [`InsertAst`]: every value in one list, row after row, so that a bulk insert
/// has one allocation for all its rows and its values are the statement's binds as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InsertRows {
    pub binds: Vec<Bind>,
    /// Where each row ends in `binds`.
    ends: Vec<usize>,
}

impl InsertRows {
    /// One row.
    pub fn one(binds: Vec<Bind>) -> Self {
        let ends = vec![binds.len()];
        Self { binds, ends }
    }

    /// The values pushed to `binds` since the last call are a row.
    pub fn end_row(&mut self) {
        self.ends.push(self.binds.len());
    }

    /// Room for `rows` more rows of `width` values.
    pub fn reserve(&mut self, rows: usize, width: usize) {
        self.binds.reserve(rows * width);
        self.ends.reserve(rows);
    }

    pub const fn len(&self) -> usize {
        self.ends.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    pub fn first(&self) -> Option<&[Bind]> {
        self.iter().next()
    }

    pub fn iter(&self) -> impl Iterator<Item = &[Bind]> {
        let mut from = 0;
        self.ends.iter().map(move |&end| {
            let row = &self.binds[from..end];
            from = end;
            row
        })
    }

    /// Whether every row has `width` values.
    pub fn all_have(&self, width: usize) -> bool {
        self.ends
            .iter()
            .enumerate()
            .all(|(row, &end)| end == (row + 1) * width)
    }
}

impl FromIterator<Vec<Bind>> for InsertRows {
    fn from_iter<I: IntoIterator<Item = Vec<Bind>>>(rows: I) -> Self {
        let mut out = Self::default();
        for row in rows {
            out.binds.extend(row);
            out.end_row();
        }
        out
    }
}

/// `ON CONFLICT [(target) [WHERE target_where]] action`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConflictAst {
    /// The columns of the unique index that decides a conflict; empty is any
    /// constraint (`DO NOTHING` only).
    pub target: Vec<&'static str>,
    /// Expressions of an expression index, after the `target` columns
    /// (`ON CONFLICT (lower("external_id"))`).
    pub target_exprs: Vec<Node>,
    /// The predicate of a partial unique index.
    pub target_where: Option<Node>,
    pub action: ConflictAction,
}

impl ConflictAst {
    /// `ON CONFLICT DO NOTHING`, whatever the constraint.
    #[must_use]
    pub const fn ignore() -> Self {
        Self {
            target: Vec::new(),
            target_exprs: Vec::new(),
            target_where: None,
            action: ConflictAction::Nothing,
        }
    }
}

/// What a conflict does.
#[derive(Clone, Debug, PartialEq)]
pub enum ConflictAction {
    /// `DO NOTHING`.
    Nothing,
    /// `DO UPDATE SET sets [WHERE filter]`.
    Update {
        sets: Vec<(&'static str, Node)>,
        filter: Option<Node>,
    },
}

/// `UPDATE table SET sets WHERE filter RETURNING returning`.
#[derive(Clone, Debug, PartialEq)]
pub struct UpdateAst {
    pub table: &'static str,
    pub sets: Vec<(&'static str, Node)>,
    pub filter: Option<Node>,
    pub returning: Vec<&'static str>,
}

/// `UPDATE table AS alias SET .. FROM table <joins> WHERE <filter> AND table.key = alias.key`
/// (Rails' write of `update_all` over joins; a SET value may read a joined table).
#[derive(Clone, Debug)]
pub struct UpdateFromAst {
    pub table: &'static str,
    pub sets: Vec<(&'static str, Node)>,
    /// The query: its joins and its filter, which already ties the `FROM` copy to the aliased
    /// target row by key.
    pub select: SelectAst,
}

/// The alias Rails gives the row an `UPDATE .. FROM` writes (`__active_record_update_alias`).
pub const UPDATE_ALIAS: &str = "__active_record_update_alias";

/// `DELETE FROM table WHERE filter`.
#[derive(Clone, Debug, PartialEq)]
pub struct DeleteAst {
    pub table: &'static str,
    pub filter: Option<Node>,
}

pub use crate::error::{AssociationUse, MethodKind, UseContext};

/// Rendered SQL text. Cloning is a reference-count bump, so a statement served by the shape
/// cache hands out its text without copying it. Reads as `&str`.
#[derive(Clone)]
pub struct SqlText(Text);

#[derive(Clone)]
enum Text {
    /// Counted: the text goes with its last user.
    Shared(std::sync::Arc<str>),
    /// Kept in a `static`: nothing to count, so threads sending the same statement do not write
    /// to one shared counter.
    Kept(&'static std::sync::Arc<str>),
}

impl SqlText {
    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.text()
    }

    const fn text(&self) -> &std::sync::Arc<str> {
        match &self.0 {
            Text::Shared(text) => text,
            Text::Kept(text) => text,
        }
    }

    /// This text, kept for the life of the process: its clones count nothing.
    pub(crate) const fn kept(&'static self) -> Self {
        Self(Text::Kept(self.text()))
    }

    /// The shared text, for a driver that keeps it (no copy).
    pub(crate) fn shared(&self) -> std::sync::Arc<str> {
        std::sync::Arc::clone(self.text())
    }

    /// Whether nothing else holds this text: it was made for one statement, and the next one like
    /// it has another.
    #[cfg(feature = "sqlite")]
    pub(crate) fn is_one_off(&self) -> bool {
        match &self.0 {
            Text::Shared(text) => std::sync::Arc::strong_count(text) == 1,
            Text::Kept(_) => false,
        }
    }

    /// How many hold the shared text.
    #[cfg(test)]
    pub(crate) fn users(&self) -> usize {
        std::sync::Arc::strong_count(self.text())
    }
}

impl Default for SqlText {
    fn default() -> Self {
        Self::from("")
    }
}

impl PartialEq for SqlText {
    fn eq(&self, other: &Self) -> bool {
        self.text() == other.text()
    }
}

impl Eq for SqlText {}

impl std::hash::Hash for SqlText {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl std::ops::Deref for SqlText {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for SqlText {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl std::fmt::Debug for SqlText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.as_str(), f)
    }
}

impl std::fmt::Display for SqlText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<String> for SqlText {
    fn from(s: String) -> Self {
        Self(Text::Shared(s.into()))
    }
}

impl From<&str> for SqlText {
    fn from(s: &str) -> Self {
        Self(Text::Shared(s.into()))
    }
}

impl From<SqlText> for String {
    fn from(s: SqlText) -> Self {
        s.as_str().to_owned()
    }
}

impl PartialEq<str> for SqlText {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for SqlText {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<String> for SqlText {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == other.as_str()
    }
}

impl PartialEq<SqlText> for str {
    fn eq(&self, other: &SqlText) -> bool {
        self == other.as_str()
    }
}

impl PartialEq<SqlText> for &str {
    fn eq(&self, other: &SqlText) -> bool {
        *self == other.as_str()
    }
}

impl PartialEq<SqlText> for String {
    fn eq(&self, other: &SqlText) -> bool {
        self.as_str() == other.as_str()
    }
}

/// Rendered SQL and its binds.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct Statement {
    pub sql: SqlText,
    pub binds: Vec<Bind>,
    /// The deprecated associations this statement was built from.
    pub reports: Vec<AssociationUse>,
    /// The query cache neither answers nor remembers this read.
    pub skip_cache: bool,
    /// A row-locking read (`lock`, `for_share`): Rails refuses it while writes are prevented, on every
    /// dialect, though SQLite writes no lock clause.
    pub locked: bool,
    /// The statement runs for a `load_async` handle: its event says `is_async()`.
    pub asynchronous: bool,
    /// An internal read (the schema cache behind a validation): it is neither
    /// reported to `on_statement` hooks nor tagged by query logs, as Rails' `SCHEMA`
    /// statements are left out of its query counts.
    pub internal: bool,
    /// SQL the caller wrote (`raw::execute`): a write among them gets no savepoint in a
    /// transactional test, as Rails' `execute` gets none.
    pub raw: bool,
    /// What the statement is for, as the model and verb Rails puts in `payload[:name]`
    /// (`Book Load`, `Book Exists?`); `None` for statements no model owns.
    pub label: Option<&'static Label>,
    /// The pool's `default_timezone(Local)`: set when the statement is sent, read by the
    /// driver to write and read `timestamp` text as local wall time.
    pub local: bool,
    /// The statement returns one row at most: a count, or a write that returns its record.
    pub single: bool,
    /// Takes the rows of a long read while it runs.
    pub receiver: Option<crate::exec::receive::Receiver>,
}

/// The verb of a statement's name (Rails `payload[:name]` after the model: `Load`, `Exists?`,
/// `Count`, `Sum`, `Average`, `Minimum`, `Maximum`, `Pluck`, `Ids`, `Create`, `Update`, `Destroy`, `Update All`, `Delete All`, `Eager Load`, `Insert`, `Bulk Insert`, `Upsert`, `Bulk Upsert`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatementKind {
    /// A read of records.
    Load,
    /// An association preload (`Eager Load`).
    EagerLoad,
    /// `exists?`.
    Exists,
    /// `count`.
    Count,
    /// `sum`.
    Sum,
    /// `average`.
    Average,
    /// `minimum`.
    Minimum,
    /// `maximum`.
    Maximum,
    /// `pluck`.
    Pluck,
    /// `ids`.
    Ids,
    /// An insert.
    Create,
    /// `insert` of one row (Rails `Book Insert`).
    Insert,
    /// `insert_all` (Rails `Book Bulk Insert`).
    BulkInsert,
    /// `upsert` of one row (Rails `Book Upsert`).
    Upsert,
    /// `upsert_all` (Rails `Book Bulk Upsert`).
    BulkUpsert,
    /// A single-record update.
    Update,
    /// A single-record delete.
    Destroy,
    /// `update_all`.
    UpdateAll,
    /// `delete_all`.
    DeleteAll,
    /// Schema introspection (Rails' `SCHEMA` name).
    Schema,
    /// An `EXPLAIN` the ORM issues (Rails leaves these out of query logs).
    Explain,
    /// A raw statement the caller named (`select_rows(sql, "foo")`): the label's `model` is the whole name.
    Raw,
}

/// A statement's model and verb: Rails' `payload[:name]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Label {
    /// The model's `NAME`.
    pub model: &'static str,
    /// What the statement does.
    pub kind: StatementKind,
    /// A connection error may be retried for this read (Rails `payload[:allow_retry]`): false when the select carries a
    /// raw SQL fragment or a SQL function that is not an aggregate.
    pub retryable: bool,
}

impl Statement {
    /// `sql` and its binds, with no label and every flag off.
    #[must_use]
    pub fn new(sql: impl Into<SqlText>, binds: Vec<Bind>) -> Self {
        Self {
            sql: sql.into(),
            binds,
            reports: Vec::new(),
            skip_cache: false,
            locked: false,
            asynchronous: false,
            internal: false,
            raw: false,
            label: None,
            local: false,
            single: false,
            receiver: None,
        }
    }

    /// [`Statement::new`] for SQL the caller wrote.
    pub(crate) fn raw(sql: impl Into<SqlText>, binds: Vec<Bind>) -> Self {
        Self {
            raw: true,
            ..Self::new(sql, binds)
        }
    }

    /// Whether the statement carries nothing but its text and binds, so that its text can be
    /// kept and sent again with other values.
    pub(crate) const fn is_plain(&self) -> bool {
        self.reports.is_empty()
            && !self.skip_cache
            && !self.locked
            && !self.internal
            && !self.asynchronous
            && !self.local
            && self.receiver.is_none()
    }

    /// The statement, named for `model` and `kind`.
    #[must_use]
    pub fn labelled(mut self, model: &'static str, kind: StatementKind) -> Self {
        self.label = Some(Label::new(model, kind));
        self
    }
}

impl Label {
    /// `kind` on `model`: one shared, interned label per pair, so a statement carries a thin
    /// pointer (a statement is copied through many futures; its size is stack depth).
    #[must_use]
    pub fn new(model: &'static str, kind: StatementKind) -> &'static Self {
        Self::with_retry(model, kind, true)
    }

    /// [`Label::new`] for a read that may (`retryable`) or may not be retried after a connection error.
    #[must_use]
    pub fn with_retry(model: &'static str, kind: StatementKind, retryable: bool) -> &'static Self {
        static LABELS: crate::once_map::OnceMap<Label, ()> = crate::once_map::OnceMap::new();
        LABELS.key(Self {
            model,
            kind,
            retryable,
        })
    }
}

/// An inner join of `table` on `on`, no alias, no derived source: the base of every [`JoinAst`]
/// (`JoinAst { left: true, ..plain_join(table, on) }`).
pub const fn plain_join(table: &'static str, on: Node) -> JoinAst {
    JoinAst {
        left: false,
        full: false,
        right: false,
        table,
        alias: None,
        source: None,
        lateral: false,
        assoc: None,
        on,
        asked: true,
        eager: false,
        link: None,
    }
}

/// The names a join text reads its tables under: what stands before each `ON`, outside parentheses.
fn joined_names(text: &str) -> Vec<&'static str> {
    let mut depth = 0_usize;
    let flat: String = text
        .chars()
        .filter_map(|c| {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth = depth.saturating_sub(1);
                    return Some(' ');
                }
                _ => {}
            }
            (depth == 0).then_some(c)
        })
        .collect();
    let words: Vec<&str> = flat.split_whitespace().collect();
    words
        .windows(2)
        .filter(|pair| pair[1].eq_ignore_ascii_case("on"))
        .map(|pair| crate::load::intern(pair[0].trim_matches('"').to_owned()))
        .collect()
}
