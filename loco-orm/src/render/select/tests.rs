//! S3 tests: golden strings for the condition-chain parentheses (join `ON`, `WHERE`,
//! `HAVING`) on both dialects, a seeded differential test of `select` against
//! `legacy::select`, and the fallbacks that stay for S4.

use super::*;
use crate::ast::{
    BinOp, CteAst, JoinAst, LockAst, LockStrength, LockWait, OrderAst, SetOp,
};
use crate::render::expr::tests::{node, nodes, Rng, COLUMNS, TABLES};
use crate::render::legacy;
use crate::types::{Bind, LogicalType};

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

fn ours(ast: &SelectAst, dialect: Dialect) -> crate::error::Result<Statement> {
    select(ast, dialect).map_err(|w| match w {
        W::Fail(e) => e,
        W::NotPorted(what) => Error::Configuration(format!("not ported: {what}")),
    })
}

/// Both writers, asserted equal; returns the text.
fn both(ast: &SelectAst, dialect: Dialect) -> String {
    let ours = ours(ast, dialect).expect("ours renders");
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
    let lite = pg.replace("$1", "?").replace("$2", "?").replace("$3", "?");
    assert_eq!(both(&ast, Dialect::Postgres), pg);
    assert_eq!(both(&ast, Dialect::Sqlite), lite);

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
    assert_eq!(
        both(&ast, Dialect::Postgres),
        r#"SELECT "posts"."id" FROM "posts" WHERE "posts"."a" = $1 AND ("posts"."b" = $2 AND "posts"."c" = $3)"#
    );
    ast.filter = Some(bin(bin(a, BinOp::And, b), BinOp::And, c));
    assert_eq!(
        both(&ast, Dialect::Sqlite),
        r#"SELECT "posts"."id" FROM "posts" WHERE "posts"."a" = ? AND "posts"."b" = ? AND "posts"."c" = ?"#
    );

    // A bare constant, NOT and a template are always wrapped under an operator,
    // never at the top of the clause.
    ast.filter = Some(Node::Const(true));
    assert_eq!(
        both(&ast, Dialect::Postgres),
        r#"SELECT "posts"."id" FROM "posts" WHERE TRUE"#
    );
    ast.filter = Some(bin(Node::Const(true), BinOp::And, Node::Not(Box::new(eq(col("posts", "a"), int(1))))));
    assert_eq!(
        both(&ast, Dialect::Sqlite),
        r#"SELECT "posts"."id" FROM "posts" WHERE (TRUE) AND (NOT "posts"."a" = ?)"#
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
    assert_eq!(
        both(&ast, Dialect::Postgres),
        r#"SELECT "posts"."id" FROM "posts" INNER JOIN "comments" ON "comments"."post_id" = "posts"."id" AND ("comments"."n" = $1 OR "comments"."n" = $2) LEFT JOIN "s"."users" AS "u" ON "u"."id" = "posts"."user_id""#
    );
    assert_eq!(
        both(&ast, Dialect::Sqlite),
        r#"SELECT "posts"."id" FROM "posts" INNER JOIN "comments" ON "comments"."post_id" = "posts"."id" AND ("comments"."n" = ? OR "comments"."n" = ?) LEFT JOIN "s"."users" AS "u" ON "u"."id" = "posts"."user_id""#
    );
    // An ON that is a lone constant or template is written bare.
    ast.joins.truncate(1);
    ast.joins[0].on = Node::Const(true);
    assert_eq!(
        both(&ast, Dialect::Sqlite),
        r#"SELECT "posts"."id" FROM "posts" INNER JOIN "comments" ON TRUE"#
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
        OrderAst { expr: col("posts", "id"), desc: false, nulls: None },
        OrderAst { expr: Node::AliasRef("n"), desc: true, nulls: Some(Nulls::Last) },
        OrderAst { expr: Node::Key(0), desc: false, nulls: Some(Nulls::First) },
    ];
    ast.limit = Some(5);
    ast.offset = Some(10);
    assert_eq!(
        both(&ast, Dialect::Postgres),
        r#"SELECT DISTINCT "posts"."id" AS "__k0", COUNT(*) AS "n", * FROM "posts" GROUP BY "posts"."id" HAVING (COUNT(*)) > $1 ORDER BY "posts"."id" ASC, "n" DESC NULLS LAST, "__k0" ASC NULLS FIRST LIMIT $2 OFFSET $3"#
    );
    // Q3: SQLite OFFSET alone gets the largest LIMIT, as a bind.
    ast.limit = None;
    let st = ours(&ast, Dialect::Sqlite).unwrap();
    assert!(st.sql.ends_with(" LIMIT ? OFFSET ?"));
    assert_eq!(format!("{:?}", st.binds.last()), "Some(I64(10))");
    assert_eq!(format!("{:?}", st.binds[st.binds.len() - 2]), format!("{:?}", Bind::I64(i64::MAX)));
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
    assert_eq!(
        both(&ast, Dialect::Postgres),
        r#"SELECT "t"."id" FROM (SELECT "posts"."id" FROM "posts" LIMIT $1) AS "t""#
    );
    let mut ast = SelectAst::new("unused", vec![Node::Aliased(Box::new(int(1)), "one")]);
    ast.tableless = true;
    assert_eq!(both(&ast, Dialect::Sqlite), r#"SELECT ? AS "one""#);
    let ast = SelectAst::new("posts", vec![]);
    assert_eq!(both(&ast, Dialect::Sqlite), r#"SELECT 1 FROM "posts""#);
    let mut ast = SelectAst::new("posts", vec![]);
    ast.distinct = true;
    assert_eq!(both(&ast, Dialect::Postgres), r#"SELECT DISTINCT 1 FROM "posts""#);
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
        Node::Exists { query: sub(1), negated: true },
        BinOp::And,
        bin(
            Node::InQuery { expr: Box::new(col("posts", "id")), query: sub(2), negated: false },
            BinOp::Or,
            eq(Node::Scalar(sub(3)), int(4)),
        ),
    ));
    assert_eq!(
        both(&ast, Dialect::Postgres),
        r#"SELECT "posts"."id" FROM "posts" WHERE (NOT EXISTS(SELECT "posts"."id" FROM "posts" WHERE "posts"."n" = $1)) AND ("posts"."id" IN (SELECT "posts"."id" FROM "posts" WHERE "posts"."n" = $2) OR (SELECT "posts"."id" FROM "posts" WHERE "posts"."n" = $3) = $4)"#
    );
    both(&ast, Dialect::Sqlite);
}

#[test]
fn compound_with_and_lock_still_fall_back() {
    let mut union = posts();
    union.set_ops.push((SetOp::Union, posts()));
    let mut with = posts();
    with.ctes.push(CteAst { name: "c", columns: vec![], query: posts(), recursive: false });
    let mut lock = posts();
    lock.lock = Some(LockAst { strength: LockStrength::Update, wait: LockWait::Wait });
    let mut wrapped = SelectAst::new("posts", vec![col("posts", "id")]);
    wrapped.from = Some(Box::new(union.clone()));
    // Also nested: a subquery with a lock sends the whole statement back.
    let mut nested = posts();
    nested.filter = Some(Node::Exists { query: Box::new(lock.clone()), negated: false });
    for ast in [union, with, lock, wrapped, nested] {
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            assert!(matches!(select(&ast, dialect), Err(W::NotPorted(_))));
            assert!(crate::render::select(&ast, dialect).is_ok());
        }
    }
    // invalid / pending are errors before anything else.
    let mut bad = posts();
    bad.invalid = Some("x".into());
    assert!(matches!(select(&bad, Dialect::Sqlite), Err(W::Fail(Error::Configuration(_)))));
    let mut pending = posts();
    pending.pending = Some("reverse");
    assert!(matches!(select(&pending, Dialect::Postgres), Err(W::Fail(Error::Unsupported { .. }))));
}

// ---- seeded differential test ------------------------------------------------------

fn expr_node(rng: &mut Rng, depth: usize) -> Node {
    if depth > 0 && rng.chance(12) {
        let q = Box::new(random_select(rng, depth - 1));
        return match rng.below(4) {
            0 => Node::Exists { query: q, negated: rng.chance(50) },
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

fn random_select(rng: &mut Rng, depth: usize) -> SelectAst {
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
    let mut limit = |rng: &mut Rng| {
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
    if rng.chance(1) {
        ast.invalid = Some("bad".into());
    }
    if rng.chance(1) {
        ast.pending = Some("pending");
    }
    ast
}

#[test]
fn seeded_selects_match_legacy() {
    let mut rng = Rng(0xA5A5_1234_9E37_79B9);
    let (mut rendered, mut errors, mut subqueries) = (0usize, 0usize, 0usize);
    for i in 0..6_000 {
        let ast = random_select(&mut rng, 2);
        for dialect in [Dialect::Sqlite, Dialect::Postgres] {
            let (a, b) = (ours(&ast, dialect), legacy::select(&ast, dialect));
            match (&a, &b) {
                (Ok(a), Ok(b)) => {
                    assert_eq!(a.sql, b.sql, "select {i} {dialect:?}: {ast:?}");
                    assert_eq!(format!("{:?}", a.binds), format!("{:?}", b.binds), "select {i}");
                    assert_eq!((&a.reports, a.skip_cache), (&b.reports, b.skip_cache));
                    rendered += 1;
                    subqueries += usize::from(a.sql.matches("(SELECT").count() > 0);
                }
                (Err(a), Err(b)) => {
                    assert_eq!(a.label(), b.label(), "select {i} {dialect:?}: {ast:?}");
                    errors += 1;
                }
                _ => panic!("select {i} {dialect:?}: {a:?} vs {b:?}\n{ast:?}"),
            }
        }
    }
    assert!(rendered > 2_000, "only {rendered} rendered");
    assert!(errors > 500, "only {errors} errored");
    assert!(subqueries > 300, "only {subqueries} with subqueries");
    let _ = LogicalType::Text;
}
