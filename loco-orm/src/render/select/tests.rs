//! S3 tests: golden strings for the condition-chain parentheses (join `ON`, `WHERE`,
//! `HAVING`) on both dialects, a seeded differential test of `select` against
//! `legacy::select`, and the fallbacks that stay for S4.

use super::*;
use crate::ast::{BinOp, CteAst, JoinAst, LockAst, LockStrength, LockWait, OrderAst, SetOp};
use crate::render::expr::tests::{node, nodes, Rng, COLUMNS, TABLES};
use crate::render::legacy;
use crate::render::select::select_legacy_notes;
use crate::types::Bind;

fn col(table: &'static str, column: &'static str) -> Node {
    Node::Column { table, column }
}

fn eq(l: Node, r: Node) -> Node {
    Node::Binary(Box::new(l), BinOp::Eq, Box::new(r))
}

fn bin(l: Node, op: BinOp, r: Node) -> Node {
    Node::Binary(Box::new(l), op, Box::new(r))
}

fn int(n: i64) -> Node {
    Node::Bind(Bind::I64(n))
}

/// The writer's output in the form legacy writes (`select_legacy_notes`).
/// `sql` without its ` /* .. */` notes: those of nested selects (`n:`) only, or all.
fn strip_notes(sql: &str, nested_only: bool) -> String {
    let (mut out, mut rest) = (String::new(), sql);
    while let Some(at) = rest.find(" /* ") {
        let Some(len) = rest[at..].find(" */") else {
            break;
        };
        let note = &rest[at + 4..at + len];
        out.push_str(&rest[..at]);
        if nested_only && !note.starts_with("n:") {
            out.push_str(&rest[at..at + len + 3]);
        }
        rest = &rest[at + len + 3..];
    }
    out.push_str(rest);
    out
}

fn legacy_view(ast: &SelectAst, dialect: Dialect) -> crate::error::Result<Statement> {
    select_legacy_notes(ast, dialect).map_err(|w| match w {
        W::Fail(e) => e,
        W::NotPorted(what) => panic!("not ported: {what}"),
    })
}

fn ours(ast: &SelectAst, dialect: Dialect) -> crate::error::Result<Statement> {
    select(ast, dialect).map_err(|w| match w {
        W::Fail(e) => e,
        W::NotPorted(what) => panic!("not ported: {what}"),
    })
}

/// SQLite spelling of a PostgreSQL golden: `$n` placeholders become `?`.
fn lite(pg: &str) -> String {
    let mut out = String::new();
    let mut chars = pg.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
            out.push('?');
        } else {
            out.push(c);
        }
    }
    out
}

/// A golden on both dialects (written for PostgreSQL), each equal to legacy.
fn golden(ast: &SelectAst, pg: &str) {
    assert_eq!(both(ast, Dialect::Postgres), pg);
    assert_eq!(both(ast, Dialect::Sqlite), lite(pg));
}

/// Both writers, asserted equal; returns the text.
fn both(ast: &SelectAst, dialect: Dialect) -> String {
    let ours = legacy_view(ast, dialect).expect("ours renders");
    let theirs = legacy::select(ast, dialect).expect("legacy renders");
    assert_eq!(ours.sql, theirs.sql);
    assert_eq!(format!("{:?}", ours.binds), format!("{:?}", theirs.binds));
    assert_eq!(
        (&ours.reports, ours.skip_cache),
        (&theirs.reports, theirs.skip_cache)
    );
    ours.sql
}

fn posts() -> SelectAst {
    SelectAst::new("posts", vec![col("posts", "id")])
}

#[test]
fn where_chain_parentheses_are_pinned() {
    // (a = 1 AND b = 2) OR c = 3 : the left AND is under a different operator
    // and a comparison binds tighter than a logical one: no parentheses.
    let mut ast = posts();
    ast.filter = Some(bin(
        bin(
            eq(col("posts", "a"), int(1)),
            BinOp::And,
            eq(col("posts", "b"), int(2)),
        ),
        BinOp::Or,
        eq(col("posts", "c"), int(3)),
    ));
    let pg = r#"SELECT "posts"."id" FROM "posts" WHERE ("posts"."a" = $1 AND "posts"."b" = $2) OR "posts"."c" = $3"#;
    golden(&ast, pg);

    // a AND (b AND c): a right operand of the same operator keeps its parentheses;
    // a left one of the same left-associative operator loses them.
    let (a, b, c) = (
        eq(col("posts", "a"), int(1)),
        eq(col("posts", "b"), int(2)),
        eq(col("posts", "c"), int(3)),
    );
    ast.filter = Some(bin(
        a.clone(),
        BinOp::And,
        bin(b.clone(), BinOp::And, c.clone()),
    ));
    golden(
        &ast,
        r#"SELECT "posts"."id" FROM "posts" WHERE "posts"."a" = $1 AND ("posts"."b" = $2 AND "posts"."c" = $3)"#,
    );
    ast.filter = Some(bin(bin(a, BinOp::And, b), BinOp::And, c));
    golden(
        &ast,
        r#"SELECT "posts"."id" FROM "posts" WHERE "posts"."a" = $1 AND "posts"."b" = $2 AND "posts"."c" = $3"#,
    );

    // A bare constant, NOT and a template are always wrapped under an operator,
    // never at the top of the clause.
    ast.filter = Some(Node::Const(true));
    golden(&ast, r#"SELECT "posts"."id" FROM "posts" WHERE TRUE"#);
    ast.filter = Some(bin(
        Node::Const(true),
        BinOp::And,
        Node::Not(Box::new(eq(col("posts", "a"), int(1)))),
    ));
    golden(
        &ast,
        r#"SELECT "posts"."id" FROM "posts" WHERE (TRUE) AND (NOT "posts"."a" = $1)"#,
    );
}

#[test]
fn join_on_chain_parentheses_are_pinned() {
    let mut ast = posts();
    ast.joins.push(JoinAst {
        left: false,
        table: "comments",
        alias: None,
        on: bin(
            eq(col("comments", "post_id"), col("posts", "id")),
            BinOp::And,
            bin(
                eq(col("comments", "n"), int(1)),
                BinOp::Or,
                eq(col("comments", "n"), int(2)),
            ),
        ),
    });
    ast.joins.push(JoinAst {
        left: true,
        table: "s.users",
        alias: Some("u"),
        on: eq(col("u", "id"), col("posts", "user_id")),
    });
    golden(
        &ast,
        r#"SELECT "posts"."id" FROM "posts" INNER JOIN "comments" ON "comments"."post_id" = "posts"."id" AND ("comments"."n" = $1 OR "comments"."n" = $2) LEFT JOIN "s"."users" AS "u" ON "u"."id" = "posts"."user_id""#,
    );
    golden(
        &ast,
        r#"SELECT "posts"."id" FROM "posts" INNER JOIN "comments" ON "comments"."post_id" = "posts"."id" AND ("comments"."n" = $1 OR "comments"."n" = $2) LEFT JOIN "s"."users" AS "u" ON "u"."id" = "posts"."user_id""#,
    );
    // An ON that is a lone constant or template is written bare.
    ast.joins.truncate(1);
    ast.joins[0].on = Node::Const(true);
    golden(
        &ast,
        r#"SELECT "posts"."id" FROM "posts" INNER JOIN "comments" ON TRUE"#,
    );
}

#[test]
fn clauses_keys_aliases_limits() {
    let mut ast = SelectAst::new(
        "posts",
        vec![
            Node::Keyed(Box::new(col("posts", "id")), 0),
            Node::Aliased(Box::new(Node::CountStar), "n"),
            Node::Star,
        ],
    );
    ast.distinct = true;
    ast.group_by = vec![col("posts", "id")];
    ast.having = Some(bin(Node::CountStar, BinOp::Gt, int(1)));
    ast.order = vec![
        OrderAst {
            expr: col("posts", "id"),
            desc: false,
            nulls: None,
        },
        OrderAst {
            expr: Node::AliasRef("n"),
            desc: true,
            nulls: Some(Nulls::Last),
        },
        OrderAst {
            expr: Node::Key(0),
            desc: false,
            nulls: Some(Nulls::First),
        },
    ];
    ast.limit = Some(5);
    ast.offset = Some(10);
    golden(
        &ast,
        r#"SELECT DISTINCT "posts"."id" AS "__k0", COUNT(*) AS "n", * FROM "posts" GROUP BY "posts"."id" HAVING (COUNT(*)) > $1 ORDER BY "posts"."id" ASC, "n" DESC NULLS LAST, "__k0" ASC NULLS FIRST LIMIT $2 OFFSET $3"#,
    );
    // Q3: SQLite OFFSET alone gets the largest LIMIT, as a bind.
    ast.limit = None;
    let st = ours(&ast, Dialect::Sqlite).unwrap();
    assert!(st.sql.ends_with(" LIMIT ? OFFSET ?"));
    assert_eq!(format!("{:?}", st.binds.last()), "Some(I64(10))");
    assert_eq!(
        format!("{:?}", st.binds[st.binds.len() - 2]),
        format!("{:?}", Bind::I64(i64::MAX))
    );
    let pg = ours(&ast, Dialect::Postgres).unwrap();
    assert!(pg.sql.ends_with(" OFFSET $2") && !pg.sql.contains("LIMIT"));
    assert_eq!(both(&ast, Dialect::Sqlite), st.sql);
}

#[test]
fn from_derived_tableless_and_empty_columns() {
    let mut inner = posts();
    inner.limit = Some(3);
    let mut ast = SelectAst::new("t", vec![col("t", "id")]);
    ast.from = Some(Box::new(inner));
    golden(
        &ast,
        r#"SELECT "t"."id" FROM (SELECT "posts"."id" FROM "posts" LIMIT $1) AS "t""#,
    );
    let mut ast = SelectAst::new("unused", vec![Node::Aliased(Box::new(int(1)), "one")]);
    ast.tableless = true;
    golden(&ast, r#"SELECT $1 AS "one""#);
    let ast = SelectAst::new("posts", vec![]);
    golden(&ast, r#"SELECT 1 FROM "posts""#);
    let mut ast = SelectAst::new("posts", vec![]);
    ast.distinct = true;
    golden(&ast, r#"SELECT DISTINCT 1 FROM "posts""#);
}

#[test]
fn subquery_arms_render() {
    let sub = |n: i64| {
        let mut s = posts();
        s.filter = Some(eq(col("posts", "n"), int(n)));
        Box::new(s)
    };
    let mut ast = posts();
    ast.filter = Some(bin(
        Node::Exists {
            query: sub(1),
            negated: true,
        },
        BinOp::And,
        bin(
            Node::InQuery {
                expr: Box::new(col("posts", "id")),
                query: sub(2),
                negated: false,
            },
            BinOp::Or,
            eq(Node::Scalar(sub(3)), int(4)),
        ),
    ));
    golden(
        &ast,
        r#"SELECT "posts"."id" FROM "posts" WHERE (NOT EXISTS(SELECT "posts"."id" FROM "posts" WHERE "posts"."n" = $1)) AND ("posts"."id" IN (SELECT "posts"."id" FROM "posts" WHERE "posts"."n" = $2) OR (SELECT "posts"."id" FROM "posts" WHERE "posts"."n" = $3) = $4)"#,
    );
}

/// A golden with the SQLite spelling given apart (compound arms differ in parentheses).
fn golden_both(ast: &SelectAst, pg: &str, sqlite: &str) {
    assert_eq!(both(ast, Dialect::Postgres), pg);
    assert_eq!(both(ast, Dialect::Sqlite), sqlite);
}

fn ordered() -> SelectAst {
    let mut ast = posts();
    ast.order.push(OrderAst {
        expr: col("posts", "id"),
        desc: true,
        nulls: None,
    });
    ast
}

fn locked(mut ast: SelectAst, wait: LockWait) -> SelectAst {
    ast.lock = Some(LockAst {
        strength: LockStrength::Update,
        wait,
    });
    ast
}

#[test]
fn compound_arms_and_wrapping_are_pinned() {
    let mut union = posts();
    union.set_ops.push((SetOp::Union, posts()));
    golden_both(
        &union,
        r#"SELECT "posts"."id" FROM "posts" UNION (SELECT "posts"."id" FROM "posts")"#,
        r#"SELECT "posts"."id" FROM "posts" UNION SELECT "posts"."id" FROM "posts""#,
    );
    // Every operator, and an arm with its own order / limit is wrapped as `__set<n>`.
    let mut all = ordered();
    all.set_ops.push((SetOp::UnionAll, posts()));
    all.set_ops.push((SetOp::Intersect, ordered()));
    let mut limited = posts();
    limited.limit = Some(3);
    all.set_ops.push((SetOp::Except, limited));
    golden_both(
        &all,
        r#"SELECT * FROM (SELECT "posts"."id" FROM "posts" ORDER BY "posts"."id" DESC) AS "__set0" UNION ALL (SELECT "posts"."id" FROM "posts") INTERSECT (SELECT * FROM (SELECT "posts"."id" FROM "posts" ORDER BY "posts"."id" DESC) AS "__set2") EXCEPT (SELECT * FROM (SELECT "posts"."id" FROM "posts" LIMIT $1) AS "__set3")"#,
        r#"SELECT * FROM (SELECT "posts"."id" FROM "posts" ORDER BY "posts"."id" DESC) AS "__set0" UNION ALL SELECT "posts"."id" FROM "posts" INTERSECT SELECT * FROM (SELECT "posts"."id" FROM "posts" ORDER BY "posts"."id" DESC) AS "__set2" EXCEPT SELECT * FROM (SELECT "posts"."id" FROM "posts" LIMIT ?) AS "__set3""#,
    );
    // An arm that is itself a compound is wrapped.
    let mut nested = posts();
    let mut inner = posts();
    inner.set_ops.push((SetOp::Union, posts()));
    nested.set_ops.push((SetOp::Union, inner));
    golden_both(
        &nested,
        r#"SELECT "posts"."id" FROM "posts" UNION (SELECT * FROM (SELECT "posts"."id" FROM "posts" UNION (SELECT "posts"."id" FROM "posts")) AS "__set1")"#,
        r#"SELECT "posts"."id" FROM "posts" UNION SELECT * FROM (SELECT "posts"."id" FROM "posts" UNION SELECT "posts"."id" FROM "posts") AS "__set1""#,
    );
    // The redundant wrapper renders the compound itself, not `FROM (..) AS t`.
    let mut wrapped = SelectAst::new("posts", vec![col("posts", "id")]);
    wrapped.from = Some(Box::new(union.clone()));
    golden_both(
        &wrapped,
        r#"SELECT "posts"."id" FROM "posts" UNION (SELECT "posts"."id" FROM "posts")"#,
        r#"SELECT "posts"."id" FROM "posts" UNION SELECT "posts"."id" FROM "posts""#,
    );
    // ... until the wrapper has a clause of its own.
    wrapped.limit = Some(2);
    golden_both(
        &wrapped,
        r#"SELECT "posts"."id" FROM (SELECT "posts"."id" FROM "posts" UNION (SELECT "posts"."id" FROM "posts")) AS "posts" LIMIT $1"#,
        r#"SELECT "posts"."id" FROM (SELECT "posts"."id" FROM "posts" UNION SELECT "posts"."id" FROM "posts") AS "posts" LIMIT ?"#,
    );
}

#[test]
fn with_clauses_are_pinned() {
    let cte = |name, columns: Vec<&'static str>, query, recursive| CteAst {
        name,
        columns,
        query,
        recursive,
    };
    let mut one = posts();
    one.ctes.push(cte("c", vec![], posts(), false));
    golden(
        &one,
        r#"WITH "c" AS (SELECT "posts"."id" FROM "posts") SELECT "posts"."id" FROM "posts""#,
    );
    // Columns that already carry the names are left out; others are listed.
    let mut named = posts();
    named.ctes.push(cte("c", vec!["id"], posts(), false));
    named.ctes.push(cte("d", vec!["x"], posts(), true));
    golden(
        &named,
        r#"WITH RECURSIVE "c" AS (SELECT "posts"."id" FROM "posts") , "d" ("x") AS (SELECT "posts"."id" FROM "posts") SELECT "posts"."id" FROM "posts""#,
    );
    // A CTE on a compound select ends up inside the first arm's wrapper.
    let mut compound = posts();
    compound.ctes.push(cte("c", vec![], posts(), false));
    compound.set_ops.push((SetOp::Union, posts()));
    golden_both(
        &compound,
        r#"SELECT * FROM (WITH "c" AS (SELECT "posts"."id" FROM "posts") SELECT "posts"."id" FROM "posts") AS "__set0" UNION (SELECT "posts"."id" FROM "posts")"#,
        r#"SELECT * FROM (WITH "c" AS (SELECT "posts"."id" FROM "posts") SELECT "posts"."id" FROM "posts") AS "__set0" UNION SELECT "posts"."id" FROM "posts""#,
    );
    // A CTE error comes after the body's (legacy built the body first).
    let mut late = posts();
    let mut bad = posts();
    bad.invalid = Some("cte".into());
    late.ctes.push(cte("c", vec![], bad, false));
    let mut body_bad = late.clone();
    body_bad.filter = Some(Node::Bind(Bind::Unencodable("x".into())));
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let (a, b) = (ours(&late, dialect), legacy::select(&late, dialect));
        assert_eq!(a.unwrap_err().label(), b.unwrap_err().label());
        let (a, b) = (ours(&body_bad, dialect), legacy::select(&body_bad, dialect));
        assert_eq!(a.unwrap_err().label(), b.unwrap_err().label());
    }
}

#[test]
fn row_locks_are_pinned() {
    golden_both(
        &locked(posts(), LockWait::Wait),
        r#"SELECT "posts"."id" FROM "posts" FOR UPDATE"#,
        r#"SELECT "posts"."id" FROM "posts""#,
    );
    let mut joined = locked(posts(), LockWait::Nowait);
    joined.joins.push(JoinAst {
        left: true,
        table: "users",
        alias: None,
        on: eq(col("users", "id"), col("posts", "user_id")),
    });
    golden_both(
        &joined,
        r#"SELECT "posts"."id" FROM "posts" LEFT JOIN "users" ON "users"."id" = "posts"."user_id" FOR UPDATE OF "posts" NOWAIT"#,
        r#"SELECT "posts"."id" FROM "posts" LEFT JOIN "users" ON "users"."id" = "posts"."user_id""#,
    );
    let mut skip = locked(posts(), LockWait::SkipLocked);
    skip.lock.as_mut().unwrap().strength = LockStrength::KeyShare;
    golden_both(
        &skip,
        r#"SELECT "posts"."id" FROM "posts" FOR KEY SHARE SKIP LOCKED"#,
        r#"SELECT "posts"."id" FROM "posts""#,
    );
    // Unsupported: distinct / grouped / derived on PostgreSQL only; a compound on both.
    let mut distinct = locked(posts(), LockWait::Wait);
    distinct.distinct = true;
    assert!(matches!(
        ours(&distinct, Dialect::Postgres),
        Err(Error::Unsupported { .. })
    ));
    assert!(ours(&distinct, Dialect::Sqlite).is_ok());
    let mut compound = locked(posts(), LockWait::Wait);
    compound.set_ops.push((SetOp::Union, posts()));
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        assert!(matches!(
            ours(&compound, dialect),
            Err(Error::Unsupported { .. })
        ));
        assert!(legacy::select(&compound, dialect).is_err());
    }
    // A lock inside a union arm is written inside the arm.
    let mut arm = posts();
    arm.set_ops
        .push((SetOp::Union, locked(posts(), LockWait::Wait)));
    golden_both(
        &arm,
        r#"SELECT "posts"."id" FROM "posts" UNION (SELECT "posts"."id" FROM "posts" FOR UPDATE)"#,
        r#"SELECT "posts"."id" FROM "posts" UNION SELECT "posts"."id" FROM "posts""#,
    );
    // invalid / pending are errors before anything else.
    let mut bad = posts();
    bad.invalid = Some("x".into());
    assert!(matches!(
        select(&bad, Dialect::Sqlite),
        Err(W::Fail(Error::Configuration(_)))
    ));
    let mut pending = posts();
    pending.pending = Some("reverse");
    assert!(matches!(
        select(&pending, Dialect::Postgres),
        Err(W::Fail(Error::Unsupported { .. }))
    ));
}

// ---- seeded differential test ------------------------------------------------------

fn expr_node(rng: &mut Rng, depth: usize) -> Node {
    if depth > 0 && rng.chance(12) {
        let q = Box::new(random_select(rng, depth - 1));
        return match rng.below(4) {
            0 => Node::Exists {
                query: q,
                negated: rng.chance(50),
            },
            1 => Node::Scalar(q),
            _ => Node::InQuery {
                expr: Box::new(node(rng, 2)),
                query: q,
                negated: rng.chance(50),
            },
        };
    }
    let inner = node(rng, 3);
    if depth > 0 && rng.chance(15) {
        return Node::Binary(
            Box::new(inner),
            BinOp::And,
            Box::new(expr_node(rng, depth - 1)),
        );
    }
    inner
}

fn column_node(rng: &mut Rng) -> Node {
    let e = node(rng, 2);
    match rng.below(4) {
        0 => Node::Keyed(Box::new(e), rng.below(5)),
        1 => Node::Aliased(Box::new(e), rng.pick(&COLUMNS)),
        _ => e,
    }
}

/// A select the redundant-wrapper rule recognises: `SELECT <cols> FROM (<cols> UNION ..)`.
fn redundant(rng: &mut Rng, depth: usize) -> SelectAst {
    let table = rng.pick(&TABLES);
    let columns: Vec<Node> = (0..1 + rng.below(2))
        .map(|_| col(table, rng.pick(&COLUMNS)))
        .collect();
    let mut inner = SelectAst::new(table, columns.clone());
    for _ in 0..1 + rng.below(2) {
        let mut arm = SelectAst::new(table, columns.clone());
        arm.filter = rng
            .chance(50)
            .then(|| expr_node(rng, depth.saturating_sub(1)));
        arm.limit = rng.chance(20).then(|| 5);
        inner.set_ops.push((random_op(rng), arm));
    }
    let mut ast = SelectAst::new(table, columns);
    ast.from = Some(Box::new(inner));
    ast
}

fn random_op(rng: &mut Rng) -> SetOp {
    match rng.below(4) {
        0 => SetOp::Union,
        1 => SetOp::UnionAll,
        2 => SetOp::Intersect,
        _ => SetOp::Except,
    }
}

/// The S4 parts: `WITH`, set operations, a row lock.
fn s4_parts(rng: &mut Rng, depth: usize, ast: &mut SelectAst) {
    if depth > 0 && rng.chance(12) {
        for _ in 0..1 + rng.below(2) {
            let (columns, query) = if rng.chance(40) {
                // Columns the query already names: the list is left out.
                let names: Vec<&'static str> =
                    (0..1 + rng.below(2)).map(|_| rng.pick(&COLUMNS)).collect();
                let table = rng.pick(&TABLES);
                let mut query =
                    SelectAst::new(table, names.iter().map(|n| col(table, n)).collect());
                query.filter = rng.chance(40).then(|| expr_node(rng, depth - 1));
                let columns = if rng.chance(70) {
                    names
                } else {
                    vec![rng.pick(&COLUMNS)]
                };
                (columns, query)
            } else {
                let columns = (0..rng.below(3)).map(|_| rng.pick(&COLUMNS)).collect();
                (columns, random_select(rng, depth - 1))
            };
            ast.ctes.push(CteAst {
                name: rng.pick(&TABLES),
                columns,
                query,
                recursive: rng.chance(30),
            });
        }
    }
    if depth > 0 && rng.chance(15) {
        for _ in 0..1 + rng.below(3) {
            ast.set_ops
                .push((random_op(rng), random_select(rng, depth - 1)));
        }
    }
    if rng.chance(30) {
        ast.lock = Some(LockAst {
            strength: match rng.below(4) {
                0 => LockStrength::Update,
                1 => LockStrength::NoKeyUpdate,
                2 => LockStrength::Share,
                _ => LockStrength::KeyShare,
            },
            wait: match rng.below(3) {
                0 => LockWait::Wait,
                1 => LockWait::Nowait,
                _ => LockWait::SkipLocked,
            },
        });
    }
}

pub(crate) fn random_select(rng: &mut Rng, depth: usize) -> SelectAst {
    let mut ast = if depth > 0 && rng.chance(6) {
        redundant(rng, depth)
    } else {
        plain_random_select(rng, depth)
    };
    s4_parts(rng, depth, &mut ast);
    ast
}

fn plain_random_select(rng: &mut Rng, depth: usize) -> SelectAst {
    let mut ast = SelectAst::new(rng.pick(&TABLES), vec![]);
    ast.columns = (0..rng.below(4)).map(|_| column_node(rng)).collect();
    if depth > 0 && rng.chance(15) {
        ast.from = Some(Box::new(random_select(rng, depth - 1)));
    } else if rng.chance(10) {
        ast.tableless = true;
    }
    for _ in 0..rng.below(3) {
        ast.joins.push(JoinAst {
            left: rng.chance(50),
            table: rng.pick(&TABLES),
            alias: rng.chance(40).then(|| rng.pick(&COLUMNS)),
            on: expr_node(rng, depth),
        });
    }
    ast.filter = rng.chance(70).then(|| expr_node(rng, depth));
    ast.group_by = nodes(rng, 2, 2);
    ast.having = rng.chance(20).then(|| expr_node(rng, depth));
    for _ in 0..rng.below(3) {
        ast.order.push(OrderAst {
            expr: node(rng, 2),
            desc: rng.chance(50),
            nulls: match rng.below(3) {
                0 => None,
                1 => Some(Nulls::First),
                _ => Some(Nulls::Last),
            },
        });
    }
    let limits = [0u64, 1, 25, i64::MAX as u64, i64::MAX as u64 + 1, u64::MAX];
    let limit = |rng: &mut Rng| {
        if rng.chance(8) {
            rng.pick(&limits)
        } else {
            rng.pick(&limits[..4])
        }
    };
    ast.limit = rng.chance(40).then(|| limit(rng));
    ast.offset = rng.chance(40).then(|| limit(rng));
    ast.distinct = rng.chance(20);
    ast.skip_cache = rng.chance(10);
    // `annotate` notes, with the delimiters the sanitiser rewrites (D166).
    // The outermost select's notes are plain; nested selects' start with `n:` so a test can tell
    // them apart in the text.
    let outer = [
        "foo",
        "*/foo/*",
        "**//foo//**",
        "/* wrapped */",
        "/*+ hint */",
        "a \"b\" 'c'",
        "(x)",
    ];
    let nested = [
        "n:foo",
        "n:*/foo/*",
        "n:/* wrapped */",
        "n: \"b\" 'c'",
        "n:(x)",
    ];
    if rng.chance(30) {
        for _ in 0..=rng.below(2) {
            ast.annotate(if depth == 2 {
                rng.pick(&outer)
            } else {
                rng.pick(&nested)
            });
        }
    }
    if rng.chance(1) {
        ast.invalid = Some("bad".into());
    }
    if rng.chance(1) {
        ast.pending = Some("pending");
    }
    ast
}

const SHAPES: [&str; 9] = [
    " UNION (",
    " INTERSECT (",
    ") AS \"__set",
    "WITH \"",
    "WITH RECURSIVE ",
    "\" (\"",
    " FOR UPDATE",
    " OF \"",
    " SKIP LOCKED",
];

/// D166.x: Rails writes the comment on every select (`to_sql.rb:163`), so a subquery carries
/// its own, as in `Post.where(id: Post.annotate("x").select(:id)).annotate("y")`.
#[test]
fn annotations_are_written_on_every_select() {
    let mut inner = posts();
    inner.annotate("*/x/*");
    let mut outer = posts();
    outer.annotate("y");
    outer.and_filter(Node::Exists {
        query: Box::new(inner),
        negated: false,
    });
    outer.order.push(OrderAst {
        expr: col("posts", "id"),
        desc: false,
        nulls: None,
    });
    assert_eq!(
        ours(&outer, Dialect::Sqlite).unwrap().sql,
        "SELECT \"posts\".\"id\" FROM \"posts\" WHERE EXISTS(SELECT \"posts\".\"id\" FROM \"posts\" /* * /x/ * */) /* y */ ORDER BY \"posts\".\"id\" ASC"
    );
    // The comparison with legacy sees the outermost note only.
    let legacy_view = legacy_view(&outer, Dialect::Sqlite).unwrap().sql;
    assert!(
        legacy_view.contains("/* y */ ORDER BY") && !legacy_view.contains("/x/"),
        "{legacy_view}"
    );
}

#[test]
fn annotations_on_compound_cte_and_derived_selects_match_legacy() {
    let ordered = |mut q: SelectAst| {
        q.order.push(OrderAst {
            expr: col("posts", "id"),
            desc: false,
            nulls: None,
        });
        q
    };
    let mut compound = ordered(posts());
    compound.set_ops.push((SetOp::Union, posts()));
    compound.annotate("note");
    let mut cte = posts();
    cte.ctes.push(CteAst {
        name: "c",
        columns: vec![],
        query: posts(),
        recursive: false,
    });
    cte.annotate("note");
    let mut derived = SelectAst::new("posts", vec![col("posts", "id")]);
    derived.from = Some(Box::new(posts()));
    derived.annotate("note");
    for ast in [compound, cte, derived] {
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            // `both` renders with the writer and with legacy and requires the same text.
            let sql = both(&ast, dialect);
            assert_eq!(sql.matches("/* note */").count(), 1, "{sql}");
            // The real writer writes the one note in the select that owns it.
            assert_eq!(
                ours(&ast, dialect)
                    .unwrap()
                    .sql
                    .matches("/* note */")
                    .count(),
                1
            );
        }
    }
}

#[test]
fn seeded_selects_match_legacy() {
    let mut rng = Rng(0xA5A5_1234_9E37_79B9);
    let (mut rendered, mut errors, mut subqueries, mut ranges) = (0usize, 0usize, 0usize, 0usize);
    // Volume floors per S4 shape, counted on PostgreSQL output.
    let mut shapes = [0usize; 9];
    let mut lock_errors = 0usize;
    for i in 0..40_000 {
        let ast = random_select(&mut rng, 2);
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            let (a, b) = (legacy_view(&ast, dialect), legacy::select(&ast, dialect));
            match (&a, &b) {
                (Ok(a), Ok(b)) => {
                    assert_eq!(a.sql, b.sql, "select {i} {dialect:?}: {ast:?}");
                    // The real writer against the legacy-form output (D166.x). Its nested notes
                    // are the `n:` ones; without them a plain select (no compound, derived table
                    // or CTE) must be byte-identical, the outer note's placement included. The
                    // other shapes write the outer note in the arm that owns it, so only the
                    // text around the notes is compared.
                    if let Ok(real) = ours(&ast, dialect) {
                        let plain =
                            ast.set_ops.is_empty() && ast.from.is_none() && ast.ctes.is_empty();
                        if plain {
                            assert_eq!(
                                strip_notes(&real.sql, true),
                                a.sql,
                                "real, select {i} {dialect:?}: {ast:?}"
                            );
                        } else {
                            assert_eq!(
                                strip_notes(&real.sql, false),
                                strip_notes(&a.sql, false),
                                "real, select {i} {dialect:?}"
                            );
                        }
                    }
                    assert_eq!(
                        format!("{:?}", a.binds),
                        format!("{:?}", b.binds),
                        "select {i}"
                    );
                    assert_eq!((&a.reports, a.skip_cache), (&b.reports, b.skip_cache));
                    rendered += 1;
                    if dialect == Dialect::Postgres {
                        for (n, needle) in SHAPES.iter().enumerate() {
                            shapes[n] += usize::from(a.sql.contains(needle));
                        }
                    }
                    // `(SELECT` also opens a derived table (`FROM (SELECT`).
                    subqueries += usize::from(
                        a.sql.matches("(SELECT").count() > a.sql.matches("FROM (SELECT").count(),
                    );
                }
                (Err(a), Err(b)) => {
                    assert_eq!(a.label(), b.label(), "select {i} {dialect:?}: {ast:?}");
                    errors += 1;
                    ranges += usize::from(a.label() == "value_out_of_range");
                    lock_errors += usize::from(a.label() == "unsupported");
                }
                _ => panic!("select {i} {dialect:?}: {a:?} vs {b:?}\n{ast:?}"),
            }
        }
    }
    assert!(rendered > 6_000, "only {rendered} rendered");
    assert!(errors > 1_500, "only {errors} errored");
    assert!(ranges > 100, "only {ranges} out-of-range limits");
    assert!(subqueries > 450, "only {subqueries} with subqueries");
    for (needle, n) in SHAPES.iter().zip(shapes) {
        assert!(
            n > 100,
            "only {n} rendered statements contain {needle:?}: {shapes:?}"
        );
    }
    assert!(lock_errors > 300, "only {lock_errors} unsupported errors");
}

/// `INSERT .. SELECT` with the whole select writer behind it (compound, `WITH`, derived,
/// locks), against legacy: count mismatches included, since sea-query counts a compound
/// by its first arm (or by `SELECT *` when that arm is wrapped).
#[test]
fn seeded_insert_selects_match_legacy() {
    let mut rng = Rng(0x5E1E_C7ED_0000_0004);
    let (mut ok, mut mismatch, mut compound_ok, mut with_ok) = (0, 0, 0, 0);
    for i in 0..20_000 {
        let select = random_select(&mut rng, 2);
        let n = if rng.chance(60) {
            select.columns.len().max(1)
        } else {
            1 + rng.below(3)
        };
        let columns: Vec<&'static str> = (0..n).map(|_| rng.pick(&COLUMNS)).collect();
        let table = rng.pick(&TABLES);
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            let ours =
                crate::render::dml::insert_select_legacy_notes(table, &columns, &select, dialect)
                    .map_err(|w| match w {
                        W::Fail(e) => e,
                        W::NotPorted(what) => panic!("not ported: {what}"),
                    });
            let theirs = legacy::insert_select(table, &columns, &select, dialect);
            match (&ours, &theirs) {
                (Ok(a), Ok(b)) => {
                    assert_eq!(a.sql, b.sql, "insert_select {i} {dialect:?}: {select:?}");
                    assert_eq!(format!("{:?}", a.binds), format!("{:?}", b.binds));
                    ok += 1;
                    compound_ok +=
                        usize::from(a.sql.contains(" UNION ") || a.sql.contains(") AS \"__set"));
                    with_ok += usize::from(a.sql.contains(") WITH \""));
                }
                (Err(a), Err(b)) => {
                    assert_eq!(a.label(), b.label(), "insert_select {i} {dialect:?}");
                    assert_eq!(
                        format!("{a:?}"),
                        format!("{b:?}"),
                        "message, insert_select {i}"
                    );
                    mismatch += usize::from(a.label() == "configuration");
                }
                _ => panic!("insert_select {i} {dialect:?}: {ours:?} vs {theirs:?}"),
            }
        }
    }
    assert!(ok > 3_000, "only {ok} rendered");
    assert!(mismatch > 3_000, "only {mismatch} configuration errors");
    assert!(
        compound_ok > 150,
        "only {compound_ok} compound selects rendered"
    );
    assert!(with_ok > 100, "only {with_ok} WITH selects rendered");
}

/// D166.x: Arel ends every select core with its comment (`to_sql.rb:163`, `visit_Arel_Nodes_SelectCore`),
/// before that select's own `ORDER BY`/`LIMIT`: each compound arm, a CTE body, a derived table's
/// inner select and an `INSERT .. SELECT` source carries its own note. The arm wrapping
/// (`SELECT * FROM (..) AS "__set0"`) is loco-orm's existing compound spelling.
#[test]
fn annotated_shapes_are_pinned_on_both_dialects() {
    let ordered = |mut q: SelectAst| {
        q.order.push(OrderAst {
            expr: col("posts", "id"),
            desc: false,
            nulls: None,
        });
        q
    };
    let mut arm = posts();
    arm.annotate("b");
    let mut compound = ordered(posts());
    compound.annotate("a");
    compound.set_ops.push((SetOp::Union, ordered(arm)));
    let mut body = posts();
    body.annotate("body");
    let mut cte = ordered(posts());
    cte.annotate("main");
    cte.ctes.push(CteAst {
        name: "c",
        columns: vec![],
        query: body,
        recursive: false,
    });
    let mut inner = posts();
    inner.annotate("inner");
    let mut derived = SelectAst::new("posts", vec![col("posts", "id")]);
    derived.from = Some(Box::new(inner));
    derived.annotate("outer");
    let mut source = ordered(posts());
    source.annotate("src");
    let arm0 = r#"SELECT * FROM (SELECT "posts"."id" FROM "posts" /* a */ ORDER BY "posts"."id" ASC) AS "__set0""#;
    let arm1 = r#"SELECT * FROM (SELECT "posts"."id" FROM "posts" /* b */ ORDER BY "posts"."id" ASC) AS "__set1""#;
    for (d, union) in [
        (Dialect::Sqlite, format!("{arm0} UNION {arm1}")),
        (Dialect::Postgres, format!("{arm0} UNION ({arm1})")),
    ] {
        assert_eq!(ours(&compound, d).unwrap().sql, union);
        assert_eq!(
            ours(&cte, d).unwrap().sql,
            r#"WITH "c" AS (SELECT "posts"."id" FROM "posts" /* body */) SELECT "posts"."id" FROM "posts" /* main */ ORDER BY "posts"."id" ASC"#
        );
        assert_eq!(
            ours(&derived, d).unwrap().sql,
            r#"SELECT "posts"."id" FROM (SELECT "posts"."id" FROM "posts" /* inner */) AS "posts" /* outer */"#
        );
        let insert = crate::render::dml::insert_select("posts", &["id"], &source, d)
            .ok()
            .unwrap();
        assert_eq!(
            insert.sql,
            r#"INSERT INTO "posts" ("id") SELECT "posts"."id" FROM "posts" /* src */ ORDER BY "posts"."id" ASC"#
        );
    }
}
