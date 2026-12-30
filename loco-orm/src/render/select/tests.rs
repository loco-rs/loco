//! Tests: golden strings for the condition-chain parentheses (join `ON`, `WHERE`,
//! `HAVING`) on both dialects, and seeded snapshot tests of `select` and `INSERT .. SELECT`
//! (differential tests against sea-query once; see `snap.rs`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed unwrap is the failing test"
)]

use super::*;
use crate::ast::plain_join;
use crate::ast::{BinOp, CteAst, JoinAst, LockAst, LockStrength, LockWait, OrderAst, SetOp};
use crate::render::expr::tests::{node, nodes, Rng, COLUMNS, TABLES};
use crate::render::snap::Snap;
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

fn order_by(expr: Node, desc: bool, nulls: Option<Nulls>) -> OrderAst {
    OrderAst {
        expr,
        desc,
        nulls,
        bare: false,
    }
}

/// `q` ordered by `posts.id ASC`.
fn asc_by_id(mut q: SelectAst) -> SelectAst {
    q.order.push(order_by(col("posts", "id"), false, None));
    q
}

fn cte_of(
    name: &'static str,
    columns: Vec<&'static str>,
    query: SelectAst,
    recursive: bool,
) -> CteAst {
    CteAst {
        name,
        columns,
        query,
        recursive,
        materialized: None,
        text_named: false,
        raw_body: None,
    }
}

fn int(n: i64) -> Node {
    Node::Bind(Bind::I64(n))
}

fn ours(ast: &SelectAst, dialect: Dialect) -> crate::error::Result<Statement> {
    select(ast, dialect)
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

/// A golden on both dialects (written for PostgreSQL).
fn golden(ast: &SelectAst, pg: &str) {
    assert_eq!(both(ast, Dialect::Postgres), pg);
    assert_eq!(both(ast, Dialect::Sqlite), lite(pg));
}

/// The text the writer renders.
fn both(ast: &SelectAst, dialect: Dialect) -> String {
    ours(ast, dialect).expect("renders").sql.into()
}

fn posts() -> SelectAst {
    SelectAst::new("posts", vec![col("posts", "id")])
}

/// The text of a select on one column is shared by its values: each run has its own value there and
/// the other values and flags of the select as they are, also one equal to the value the text is made with.
#[test]
fn a_shared_text_keeps_every_value_in_its_place() {
    let made_with = [
        Bind::I64(i64::MIN + 0x5eed),
        Bind::I32(i32::MIN + 0x5eed),
        Bind::Text("\u{0}loco-shape".to_owned()),
    ];
    let values = [
        [Bind::I64(1), Bind::I64(2)],
        [Bind::I32(1), Bind::I32(2)],
        [Bind::Text("a".to_owned()), Bind::Text("b".to_owned())],
    ];
    for (own, values) in made_with.into_iter().zip(values) {
        for other in [own.clone(), values[0].clone()] {
            for skip_cache in [false, true] {
                for dialect in [Dialect::Sqlite, Dialect::Postgres] {
                    for value in values.iter().chain([&own]).chain(&values) {
                        let mut ast = posts();
                        ast.skip_cache = skip_cache;
                        ast.filter = Some(eq(col("posts", "shaped"), Node::Bind(value.clone())));
                        ast.having = Some(eq(col("posts", "id"), Node::Bind(other.clone())));
                        let plain = select(&ast, dialect).unwrap();
                        let shaped = select_shaped(&mut ast, dialect).unwrap();
                        assert_eq!(shaped.sql, plain.sql);
                        assert_eq!(shaped.binds, [value.clone(), other.clone()]);
                        assert_eq!(shaped.skip_cache, skip_cache);
                        // And with the other value before it.
                        ast.filter = Some(eq(col("posts", "shaped"), Node::Bind(value.clone())));
                        (ast.having, ast.columns) = (None, vec![Node::Bind(other.clone())]);
                        let shaped = select_shaped(&mut ast, dialect).unwrap();
                        assert_eq!(shaped.binds, [other.clone(), value.clone()]);
                    }
                }
            }
        }
    }
}

#[test]
fn a_select_on_one_column_shares_its_text() {
    for (first, second) in [
        (Bind::I64(1), Bind::I64(2)),
        (Bind::I32(1), Bind::I32(2)),
        (Bind::Text("a".to_owned()), Bind::Text("b".to_owned())),
    ] {
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            let text = |value: &Bind| {
                let mut ast = posts();
                ast.filter = Some(eq(col("posts", "shared"), Node::Bind(value.clone())));
                select_shaped(&mut ast, dialect).unwrap().sql
            };
            // The first renders and keeps the text.
            text(&first);
            let (one, two) = (text(&first), text(&second));
            assert!(std::ptr::eq(one.as_str(), two.as_str()));
        }
    }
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
    let pg = r#"SELECT "posts"."id" FROM "posts" WHERE (("posts"."a" = $1 AND "posts"."b" = $2) OR "posts"."c" = $3)"#;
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
fn full_join_is_pinned() {
    let mut ast = posts();
    ast.joins.push(JoinAst {
        full: true,
        alias: Some("u"),
        ..plain_join("users", eq(col("u", "id"), col("posts", "user_id")))
    });
    golden(
        &ast,
        r#"SELECT "posts"."id" FROM "posts" FULL OUTER JOIN "users" AS "u" ON "u"."id" = "posts"."user_id""#,
    );
}

#[test]
fn join_on_chain_parentheses_are_pinned() {
    let mut ast = posts();
    ast.joins.push(plain_join(
        "comments",
        bin(
            eq(col("comments", "post_id"), col("posts", "id")),
            BinOp::And,
            bin(
                eq(col("comments", "n"), int(1)),
                BinOp::Or,
                eq(col("comments", "n"), int(2)),
            ),
        ),
    ));
    ast.joins.push(JoinAst {
        left: true,
        alias: Some("u"),
        ..plain_join("s.users", eq(col("u", "id"), col("posts", "user_id")))
    });
    golden(
        &ast,
        r#"SELECT "posts"."id" FROM "posts" INNER JOIN "comments" ON "comments"."post_id" = "posts"."id" AND ("comments"."n" = $1 OR "comments"."n" = $2) LEFT OUTER JOIN "s"."users" AS "u" ON "u"."id" = "posts"."user_id""#,
    );
    golden(
        &ast,
        r#"SELECT "posts"."id" FROM "posts" INNER JOIN "comments" ON "comments"."post_id" = "posts"."id" AND ("comments"."n" = $1 OR "comments"."n" = $2) LEFT OUTER JOIN "s"."users" AS "u" ON "u"."id" = "posts"."user_id""#,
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
        order_by(col("posts", "id"), false, None),
        order_by(Node::AliasRef("n"), true, Some(Nulls::Last)),
        order_by(Node::Key(0), false, Some(Nulls::First)),
    ];
    ast.limit = Some(5);
    ast.offset = Some(10);
    golden(
        &ast,
        r#"SELECT DISTINCT "posts"."id" AS "__k0", COUNT(*) AS "n", * FROM "posts" GROUP BY "posts"."id" HAVING (COUNT(*)) > $1 ORDER BY "posts"."id" ASC, "n" DESC NULLS LAST, "__k0" ASC NULLS FIRST LIMIT $2 OFFSET $3"#,
    );
    // SQLite OFFSET alone gets the largest LIMIT, as a bind.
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
    ast.order.push(order_by(col("posts", "id"), true, None));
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
fn materialized_ctes_are_pinned() {
    let mut ast = posts();
    let mut cte = cte_of("c", vec![], posts(), false);
    cte.materialized = Some(true);
    ast.ctes.push(cte.clone());
    golden(
        &ast,
        r#"WITH "c" AS MATERIALIZED (SELECT "posts"."id" FROM "posts") SELECT "posts"."id" FROM "posts""#,
    );
    cte.materialized = Some(false);
    ast.ctes = vec![cte];
    golden(
        &ast,
        r#"WITH "c" AS NOT MATERIALIZED (SELECT "posts"."id" FROM "posts") SELECT "posts"."id" FROM "posts""#,
    );
}

#[test]
fn with_clauses_are_pinned() {
    let mut one = posts();
    one.ctes.push(cte_of("c", vec![], posts(), false));
    golden(
        &one,
        r#"WITH "c" AS (SELECT "posts"."id" FROM "posts") SELECT "posts"."id" FROM "posts""#,
    );
    // Columns that already carry the names are left out; others are listed.
    let mut named = posts();
    named.ctes.push(cte_of("c", vec!["id"], posts(), false));
    named.ctes.push(cte_of("d", vec!["x"], posts(), true));
    golden(
        &named,
        r#"WITH RECURSIVE "c" AS (SELECT "posts"."id" FROM "posts") , "d" ("x") AS (SELECT "posts"."id" FROM "posts") SELECT "posts"."id" FROM "posts""#,
    );
    // A CTE on a compound select ends up inside the first arm's wrapper.
    let mut compound = posts();
    compound.ctes.push(cte_of("c", vec![], posts(), false));
    compound.set_ops.push((SetOp::Union, posts()));
    golden_both(
        &compound,
        r#"SELECT * FROM (WITH "c" AS (SELECT "posts"."id" FROM "posts") SELECT "posts"."id" FROM "posts") AS "__set0" UNION (SELECT "posts"."id" FROM "posts")"#,
        r#"SELECT * FROM (WITH "c" AS (SELECT "posts"."id" FROM "posts") SELECT "posts"."id" FROM "posts") AS "__set0" UNION SELECT "posts"."id" FROM "posts""#,
    );
    // A CTE error comes after the body's (the body is built first).
    let mut late = posts();
    let mut bad = posts();
    bad.invalid = Some("cte".into());
    late.ctes.push(cte_of("c", vec![], bad, false));
    let mut body_bad = late.clone();
    body_bad.filter = Some(Node::Bind(Bind::Unencodable("x".into())));
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(ours(&late, dialect).unwrap_err().label(), "configuration");
        assert_eq!(
            ours(&body_bad, dialect).unwrap_err().label(),
            "configuration"
        );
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
        ..plain_join("users", eq(col("users", "id"), col("posts", "user_id")))
    });
    golden_both(
        &joined,
        r#"SELECT "posts"."id" FROM "posts" LEFT OUTER JOIN "users" ON "users"."id" = "posts"."user_id" FOR UPDATE OF "posts" NOWAIT"#,
        r#"SELECT "posts"."id" FROM "posts" LEFT OUTER JOIN "users" ON "users"."id" = "posts"."user_id""#,
    );
    let mut skip = locked(posts(), LockWait::SkipLocked);
    skip.lock.as_mut().unwrap().strength = LockStrength::KeyShare;
    golden_both(
        &skip,
        r#"SELECT "posts"."id" FROM "posts" FOR KEY SHARE SKIP LOCKED"#,
        r#"SELECT "posts"."id" FROM "posts""#,
    );
    // Unsupported: distinct / grouped / derived on PostgreSQL only; a compound on PostgreSQL
    // (SQLite writes no lock, as Rails does).
    let mut distinct = locked(posts(), LockWait::Wait);
    distinct.distinct = true;
    assert!(matches!(
        ours(&distinct, Dialect::Postgres),
        Err(Error::Unsupported { .. })
    ));
    assert!(ours(&distinct, Dialect::Sqlite).is_ok());
    let mut compound = locked(posts(), LockWait::Wait);
    compound.set_ops.push((SetOp::Union, posts()));
    assert!(matches!(
        ours(&compound, Dialect::Postgres),
        Err(Error::Unsupported { .. })
    ));
    assert!(ours(&compound, Dialect::Sqlite).is_ok());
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
        Err(Error::Configuration(_))
    ));
    let mut pending = posts();
    pending.pending = Some("reverse");
    assert!(matches!(
        select(&pending, Dialect::Postgres),
        Err(Error::Unsupported { .. })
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
    let columns: Vec<Node> = (0..=rng.below(2))
        .map(|_| col(table, rng.pick(&COLUMNS)))
        .collect();
    let mut inner = SelectAst::new(table, columns.clone());
    for _ in 0..=rng.below(2) {
        let mut arm = SelectAst::new(table, columns.clone());
        arm.filter = rng
            .chance(50)
            .then(|| expr_node(rng, depth.saturating_sub(1)));
        arm.limit = rng.chance(20).then_some(5);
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

/// The extra parts: `WITH`, set operations, a row lock.
fn s4_parts(rng: &mut Rng, depth: usize, ast: &mut SelectAst) {
    if depth > 0 && rng.chance(12) {
        for _ in 0..=rng.below(2) {
            let (columns, query) = if rng.chance(40) {
                // Columns the query already names: the list is left out.
                let names: Vec<&'static str> =
                    (0..=rng.below(2)).map(|_| rng.pick(&COLUMNS)).collect();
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
            ast.ctes
                .push(cte_of(rng.pick(&TABLES), columns, query, rng.chance(30)));
        }
    }
    if depth > 0 && rng.chance(15) {
        for _ in 0..=rng.below(3) {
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

pub fn random_select(rng: &mut Rng, depth: usize) -> SelectAst {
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
        // The draws run in this order; the seeded snapshots pin it.
        let left = rng.chance(50);
        let table = rng.pick(&TABLES);
        let alias = rng.chance(40).then(|| rng.pick(&COLUMNS));
        let on = expr_node(rng, depth);
        ast.joins.push(JoinAst {
            left,
            alias,
            ..plain_join(table, on)
        });
    }
    ast.filter = rng.chance(70).then(|| expr_node(rng, depth));
    ast.group_by = nodes(rng, 2, 2);
    ast.having = rng.chance(20).then(|| expr_node(rng, depth));
    for _ in 0..rng.below(3) {
        ast.order.push(order_by(
            node(rng, 2),
            rng.chance(50),
            match rng.below(3) {
                0 => None,
                1 => Some(Nulls::First),
                _ => Some(Nulls::Last),
            },
        ));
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
    // `annotate` notes, with the delimiters the sanitiser rewrites.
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

/// Rails writes the comment on every select (`to_sql.rb:163`), so a subquery carries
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
    let outer = asc_by_id(outer);
    assert_eq!(
        ours(&outer, Dialect::Sqlite).unwrap().sql,
        "SELECT \"posts\".\"id\" FROM \"posts\" WHERE EXISTS(SELECT \"posts\".\"id\" FROM \"posts\" /* * /x/ * */) /* y */ ORDER BY \"posts\".\"id\" ASC"
    );
}

#[test]
fn annotations_on_compound_cte_and_derived_selects_write_one_note() {
    let mut compound = asc_by_id(posts());
    compound.set_ops.push((SetOp::Union, posts()));
    compound.annotate("note");
    let mut cte = posts();
    cte.ctes.push(cte_of("c", vec![], posts(), false));
    cte.annotate("note");
    let mut derived = SelectAst::new("posts", vec![col("posts", "id")]);
    derived.from = Some(Box::new(posts()));
    derived.annotate("note");
    for ast in [compound, cte, derived] {
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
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
fn seeded_selects_snapshot() {
    let mut rng = Rng(0xA5A5_1234_9E37_79B9);
    let mut snap = Snap::new("select_seeded");
    let (mut rendered, mut errors, mut subqueries, mut ranges) = (0usize, 0usize, 0usize, 0usize);
    // Volume floors per shape, counted on PostgreSQL output.
    let mut shapes = [0usize; 9];
    let mut lock_errors = 0usize;
    for i in 0..40_000 {
        let ast = random_select(&mut rng, 2);
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            let result = ours(&ast, dialect);
            snap.statement(i, dialect, &result);
            match &result {
                Ok(a) => {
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
                Err(a) => {
                    errors += 1;
                    ranges += usize::from(a.label() == "value_out_of_range");
                    lock_errors += usize::from(a.label() == "unsupported");
                }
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
    snap.finish(DIGEST_SELECT);
}

// Transcript digests (`snap.rs`), pinned from the writer. The plain-select lines matched
// sea-query; nested annotation notes were compared only after
// stripping them, so those notes are pinned to the writer's own (Rails) output.
const DIGEST_SELECT: u64 = 0x4432_6b29_9760_3602;
const DIGEST_INSERT_SELECT: u64 = 0x543c_a2df_f198_209d;

/// `INSERT .. SELECT` with the whole select writer behind it (compound, `WITH`, derived,
/// locks): count mismatches included, since the head counts a compound by its first arm (or by
/// `SELECT *` when that arm is wrapped).
#[test]
fn seeded_insert_selects_snapshot() {
    let mut rng = Rng(0x5E1E_C7ED_0000_0004);
    let mut snap = Snap::new("select_insert_select");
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
            let result = crate::render::dml::insert_select(table, &columns, &select, dialect);
            snap.statement(i, dialect, &result);
            match &result {
                Ok(a) => {
                    ok += 1;
                    compound_ok +=
                        usize::from(a.sql.contains(" UNION ") || a.sql.contains(") AS \"__set"));
                    with_ok += usize::from(a.sql.contains(") WITH \""));
                }
                Err(a) => mismatch += usize::from(a.label() == "configuration"),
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
    snap.finish(DIGEST_INSERT_SELECT);
}

/// Arel ends every select core with its comment (`to_sql.rb:163`, `visit_Arel_Nodes_SelectCore`),
/// before that select's own `ORDER BY`/`LIMIT`: each compound arm, a CTE body, a derived table's
/// inner select and an `INSERT .. SELECT` source carries its own note. The arm wrapping
/// (`SELECT * FROM (..) AS "__set0"`) is loco-orm's existing compound spelling.
#[test]
fn annotated_shapes_are_pinned_on_both_dialects() {
    let mut arm = posts();
    arm.annotate("b");
    let mut compound = asc_by_id(posts());
    compound.annotate("a");
    compound.set_ops.push((SetOp::Union, asc_by_id(arm)));
    let mut body = posts();
    body.annotate("body");
    let mut cte = asc_by_id(posts());
    cte.annotate("main");
    cte.ctes.push(cte_of("c", vec![], body, false));
    let mut inner = posts();
    inner.annotate("inner");
    let mut derived = SelectAst::new("posts", vec![col("posts", "id")]);
    derived.from = Some(Box::new(inner));
    derived.annotate("outer");
    let mut source = asc_by_id(posts());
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

/// A select around a compound is left out only when it adds nothing to it.
#[test]
fn a_wrapper_that_adds_something_is_kept() {
    let posts = || SelectAst::new("posts", vec![col("posts", "id")]);
    let one = || Node::Bind(Bind::I64(1));
    let mut compound = posts();
    compound.set_ops.push((SetOp::Union, posts()));
    let wrap = |change: &dyn Fn(&mut SelectAst)| {
        let mut ast = posts();
        ast.from = Some(Box::new(compound.clone()));
        change(&mut ast);
        redundant_wrapper_with(&ast, false).is_some()
    };
    assert!(wrap(&|_| ()));
    let adding: [&dyn Fn(&mut SelectAst); 14] = [
        &|a| a.joins.push(plain_join("tags", one())),
        &|a| a.raw_joins.push("JOIN tags".to_owned()),
        &|a| a.filter = Some(one()),
        &|a| a.group_by.push(one()),
        &|a| a.having = Some(one()),
        &|a| a.order.push(order_by(one(), false, None)),
        &|a| a.limit = Some(1),
        &|a| a.offset = Some(1),
        &|a| a.distinct = true,
        &|a| {
            a.lock = Some(LockAst {
                strength: LockStrength::Update,
                wait: LockWait::Wait,
            });
        },
        &|a| a.ctes.push(cte_of("c", vec![], posts(), false)),
        &|a| a.set_ops.push((SetOp::Union, posts())),
        &|a| a.columns = vec![one()],
        &|a| a.table = "tags",
    ];
    for (n, change) in adding.into_iter().enumerate() {
        assert!(!wrap(change), "{n}");
    }
    // An arm with other columns.
    compound.set_ops[0].1.columns = vec![one()];
    let mut ast = posts();
    ast.from = Some(Box::new(compound));
    assert!(redundant_wrapper_with(&ast, false).is_none());
}

/// PostgreSQL wants the `DISTINCT ON` expressions first in the `ORDER BY`: they are put there unless they are.
#[test]
fn distinct_on_leads_the_order() {
    let (a, b) = (|| col("posts", "a"), || col("posts", "b"));
    let up = |e| order_by(e, false, None);
    let order = |on: Vec<Node>, order: Vec<OrderAst>| {
        let mut ast = SelectAst::new("posts", vec![a()]);
        (ast.distinct_on, ast.order) = (on, order);
        let mut out = SqlBuf::<Postgres>::default();
        order_clause::<Postgres, _>(&ast, &mut out).ok().unwrap();
        out.finish().sql.as_str().replace(r#""posts"."#, "")
    };
    let both = r#" ORDER BY "a" ASC, "b" ASC"#;
    assert_eq!(order(vec![], vec![up(a()), up(b())]), both);
    assert_eq!(order(vec![a()], vec![up(a()), up(b())]), both);
    assert_eq!(order(vec![a()], vec![up(b())]), both);
    let longer = format!("{both}, \"a\" ASC");
    assert_eq!(order(vec![a(), b()], vec![up(a())]), longer);
}

#[test]
fn a_list_is_bound_up_to_the_limit_of_the_driver() {
    for (dialect, limit) in [
        (Dialect::Sqlite, Sqlite::BIND_LIMIT),
        (Dialect::Postgres, Postgres::BIND_LIMIT),
    ] {
        for (count, binds) in [(limit, limit), (limit + 1, 0), (limit + 2, 0)] {
            let mut ast = posts();
            ast.filter = Some(Node::In {
                expr: Box::new(col("posts", "id")),
                list: (0..count as i64).map(int).collect(),
                negated: false,
            });
            assert_eq!(select(&ast, dialect).unwrap().binds.len(), binds);
        }
    }
}
